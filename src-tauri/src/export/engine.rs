//! Engine DJ database export

use crate::library::types::ExportJob;
use crate::utils::error::{AppError, AppResult};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Export to Engine DJ format
pub fn export_engine(
    job_id: i64,
    track_ids: Vec<i64>,
    target_path: PathBuf,
    jobs: Arc<Mutex<Vec<ExportJob>>>,
) -> AppResult<()> {
    update_job_progress(&jobs, job_id, 0.1, "Preparing Engine DJ export...")?;

    std::fs::create_dir_all(&target_path)
        .map_err(|e| AppError::Export(crate::utils::error::ExportError::IoError(e.to_string())))?;

    update_job_progress(&jobs, job_id, 0.5, "Generating Engine DJ database...")?;

    // Engine DJ uses a SQLite database
    // This is a placeholder for the actual implementation
    let db_content = generate_engine_db(&track_ids)?;
    std::fs::write(target_path.join("EngineLibrary.db"), db_content)
        .map_err(|e| AppError::Export(crate::utils::error::ExportError::IoError(e.to_string())))?;

    update_job_progress(&jobs, job_id, 0.8, "Finalizing...")?;

    update_job_complete(&jobs, job_id)?;

    Ok(())
}

/// Generate Engine DJ database content
fn generate_engine_db(_track_ids: &[i64]) -> AppResult<Vec<u8>> {
    // Engine DJ database is a SQLite database
    // Real implementation would create proper SQLite schema
    let mut data = Vec::new();
    data.extend_from_slice(b"SQLite format 3\0");
    // Placeholder
    Ok(data)
}

fn update_job_progress(
    jobs: &Arc<Mutex<Vec<ExportJob>>>,
    job_id: i64,
    progress: f32,
    message: &str,
) -> AppResult<()> {
    let mut jobs = jobs.lock().unwrap();
    if let Some(job) = jobs.iter_mut().find(|j| j.id == job_id) {
        job.progress = progress;
        job.error_message = Some(message.to_string());
    }
    Ok(())
}

fn update_job_complete(jobs: &Arc<Mutex<Vec<ExportJob>>>, job_id: i64) -> AppResult<()> {
    let mut jobs = jobs.lock().unwrap();
    if let Some(job) = jobs.iter_mut().find(|j| j.id == job_id) {
        job.status = crate::library::types::ExportStatus::Completed;
        job.progress = 1.0;
        job.error_message = Some("Export completed".to_string());
    }
    Ok(())
}
