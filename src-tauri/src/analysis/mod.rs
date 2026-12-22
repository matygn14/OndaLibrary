//! Analysis module: offline audio analysis (BPM, key, loudness, beatgrid, waveform)

pub mod beatgrid;
pub mod bpm;
pub mod fft;
pub mod key;
pub mod loudness;
pub mod types;
pub mod waveform;
pub mod worker;

use crate::analysis::types::{AnalysisConfig, AnalysisJob, AnalysisProgress};
use crate::analysis::worker::AnalysisWorker;
use crate::library::repository::{GridRepository, TrackRepository};
use crate::utils::error::{AnalysisError, AppError, AppResult};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager};
use tokio::sync::mpsc;

/// Analysis manager for Tauri state
pub struct AnalysisManager {
    worker: Arc<Mutex<Option<AnalysisWorker>>>,
    config: AnalysisConfig,
    progress_tx: Option<mpsc::UnboundedSender<AnalysisProgress>>,
}

impl AnalysisManager {
    pub fn new(config: AnalysisConfig) -> Self {
        Self {
            worker: Arc::new(Mutex::new(None)),
            config,
            progress_tx: None,
        }
    }

    /// Initialize the worker with progress channel
    pub fn init(
        &mut self,
        threads: usize,
        tracks: Arc<TrackRepository>,
        grids: Arc<GridRepository>,
    ) -> AppResult<mpsc::UnboundedReceiver<AnalysisProgress>> {
        let (tx, rx) = mpsc::unbounded_channel();
        self.progress_tx = Some(tx.clone());

        let worker = AnalysisWorker::new(tx, self.config.clone(), threads, tracks, grids)?;
        *self.worker.lock().unwrap() = Some(worker);

        Ok(rx)
    }

    /// Get the worker (returns a reference guard)
    pub fn worker(&self) -> std::sync::MutexGuard<'_, Option<AnalysisWorker>> {
        self.worker.lock().unwrap()
    }

    /// Analyze a single track
    pub fn analyze_track(&self, track_id: i64, track_path: PathBuf) -> AppResult<u64> {
        let worker = self.worker.lock().unwrap();
        if let Some(w) = worker.as_ref() {
            w.analyze_track(track_id, track_path)
        } else {
            Err(AppError::Analysis(AnalysisError::WorkerNotInitialized))
        }
    }

    /// Analyze multiple tracks
    pub fn analyze_batch(&self, track_ids: Vec<i64>, force_reanalyze: bool) -> AppResult<Vec<u64>> {
        let worker = self.worker.lock().unwrap();
        if let Some(w) = worker.as_ref() {
            w.analyze_batch(crate::analysis::types::BatchAnalysisRequest {
                track_ids,
                force_reanalyze,
            })
        } else {
            Err(AppError::Analysis(AnalysisError::WorkerNotInitialized))
        }
    }

    /// Get job status
    pub fn get_job(&self, job_id: u64) -> Option<AnalysisJob> {
        let worker = self.worker.lock().unwrap();
        worker.as_ref().and_then(|w| w.get_job(job_id))
    }

    /// List all jobs
    pub fn list_jobs(&self) -> Vec<AnalysisJob> {
        let worker = self.worker.lock().unwrap();
        worker.as_ref().map(|w| w.list_jobs()).unwrap_or_default()
    }

    /// Cancel a job
    pub fn cancel_job(&self, job_id: u64) -> bool {
        let worker = self.worker.lock().unwrap();
        worker
            .as_ref()
            .map(|w| w.cancel_job(job_id))
            .unwrap_or(false)
    }

    /// Cancel all jobs
    pub fn cancel_all(&self) {
        let worker = self.worker.lock().unwrap();
        if let Some(w) = worker.as_ref() {
            w.cancel_all();
        }
    }

    /// Get job by track id (most recent job for that track)
    pub fn get_job_for_track(&self, track_id: i64) -> Option<AnalysisJob> {
        let worker = self.worker.lock().unwrap();
        let jobs = worker.as_ref()?;
        jobs.list_jobs()
            .into_iter()
            .filter(|j| j.track_id == track_id)
            .max_by_key(|j| j.id)
    }

    /// Cancel the most recent job for a track id
    pub fn cancel_for_track(&self, track_id: i64) {
        let job = self.get_job_for_track(track_id);
        if let Some(job) = job {
            self.cancel_job(job.id);
        }
    }

    /// Get active job count
    pub fn active_job_count(&self) -> usize {
        let worker = self.worker.lock().unwrap();
        worker.as_ref().map(|w| w.active_job_count()).unwrap_or(0)
    }

    /// Update configuration
    pub fn set_config(&mut self, config: AnalysisConfig) {
        self.config = config;
    }

    /// Get configuration
    pub fn config(&self) -> &AnalysisConfig {
        &self.config
    }
}

/// Tauri state management
pub fn init_analysis(app: &tauri::App, threads: usize, config: AnalysisConfig) -> AppResult<()> {
    let library = app.state::<crate::library::Library>();
    let tracks = library.tracks();
    let grids = library.grids();

    let mut manager = AnalysisManager::new(config);
    let rx = manager.init(threads, tracks, grids)?;

    // Forward progress events to the frontend via Tauri events
    let app_handle = app.handle().clone();
    tauri::async_runtime::spawn(async move {
        let mut rx = rx;
        while let Some(progress) = rx.recv().await {
            eprintln!(
                "[analysis-progress] job {} track {} stage {:?} {:.0}% {}",
                progress.job_id,
                progress.track_id,
                progress.stage,
                progress.progress * 100.0,
                progress.message
            );
            let _ = app_handle.emit("analysis-progress", progress);
        }
    });

    app.manage(manager);
    Ok(())
}

/// Default analysis configuration
pub fn default_config() -> AnalysisConfig {
    AnalysisConfig::default()
}
