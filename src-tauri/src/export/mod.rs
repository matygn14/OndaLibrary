//! Export module: export to USB / DJ software formats

pub mod engine;
pub mod job;
pub mod rekordbox;
pub mod serato;
pub mod traktor;
pub mod usb;

use crate::library::types::{ExportJob, ExportStatus};
use crate::utils::error::AppResult;
use std::path::PathBuf;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};
use tauri::Manager;

/// Export manager coordinating different export formats
pub struct ExportManager {
    jobs: Arc<Mutex<Vec<ExportJob>>>,
    next_job_id: AtomicU64,
}

impl ExportManager {
    pub fn new() -> Self {
        Self {
            jobs: Arc::new(Mutex::new(Vec::new())),
            next_job_id: AtomicU64::new(1),
        }
    }

    /// Create a new export job
    pub fn create_job(&self, mut job: ExportJob) -> AppResult<i64> {
        let job_id = self.next_job_id.fetch_add(1, Ordering::Relaxed);
        job.id = job_id as i64;

        self.jobs.lock().unwrap().push(job);
        Ok(job_id as i64)
    }

    /// Get job by ID
    pub fn get_job(&self, id: i64) -> Option<ExportJob> {
        self.jobs
            .lock()
            .unwrap()
            .iter()
            .find(|j| j.id == id)
            .cloned()
    }

    /// List all jobs
    pub fn list_jobs(&self) -> Vec<ExportJob> {
        self.jobs.lock().unwrap().clone()
    }

    /// Update job status
    pub fn update_job(&self, job: &ExportJob) {
        let mut jobs = self.jobs.lock().unwrap();
        if let Some(idx) = jobs.iter().position(|j| j.id == job.id) {
            jobs[idx] = job.clone();
        }
    }

    /// Start export job (spawns async task)
    pub fn start_export(&self, job_id: i64) -> AppResult<()> {
        // In a real implementation, this would spawn an async task
        // For now, just mark as running
        let mut jobs = self.jobs.lock().unwrap();
        if let Some(job) = jobs.iter_mut().find(|j| j.id == job_id) {
            job.status = ExportStatus::Running;
            job.progress = 0.0;
        }
        Ok(())
    }

    /// Export to USB folder structure
    pub fn export_usb(
        &self,
        playlist_id: Option<i64>,
        track_ids: Vec<i64>,
        target_path: PathBuf,
    ) -> AppResult<i64> {
        let job = crate::library::types::ExportJob {
            id: 0,
            job_type: "usb".to_string(),
            target_path: target_path.to_string_lossy().to_string(),
            source_type: if playlist_id.is_some() {
                "playlist".to_string()
            } else {
                "tracks".to_string()
            },
            source_id: playlist_id.map(|id| id.to_string()),
            status: crate::library::types::ExportStatus::Pending,
            progress: 0.0,
            error_message: None,
            created_at: chrono::Utc::now(),
            started_at: None,
            completed_at: None,
        };

        let job_id = self.create_job(job)?;

        // Update job with track IDs (for tracking)
        let mut jobs = self.jobs.lock().unwrap();
        if let Some(job) = jobs.iter_mut().find(|j| j.id == job_id) {
            // Store track IDs in error_message field temporarily
            job.error_message = Some(serde_json::to_string(&track_ids).unwrap_or_default());
        }

        // Spawn export task
        let jobs_clone = self.jobs.clone();
        let target = target_path.clone();
        let tracks = track_ids;

        std::thread::spawn(move || {
            let _ = usb::export_usb(job_id, tracks, target, jobs_clone);
        });

        Ok(job_id)
    }

    /// Export to Rekordbox
    pub fn export_rekordbox(
        &self,
        playlist_id: Option<i64>,
        track_ids: Vec<i64>,
        target_path: PathBuf,
    ) -> AppResult<i64> {
        let job = crate::library::types::ExportJob {
            id: 0,
            job_type: "rekordbox".to_string(),
            target_path: target_path.to_string_lossy().to_string(),
            source_type: if playlist_id.is_some() {
                "playlist".to_string()
            } else {
                "tracks".to_string()
            },
            source_id: playlist_id.map(|id| id.to_string()),
            status: crate::library::types::ExportStatus::Pending,
            progress: 0.0,
            error_message: None,
            created_at: chrono::Utc::now(),
            started_at: None,
            completed_at: None,
        };

        let job_id = self.create_job(job)?;

        let mut jobs = self.jobs.lock().unwrap();
        if let Some(job) = jobs.iter_mut().find(|j| j.id == job_id) {
            job.error_message = Some(serde_json::to_string(&track_ids).unwrap_or_default());
        }

        let jobs_clone = self.jobs.clone();
        let target = target_path.clone();
        let tracks = track_ids;

        std::thread::spawn(move || {
            let _ = rekordbox::export_rekordbox(job_id, tracks, target, jobs_clone);
        });

        Ok(job_id)
    }

