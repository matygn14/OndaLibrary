//! Export-related Tauri commands

use crate::export::ExportManager;
use crate::library::types::{ExportJob, ExportStatus};
use crate::utils::error::AppResult;
use std::path::PathBuf;
use tauri::State;

// ===== Export Commands =====

/// Export to USB folder structure
#[tauri::command]
pub fn export_to_usb(
    playlist_id: Option<i64>,
    track_ids: Vec<i64>,
    target_path: String,
    manager: State<'_, ExportManager>,
) -> AppResult<i64> {
    manager.export_usb(playlist_id, track_ids, PathBuf::from(target_path))
}

/// Export to Rekordbox XML + USB structure
#[tauri::command]
pub fn export_to_rekordbox(
    playlist_id: Option<i64>,
    track_ids: Vec<i64>,
    target_path: String,
    manager: State<'_, ExportManager>,
) -> AppResult<i64> {
    manager.export_rekordbox(playlist_id, track_ids, PathBuf::from(target_path))
}

/// Export to Serato crate
#[tauri::command]
pub fn export_to_serato(
    playlist_id: Option<i64>,
    track_ids: Vec<i64>,
    target_path: String,
    manager: State<'_, ExportManager>,
) -> AppResult<i64> {
    manager.export_serato(playlist_id, track_ids, PathBuf::from(target_path))
}

/// Export to Traktor NML
#[tauri::command]
pub fn export_to_traktor(
    playlist_id: Option<i64>,
    track_ids: Vec<i64>,
    target_path: String,
    manager: State<'_, ExportManager>,
) -> AppResult<i64> {
    manager.export_traktor(playlist_id, track_ids, PathBuf::from(target_path))
}

/// Export to Engine DJ
#[tauri::command]
pub fn export_to_engine(
    playlist_id: Option<i64>,
    track_ids: Vec<i64>,
    target_path: String,
    manager: State<'_, ExportManager>,
) -> AppResult<i64> {
    manager.export_engine(playlist_id, track_ids, PathBuf::from(target_path))
}

/// List export jobs with progress
#[tauri::command]
pub fn get_jobs(
    status: Option<ExportStatus>,
    manager: State<'_, ExportManager>,
) -> AppResult<Vec<ExportJob>> {
    manager.get_jobs(status)
}
