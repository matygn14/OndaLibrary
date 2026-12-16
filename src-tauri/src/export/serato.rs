//! Serato crate export

use crate::library::types::ExportJob;
use crate::utils::error::{AppError, AppResult};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Export to Serato crate format
pub fn export_serato(
    job_id: i64,
    track_ids: Vec<i64>,
    target_path: PathBuf,
    jobs: Arc<Mutex<Vec<ExportJob>>>,
) -> AppResult<()> {
    update_job_progress(&jobs, job_id, 0.1, "Preparing Serato export...")?;

    std::fs::create_dir_all(&target_path)
        .map_err(|e| AppError::Export(crate::utils::error::ExportError::IoError(e.to_string())))?;

    update_job_progress(&jobs, job_id, 0.5, "Generating crate file...")?;

    // Generate Serato crate file
    let crate_content = generate_serato_crate(&track_ids)?;
    std::fs::write(target_path.join("library.crate"), crate_content)
        .map_err(|e| AppError::Export(crate::utils::error::ExportError::IoError(e.to_string())))?;

    update_job_progress(&jobs, job_id, 0.8, "Finalizing...")?;

    update_job_complete(&jobs, job_id)?;

    Ok(())
}

/// Generate Serato crate file content (binary format)
fn generate_serato_crate(track_ids: &[i64]) -> AppResult<Vec<u8>> {
    // Serato crate format is a binary format
    // This is a placeholder - real implementation would write proper binary format
    let mut data = Vec::new();
    data.extend_from_slice(b"CRATE");
    data.extend_from_slice(&1u32.to_le_bytes()); // version
    data.extend_from_slice(&(track_ids.len() as u32).to_le_bytes());

    // In real implementation, write track metadata for each track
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