    /// Export to Serato
    pub fn export_serato(
        &self,
        playlist_id: Option<i64>,
        track_ids: Vec<i64>,
        target_path: PathBuf,
    ) -> AppResult<i64> {
        let job = crate::library::types::ExportJob {
            id: 0,
            job_type: "serato".to_string(),
            target_path: target_path.to_string_lossy().to_string(),
            source_type: if playlist_id.is_some() {
                "playlist".to_string()
            } else {
                "tracks".to_string()
            },
            source_id: playlist_id.map(|id| id.to_string()),
            status: crate::library::types::ExportStatus::Pending,
            progress: 0.0,
            error_message: None,
            created_at: chrono::Utc::now(),
            started_at: None,
            completed_at: None,
        };

        let job_id = self.create_job(job)?;

        let mut jobs = self.jobs.lock().unwrap();
        if let Some(job) = jobs.iter_mut().find(|j| j.id == job_id) {
            job.error_message = Some(serde_json::to_string(&track_ids).unwrap_or_default());
        }

        let jobs_clone = self.jobs.clone();
        let target = target_path.clone();
        let tracks = track_ids;

        std::thread::spawn(move || {
            let _ = serato::export_serato(job_id, tracks, target, jobs_clone);
        });

        Ok(job_id)
    }

    /// Export to Traktor
    pub fn export_traktor(
        &self,
        playlist_id: Option<i64>,
        track_ids: Vec<i64>,
        target_path: PathBuf,
    ) -> AppResult<i64> {
        let job = crate::library::types::ExportJob {
            id: 0,
            job_type: "traktor".to_string(),
            target_path: target_path.to_string_lossy().to_string(),
            source_type: if playlist_id.is_some() {
                "playlist".to_string()
            } else {
                "tracks".to_string()
            },
            source_id: playlist_id.map(|id| id.to_string()),
            status: crate::library::types::ExportStatus::Pending,
            progress: 0.0,
            error_message: None,
            created_at: chrono::Utc::now(),
            started_at: None,
            completed_at: None,
        };

        let job_id = self.create_job(job)?;

        let mut jobs = self.jobs.lock().unwrap();
        if let Some(job) = jobs.iter_mut().find(|j| j.id == job_id) {
            job.error_message = Some(serde_json::to_string(&track_ids).unwrap_or_default());
        }

        let jobs_clone = self.jobs.clone();
        let target = target_path.clone();
        let tracks = track_ids;

        std::thread::spawn(move || {
            let _ = traktor::export_traktor(job_id, tracks, target, jobs_clone);
        });

        Ok(job_id)
    }

    /// Export to Engine DJ
    pub fn export_engine(
        &self,
        playlist_id: Option<i64>,
        track_ids: Vec<i64>,
        target_path: PathBuf,
    ) -> AppResult<i64> {
        let job = crate::library::types::ExportJob {
            id: 0,
            job_type: "engine".to_string(),
            target_path: target_path.to_string_lossy().to_string(),
            source_type: if playlist_id.is_some() {
                "playlist".to_string()
            } else {
                "tracks".to_string()
            },
            source_id: playlist_id.map(|id| id.to_string()),
            status: crate::library::types::ExportStatus::Pending,
            progress: 0.0,
            error_message: None,
            created_at: chrono::Utc::now(),
            started_at: None,
            completed_at: None,
        };

        let job_id = self.create_job(job)?;

        let mut jobs = self.jobs.lock().unwrap();
        if let Some(job) = jobs.iter_mut().find(|j| j.id == job_id) {
            job.error_message = Some(serde_json::to_string(&track_ids).unwrap_or_default());
        }

        let jobs_clone = self.jobs.clone();
        let target = target_path.clone();
        let tracks = track_ids;

        std::thread::spawn(move || {
            let _ = engine::export_engine(job_id, tracks, target, jobs_clone);
        });

        Ok(job_id)
    }

    /// Get jobs list
    pub fn get_jobs(
        &self,
        status: Option<crate::library::types::ExportStatus>,
    ) -> AppResult<Vec<crate::library::types::ExportJob>> {
        let jobs = self.jobs.lock().unwrap();
        let mut result = jobs.clone();

        if let Some(status_filter) = status {
            result.retain(|j| j.status == status_filter);
        }

        Ok(result)
    }
}

impl Default for ExportManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Tauri state management
pub fn init_export(app: &tauri::App) -> AppResult<()> {
    let manager = ExportManager::new();
    app.manage(manager);
    Ok(())
}
