//! Analysis worker: Rayon thread pool, job queue, progress reporting

use crate::analysis::beatgrid::{BeatGridConfig, generate_beatgrid};
use crate::analysis::bpm::{BpmResult, detect_bpm_detailed_from_audio};
use crate::analysis::key::detect_key_from_audio;
use crate::analysis::loudness::measure_loudness_from_audio;
use crate::analysis::types::{
    AnalysisConfig, AnalysisHandle, AnalysisJob, AnalysisProgress, AnalysisResult, AnalysisStage,
    AnalysisStatus, BatchAnalysisRequest,
};
use crate::analysis::waveform::{WaveformConfig, generate_band_energies, generate_waveform};
use crate::audio::decoder::decode_file;
use crate::audio::utils::{convert_to_mono, resample_audio};
use crate::library::repository::{GridRepository, TrackRepository};
use crate::library::types::AnalysisData;
use crate::utils::error::{AnalysisError, AppError, AppResult};
use chrono::Utc;
use rayon::ThreadPoolBuilder;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use tokio::sync::mpsc;

/// Analysis worker managing a pool of analysis jobs
pub struct AnalysisWorker {
    pool: rayon::ThreadPool,
    jobs: Arc<Mutex<HashMap<u64, AnalysisJob>>>,
    next_job_id: AtomicU64,
    progress_tx: mpsc::UnboundedSender<AnalysisProgress>,
    config: AnalysisConfig,
    running: Arc<AtomicBool>,
    tracks: Arc<TrackRepository>,
    grids: Arc<GridRepository>,
}

impl AnalysisWorker {
    pub fn new(
        progress_tx: mpsc::UnboundedSender<AnalysisProgress>,
        config: AnalysisConfig,
        threads: usize,
        tracks: Arc<TrackRepository>,
        grids: Arc<GridRepository>,
    ) -> AppResult<Self> {
        let pool = ThreadPoolBuilder::new()
            .num_threads(threads)
            .thread_name(|i| format!("analysis-{}", i))
            .build()
            .map_err(|e| AppError::Analysis(AnalysisError::WorkerError(e.to_string())))?;

        Ok(Self {
            pool,
            jobs: Arc::new(Mutex::new(HashMap::new())),
            next_job_id: AtomicU64::new(1),
            progress_tx,
            config,
            running: Arc::new(AtomicBool::new(true)),
            tracks,
            grids,
        })
    }

