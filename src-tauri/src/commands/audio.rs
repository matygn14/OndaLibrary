//! Audio-related Tauri commands

use crate::audio::{AudioDevice, AudioEngine};
use crate::utils::error::AppResult;
use tauri::State;

/// Start preview playback
#[tauri::command]
pub fn preview_play(
    track_id: i64,
    path: String,
    start_ms: Option<u64>,
    engine: State<'_, AudioEngine>,
) -> AppResult<()> {
    engine.preview_play(track_id, &path, start_ms)
}

/// Pause preview playback
#[tauri::command]
pub fn preview_pause(engine: State<'_, AudioEngine>) -> AppResult<()> {
    engine.preview_pause();
    Ok(())
}

/// Resume preview playback
#[tauri::command]
pub fn preview_resume(engine: State<'_, AudioEngine>) -> AppResult<()> {
    engine.preview_resume();
    Ok(())
}

/// Seek preview to position (milliseconds)
#[tauri::command]
pub fn preview_seek(position_ms: u64, engine: State<'_, AudioEngine>) -> AppResult<()> {
    engine.preview_seek(position_ms);
    Ok(())
}

/// Get current preview playback position in milliseconds
/// Returns `None` (serialized as `null`) when no track is loaded.
#[tauri::command]
pub fn preview_position(engine: State<'_, AudioEngine>) -> Option<u64> {
    engine.preview_position()
}

/// Stop preview playback
#[tauri::command]
pub fn preview_stop(engine: State<'_, AudioEngine>) -> AppResult<()> {
    engine.preview_stop();
    Ok(())
}

/// Get available audio output devices
#[tauri::command]
pub fn get_devices(engine: State<'_, AudioEngine>) -> AppResult<Vec<AudioDevice>> {
    engine.get_devices()
}

/// Set audio output device
#[tauri::command]
pub fn set_device(device_name: String, engine: State<'_, AudioEngine>) -> AppResult<()> {
    engine.preview_player().set_device(device_name)?;
    Ok(())
}
