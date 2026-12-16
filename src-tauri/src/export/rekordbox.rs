//! Rekordbox XML export

use crate::library::types::{ExportJob, ExportStatus};
use crate::utils::error::{AppError, AppResult};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Export to Rekordbox XML + USB structure
pub fn export_rekordbox(
    job_id: i64,
    track_ids: Vec<i64>,
    target_path: PathBuf,
    jobs: Arc<Mutex<Vec<ExportJob>>>,
) -> AppResult<()> {
    // Update job status
    update_job_progress(&jobs, job_id, 0.1, "Preparing Rekordbox export...")?;

    // Create target directory structure
    std::fs::create_dir_all(&target_path)
        .map_err(|e| AppError::Export(crate::utils::error::ExportError::IoError(e.to_string())))?;

    // In a real implementation:
    // 1. Query tracks from database
    // 2. Copy audio files to USB structure
    // 3. Generate rekordbox.xml
    // 4. Generate .pdb database files

    update_job_progress(&jobs, job_id, 0.5, "Generating XML...")?;

    // Generate rekordbox.xml
    let xml_content = generate_rekordbox_xml(&track_ids)?;
    std::fs::write(target_path.join("rekordbox.xml"), xml_content)
        .map_err(|e| AppError::Export(crate::utils::error::ExportError::IoError(e.to_string())))?;

    update_job_progress(&jobs, job_id, 0.8, "Finalizing...")?;

    // Mark complete
    update_job_complete(&jobs, job_id)?;

    Ok(())
}

/// Generate Rekordbox XML content
fn generate_rekordbox_xml(_track_ids: &[i64]) -> AppResult<String> {
    // This is a simplified XML structure
    // Real Rekordbox XML is much more complex
    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<DJ_PLAYLISTS Version=\"1.0.0\">\n");
    xml.push_str("  <PRODUCT Name=\"OndaLibrary\" Version=\"1.0\" Company=\"OndaLibrary\"/>\n");
    xml.push_str("  <COLLECTION Entries=\"0\">\n");
    xml.push_str("  </COLLECTION>\n");
    xml.push_str("  <PLAYLISTS>\n");
    xml.push_str("    <NODE Type=\"0\" Name=\"ROOT\" Count=\"0\"/>\n");
    xml.push_str("  </PLAYLISTS>\n");
    xml.push_str("</DJ_PLAYLISTS>\n");

    Ok(xml)
}

/// Update job progress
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

/// Mark job complete
fn update_job_complete(jobs: &Arc<Mutex<Vec<ExportJob>>>, job_id: i64) -> AppResult<()> {
    let mut jobs = jobs.lock().unwrap();
    if let Some(job) = jobs.iter_mut().find(|j| j.id == job_id) {
        job.status = ExportStatus::Completed;
        job.progress = 1.0;
        job.error_message = Some("Export completed".to_string());
    }
    Ok(())
}