    /// Submit a single track for analysis
    pub fn analyze_track(&self, track_id: i64, track_path: PathBuf) -> AppResult<u64> {
        let job_id = self.next_job_id.fetch_add(1, Ordering::Relaxed);

        let job = AnalysisJob {
            id: job_id,
            track_id,
            track_path: track_path.display().to_string(),
            status: AnalysisStatus::Pending,
            progress: 0.0,
            error: None,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
        };

        self.jobs.lock().unwrap().insert(job_id, job.clone());

        // Clone necessary data for the worker thread
        let jobs = self.jobs.clone();
        let progress_tx = self.progress_tx.clone();
        let config = self.config.clone();
        let running = self.running.clone();
        let tracks = self.tracks.clone();
        let grids = self.grids.clone();

        // Spawn on Rayon pool
        self.pool.spawn(move || {
            let ctx = JobContext {
                config: &config,
                jobs: &jobs,
                progress_tx: &progress_tx,
                running: &running,
                tracks: &tracks,
                grids: &grids,
            };
            // catch_unwind so a panic cannot silently kill the job: without it,
            // Rayon swallows the panic and the job would stay "Running" forever.
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                run_analysis_job(job_id, track_id, track_path, &ctx)
            }));
            let error = match result {
                Err(panic_payload) => {
                    let message = if let Some(s) = panic_payload.downcast_ref::<&str>() {
                        s.to_string()
                    } else if let Some(s) = panic_payload.downcast_ref::<String>() {
                        s.clone()
                    } else {
                        "unknown panic".to_string()
                    };
                    eprintln!("[analysis] job {} panicked: {}", job_id, message);
                    format!("panic: {message}")
                }
                Ok(Err(e)) => {
                    let error = e.to_string();
                    eprintln!("[analysis] job {} failed: {}", job_id, error);
                    error
                }
                Ok(Ok(())) => return,
            };
            // Update job with error
            #[allow(clippy::collapsible_if)]
            if let Ok(mut jobs) = jobs.lock() {
                if let Some(job) = jobs.get_mut(&job_id) {
                    job.status = AnalysisStatus::Failed;
                    job.error = Some(error.clone());
                    job.completed_at = Some(Utc::now());
                }
            }
            let _ = progress_tx.send(AnalysisProgress {
                job_id,
                track_id,
                stage: AnalysisStage::Complete,
                progress: 1.0,
                message: format!("Failed: {error}"),
            });
        });

        Ok(job_id)
    }

    /// Submit multiple tracks for batch analysis
    pub fn analyze_batch(&self, request: BatchAnalysisRequest) -> AppResult<Vec<u64>> {
        let mut job_ids = Vec::new();

        for track_id in request.track_ids {
            let track = self.tracks.get(track_id)?;
            let Some(track) = track else {
                return Err(AppError::Library(
                    crate::utils::error::LibraryError::TrackNotFound(track_id),
                ));
            };
            job_ids.push(self.analyze_track(track_id, PathBuf::from(track.path))?);
        }

        Ok(job_ids)
    }

    /// Get job status
    pub fn get_job(&self, job_id: u64) -> Option<AnalysisJob> {
        self.jobs.lock().unwrap().get(&job_id).cloned()
    }

    /// List all jobs
    pub fn list_jobs(&self) -> Vec<AnalysisJob> {
        self.jobs.lock().unwrap().values().cloned().collect()
    }

    /// Cancel a job
    #[allow(clippy::collapsible_if)]
    pub fn cancel_job(&self, job_id: u64) -> bool {
        if let Ok(mut jobs) = self.jobs.lock() {
            if let Some(job) = jobs.get_mut(&job_id) {
                if job.status == AnalysisStatus::Running || job.status == AnalysisStatus::Pending {
                    job.status = AnalysisStatus::Cancelled;
                    job.completed_at = Some(Utc::now());
                    return true;
                }
            }
        }
        false
    }

    /// Cancel all running jobs
    pub fn cancel_all(&self) {
        if let Ok(mut jobs) = self.jobs.lock() {
            for job in jobs.values_mut() {
                if job.status == AnalysisStatus::Running || job.status == AnalysisStatus::Pending {
                    job.status = AnalysisStatus::Cancelled;
                    job.completed_at = Some(Utc::now());
                }
            }
        }
    }

    /// Shutdown worker
    pub fn shutdown(&self) {
        self.running.store(false, Ordering::Relaxed);
        // Note: Rayon pool doesn't have a clean shutdown, jobs just won't be picked up
    }

    /// Get number of pending/running jobs
    pub fn active_job_count(&self) -> usize {
        self.jobs
            .lock()
            .unwrap()
            .values()
            .filter(|j| j.status == AnalysisStatus::Running || j.status == AnalysisStatus::Pending)
            .count()
    }
}

/// Context shared with a running analysis job
#[derive(Clone)]
struct JobContext<'a> {
    config: &'a AnalysisConfig,
    jobs: &'a Arc<Mutex<HashMap<u64, AnalysisJob>>>,
    progress_tx: &'a mpsc::UnboundedSender<AnalysisProgress>,
    running: &'a Arc<AtomicBool>,
    tracks: &'a Arc<TrackRepository>,
    grids: &'a Arc<GridRepository>,
}

