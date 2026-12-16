//! Analysis worker: Rayon thread pool, job queue, progress reporting

use crate::analysis::beatgrid::{generate_beatgrid, BeatGridConfig};
use crate::analysis::bpm::{detect_bpm_detailed, BpmResult};
use crate::analysis::key::detect_key;
use crate::analysis::loudness::measure_loudness;
use crate::analysis::types::{
    AnalysisConfig, AnalysisHandle, AnalysisJob, AnalysisProgress, AnalysisResult, AnalysisStage,
    AnalysisStatus, BatchAnalysisRequest,
};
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
}

impl AnalysisWorker {
    pub fn new(
        progress_tx: mpsc::UnboundedSender<AnalysisProgress>,
        config: AnalysisConfig,
        threads: usize,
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

        // Spawn on Rayon pool
        self.pool.spawn(move || {
            if let Err(e) = run_analysis_job(
                job_id,
                track_id,
                track_path,
                &config,
                &jobs,
                &progress_tx,
                &running,
            ) {
                // Update job with error
                #[allow(clippy::collapsible_if)]
                if let Ok(mut jobs) = jobs.lock() {
                    if let Some(job) = jobs.get_mut(&job_id) {
                        job.status = AnalysisStatus::Failed;
                        job.error = Some(e.to_string());
                        job.completed_at = Some(Utc::now());
                    }
                }
                let _ = progress_tx.send(AnalysisProgress {
                    job_id,
                    track_id,
                    stage: AnalysisStage::Complete,
                    progress: 1.0,
                    message: format!("Failed: {}", e),
                });
            }
        });

        Ok(job_id)
    }

    /// Submit multiple tracks for batch analysis
    pub fn analyze_batch(&self, request: BatchAnalysisRequest) -> AppResult<Vec<u64>> {
        let mut job_ids = Vec::new();

        // In a real implementation, this would look up track paths from the database
        // For now, we just return empty as we need the library to get paths
        for _track_id in request.track_ids {
            // Would need to get path from library
            job_ids.push(0);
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

/// Run a single analysis job
fn run_analysis_job(
    job_id: u64,
    track_id: i64,
    track_path: PathBuf,
    config: &AnalysisConfig,
    jobs: &Arc<Mutex<HashMap<u64, AnalysisJob>>>,
    progress_tx: &mpsc::UnboundedSender<AnalysisProgress>,
    _running: &Arc<AtomicBool>,
) -> AppResult<()> {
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
        message: "Starting analysis".to_string(),
    });

    // Create analysis handle for cancellation/progress
    let handle = AnalysisHandle::new(job_id);

    // Check if cancelled
    if handle.is_cancelled() {
        return Err(AppError::Analysis(AnalysisError::Cancelled));
    }

    // Run BPM detection with detailed onsets for beatgrid
    let bpm_result: BpmResult = detect_bpm_detailed(&track_path, &config.into(), &handle)?;

    if handle.is_cancelled() {
        return Err(AppError::Analysis(AnalysisError::Cancelled));
    }

    // Run key detection
    let key_result = detect_key(&track_path, &config.into(), &handle)?;

    if handle.is_cancelled() {
        return Err(AppError::Analysis(AnalysisError::Cancelled));
    }

    // Run loudness measurement
    let loudness = measure_loudness(&track_path, &config.into(), &handle)?;

    if handle.is_cancelled() {
        return Err(AppError::Analysis(AnalysisError::Cancelled));
    }

    // Generate beatgrid using onsets from BPM detection
    let beatgrid_config: BeatGridConfig = config.into();
    let beatgrid = generate_beatgrid(
        &bpm_result.onsets,
        bpm_result.bpm,
        &beatgrid_config,
        &handle,
    )?;

    // Create result
    let _result = AnalysisResult {
        track_id,
        bpm: bpm_result.bpm,
        bpm_confidence: bpm_result.confidence,
        key: key_result.key.to_string(),
        key_confidence: key_result.confidence,
        beatgrid,
        loudness_lufs: loudness.integrated_lufs,
        loudness_true_peak: loudness.true_peak_db,
        analyzed_at: Utc::now(),
    };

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
        message: "Analysis complete".to_string(),
    });

    // In a real implementation, we'd save to database here
    // For now, just return the result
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
            tempo_change_threshold: 2.0,
        }
    }
}
