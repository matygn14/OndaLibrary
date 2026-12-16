//! Analysis-related Tauri commands

use crate::analysis::AnalysisManager;
use crate::analysis::types::AnalysisJob;
use crate::utils::error::{AppError, AppResult};
use tauri::State;

// ===== Analysis Commands =====

/// Analyze a single track
#[tauri::command]
pub fn analyze_track(
    track_id: i64,
    path: String,
    manager: State<'_, AnalysisManager>,
) -> AppResult<u64> {
    manager.analyze_track(track_id, std::path::PathBuf::from(path))
}

/// Analyze multiple tracks
#[tauri::command]
pub fn analyze_batch(
    track_ids: Vec<i64>,
    paths: Vec<String>,
    manager: State<'_, AnalysisManager>,
) -> AppResult<Vec<u64>> {
    if track_ids.len() != paths.len() {
        return Err(AppError::Analysis(
            crate::utils::error::AnalysisError::InvalidData(
                "track_ids and paths must have same length".to_string(),
            ),
        ));
    }

    let mut handles = Vec::new();
    for (track_id, path) in track_ids.into_iter().zip(paths) {
        handles.push(manager.analyze_track(track_id, std::path::PathBuf::from(path))?);
    }
    Ok(handles)
}

/// Get analysis status for a track
#[tauri::command]
pub fn get_status(
    track_id: i64,
    manager: State<'_, AnalysisManager>,
) -> AppResult<Option<AnalysisJob>> {
    Ok(manager.get_job_for_track(track_id))
}

/// Cancel analysis job
#[tauri::command]
pub fn cancel(track_id: i64, manager: State<'_, AnalysisManager>) -> AppResult<()> {
    manager.cancel_for_track(track_id);
    Ok(())
}