/// Run a single analysis job - unified pipeline that decodes once
fn run_analysis_job(
    job_id: u64,
    track_id: i64,
    track_path: PathBuf,
    ctx: &JobContext<'_>,
) -> AppResult<()> {
    let jobs = ctx.jobs;
    let progress_tx = ctx.progress_tx;
    let config = ctx.config;
    let tracks = ctx.tracks;

    // Update job to running
    {
        let mut jobs = jobs.lock().unwrap();
        if let Some(job) = jobs.get_mut(&job_id) {
            job.status = AnalysisStatus::Running;
            job.started_at = Some(Utc::now());
        }
    }

    let _ = progress_tx.send(AnalysisProgress {
        job_id,
        track_id,
        stage: AnalysisStage::Decoding,
        progress: 0.0,
        message: "Iniciando análisis…".to_string(),
    });

    // Create analysis handle for cancellation/progress
    let handle = AnalysisHandle::new(job_id);

    // Check if cancelled
    if handle.is_cancelled() {
        return Err(AppError::Analysis(AnalysisError::Cancelled));
    }

    // DECODE ONCE at the target sample rate (48kHz for analysis)
    let target_sample_rate = 48000;
    handle.set_progress(0.1);
    handle.set_stage(AnalysisStage::Decoding);
    let _ = progress_tx.send(AnalysisProgress {
        job_id,
        track_id,
        stage: AnalysisStage::Decoding,
        progress: 0.1,
        message: "Decodificando audio…".to_string(),
    });

    let decoded = decode_file(&track_path, target_sample_rate)?;

    if handle.is_cancelled() {
        return Err(AppError::Analysis(AnalysisError::Cancelled));
    }

    // Resample if needed (file might have different sample rate)
    let audio = if decoded.sample_rate != target_sample_rate {
        handle.set_progress(0.2);
        resample_audio(
            decoded.data,
            decoded.sample_rate,
            target_sample_rate,
            decoded.channels,
        )?
    } else {
        decoded.data
    };

    if handle.is_cancelled() {
        return Err(AppError::Analysis(AnalysisError::Cancelled));
    }

    // Convert to mono once for all analysis stages
    let mono = if decoded.channels == 2 {
        convert_to_mono(&audio)
    } else {
        audio.clone()
    };

    // Generate waveform data from mono audio
    handle.set_progress(0.25);
    handle.set_stage(AnalysisStage::GeneratingWaveform);
    let _ = progress_tx.send(AnalysisProgress {
        job_id,
        track_id,
        stage: AnalysisStage::GeneratingWaveform,
        progress: 0.25,
        message: "Generando forma de onda…".to_string(),
    });
    let waveform_config = WaveformConfig::default();
    let duration_secs = mono.len() as f64 / target_sample_rate as f64;
    let buckets = waveform_config.buckets_for(duration_secs);
    let waveform = generate_waveform(&mono, target_sample_rate, buckets)?;
    let waveform_json = waveform.to_json();

    // Compute per-bucket band energies (low/mid/high) for colored waveform modes
    let band_energies = generate_band_energies(&mono, target_sample_rate, buckets)?;
    let band_energy_json = band_energies.to_json();

    if handle.is_cancelled() {
        return Err(AppError::Analysis(AnalysisError::Cancelled));
    }

    // Run BPM detection with detailed onsets for beatgrid (uses pre-decoded mono audio)
    handle.set_progress(0.3);
    handle.set_stage(AnalysisStage::ComputingOnsets);
    let _ = progress_tx.send(AnalysisProgress {
        job_id,
        track_id,
        stage: AnalysisStage::ComputingOnsets,
        progress: 0.3,
        message: "Calculando onsets…".to_string(),
    });
    let bpm_result: BpmResult =
        detect_bpm_detailed_from_audio(&mono, target_sample_rate, &config.into(), &handle)?;

    if handle.is_cancelled() {
        return Err(AppError::Analysis(AnalysisError::Cancelled));
    }

    // Run key detection (uses pre-decoded mono audio)
    handle.set_progress(0.5);
    handle.set_stage(AnalysisStage::DetectingKey);
    let _ = progress_tx.send(AnalysisProgress {
        job_id,
        track_id,
        stage: AnalysisStage::DetectingKey,
        progress: 0.5,
        message: "Detectando tono…".to_string(),
    });
    let key_result = detect_key_from_audio(&mono, target_sample_rate, &config.into(), &handle)?;

    if handle.is_cancelled() {
        return Err(AppError::Analysis(AnalysisError::Cancelled));
    }

    // Run loudness measurement (uses original interleaved audio for multi-channel analysis)
    handle.set_progress(0.7);
    handle.set_stage(AnalysisStage::MeasuringLoudness);
    let _ = progress_tx.send(AnalysisProgress {
        job_id,
        track_id,
        stage: AnalysisStage::MeasuringLoudness,
        progress: 0.7,
        message: "Midiendo loudness…".to_string(),
    });
    let loudness = measure_loudness_from_audio(
        &audio, // Use original interleaved audio for multi-channel loudness
        target_sample_rate,
        decoded.channels,
        &config.into(),
        &handle,
    )?;

    if handle.is_cancelled() {
        return Err(AppError::Analysis(AnalysisError::Cancelled));
    }

    // Generate beatgrid using onsets from BPM detection
    handle.set_progress(0.85);
    handle.set_stage(AnalysisStage::GeneratingBeatgrid);
    let _ = progress_tx.send(AnalysisProgress {
        job_id,
        track_id,
        stage: AnalysisStage::GeneratingBeatgrid,
        progress: 0.85,
        message: "Generando beatgrid…".to_string(),
    });
    let beatgrid_config: BeatGridConfig = config.into();
    let beatgrid = generate_beatgrid(
        &bpm_result.onsets,
        bpm_result.bpm,
        duration_secs,
        &beatgrid_config,
        &handle,
    )?;

    // Create result
    let result = AnalysisResult {
        track_id,
        bpm: bpm_result.bpm,
        bpm_confidence: bpm_result.confidence,
        key: key_result.key.to_string(),
        is_minor: key_result.is_minor,
        camelot: key_result.camelot.clone(),
        key_confidence: key_result.confidence,
        beatgrid,
        loudness_lufs: loudness.integrated_lufs,
        loudness_true_peak: loudness.true_peak_db,
        waveform_json: waveform_json.clone(),
        band_energy_json: band_energy_json.clone(),
        analyzed_at: Utc::now(),
    };

    // Persist to database
    if !ctx.running.load(Ordering::Relaxed) {
        return Err(AppError::Analysis(AnalysisError::Cancelled));
    }
    let _ = progress_tx.send(AnalysisProgress {
        job_id,
        track_id,
        stage: AnalysisStage::Saving,
        progress: 0.95,
        message: "Guardando análisis en la base de datos…".to_string(),
    });

    let beatgrid_json = serde_json::to_string(&result.beatgrid).unwrap_or_default();
    let anchors_json = serde_json::to_string(&result.beatgrid.anchors).unwrap_or_default();
    let grid_mode = if config.variable_tempo {
        "variable"
    } else {
        "constant"
    };
    let avg_bpm_centi = (result.bpm * 100.0).round() as i32;
    let analysis_data = AnalysisData {
        track_id,
        bpm: result.bpm,
        bpm_confidence: result.bpm_confidence,
        key: result.key.clone(),
        is_minor: result.is_minor,
        camelot: result.camelot.clone(),
        key_confidence: result.key_confidence,
        beatgrid_json,
        loudness_lufs: result.loudness_lufs,
        loudness_true_peak: result.loudness_true_peak,
        waveform_json: result.waveform_json.clone(),
        band_energy_json: result.band_energy_json.clone(),
        analyzed_at: result.analyzed_at,
    };

    tracks.update_analysis(track_id, &analysis_data)?;

    // Save grid anchors to separate grids table (Rekordbox-compatible)
    ctx.grids.save_grid(
        track_id,
        &anchors_json,
        grid_mode,
        avg_bpm_centi,
        None, // beat_list_signature - optional for listed-beat grids
    )?;

    // Update job as completed
    {
        let mut jobs = jobs.lock().unwrap();
        if let Some(job) = jobs.get_mut(&job_id) {
            job.status = AnalysisStatus::Completed;
            job.progress = 1.0;
            job.completed_at = Some(Utc::now());
        }
    }

    let _ = progress_tx.send(AnalysisProgress {
        job_id,
        track_id,
        stage: AnalysisStage::Complete,
        progress: 1.0,
        message: "Análisis completado".to_string(),
    });

    Ok(())
}

