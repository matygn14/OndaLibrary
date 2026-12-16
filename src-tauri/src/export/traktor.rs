//! Traktor NML export

use crate::library::types::ExportJob;
use crate::utils::error::{AppError, AppResult};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Export to Traktor NML format
pub fn export_traktor(
    job_id: i64,
    track_ids: Vec<i64>,
    target_path: PathBuf,
    jobs: Arc<Mutex<Vec<ExportJob>>>,
) -> AppResult<()> {
    update_job_progress(&jobs, job_id, 0.1, "Preparing Traktor export...")?;

    std::fs::create_dir_all(&target_path)
        .map_err(|e| AppError::Export(crate::utils::error::ExportError::IoError(e.to_string())))?;

    update_job_progress(&jobs, job_id, 0.5, "Generating NML file...")?;

    // Generate Traktor NML (XML) file
    let nml_content = generate_traktor_nml(&track_ids)?;
    std::fs::write(target_path.join("collection.nml"), nml_content)
        .map_err(|e| AppError::Export(crate::utils::error::ExportError::IoError(e.to_string())))?;

    update_job_progress(&jobs, job_id, 0.8, "Finalizing...")?;

    update_job_complete(&jobs, job_id)?;

    Ok(())
}

/// Generate Traktor NML content
fn generate_traktor_nml(_track_ids: &[i64]) -> AppResult<String> {
    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<NML VERSION=\"24\">\n");
    xml.push_str("  <HEAD>\n");
    xml.push_str("    <PRODUCT NAME=\"OndaLibrary\" VERSION=\"1.0\"/>\n");
    xml.push_str("    <COMPANY NAME=\"OndaLibrary\"/>\n");
    xml.push_str("  </HEAD>\n");
    xml.push_str("  <COLLECTION ENTRIES=\"0\"/>\n");
    xml.push_str("  <PLAYLISTS>\n");
    xml.push_str("    <NODE TYPE=\"FOLDER\" NAME=\"ROOT\"/>\n");
    xml.push_str("  </PLAYLISTS>\n");
    xml.push_str("</NML>\n");

    Ok(xml)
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