/// Conversion traits for config
impl From<&AnalysisConfig> for crate::analysis::bpm::BpmConfig {
    fn from(config: &AnalysisConfig) -> Self {
        Self {
            min_bpm: config.min_bpm,
            max_bpm: config.max_bpm,
            default_bpm: config.default_bpm,
            onset_threshold: config.onset_threshold,
            sample_rate: 48000,
            variable_tempo: config.variable_tempo,
            exact_tempo_detection: config.exact_tempo_detection,
        }
    }
}

impl From<&AnalysisConfig> for crate::analysis::key::KeyConfig {
    fn from(_config: &AnalysisConfig) -> Self {
        Self { sample_rate: 48000 }
    }
}

impl From<&AnalysisConfig> for crate::analysis::loudness::LoudnessConfig {
    fn from(config: &AnalysisConfig) -> Self {
        Self {
            sample_rate: 48000,
            target_lufs: config.loudness_target_lufs,
            channel_config: crate::analysis::loudness::ChannelConfig::Stereo,
        }
    }
}

impl From<&AnalysisConfig> for BeatGridConfig {
    fn from(config: &AnalysisConfig) -> Self {
        Self {
            min_beats: config.beatgrid_min_beats,
            max_beats: config.beatgrid_max_beats,
            quantization_strength: 0.8,
            downbeat_detection: true,
            variable_tempo: config.variable_tempo,
            tempo_change_threshold_centi: 200, // 2.0 BPM in centi-BPM
            drift_threshold_us: 500,
        }
    }
}
