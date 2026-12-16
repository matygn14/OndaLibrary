//! Settings-related Tauri commands

use crate::utils::config::AppConfig;
use crate::utils::error::AppResult;
use tauri::State;

// ===== Settings Commands =====

/// Get current settings
#[tauri::command]
pub fn get_settings(config: State<'_, AppConfig>) -> AppResult<AppConfig> {
    Ok(config.inner().clone())
}

/// Set audio output device
#[tauri::command]
pub fn set_audio_device(device_name: String, config: State<'_, AppConfig>) -> AppResult<()> {
    let mut cfg = config.inner().clone();
    cfg.audio.device_name = Some(device_name);
    cfg.save()?;
    // In a real app, you'd also notify the audio engine
    Ok(())
}

/// Set audio sample rate
#[tauri::command]
pub fn set_sample_rate(sample_rate: u32, config: State<'_, AppConfig>) -> AppResult<()> {
    let mut cfg = config.inner().clone();
    cfg.audio.sample_rate = sample_rate;
    cfg.save()?;
    Ok(())
}

/// Set number of analysis threads
#[tauri::command]
pub fn set_analysis_threads(threads: usize, config: State<'_, AppConfig>) -> AppResult<()> {
    let mut cfg = config.inner().clone();
    cfg.analysis.thread_count = threads.max(1);
    cfg.save()?;
    Ok(())
}

/// Set auto-analyze on import
#[tauri::command]
pub fn set_auto_analyze(enabled: bool, config: State<'_, AppConfig>) -> AppResult<()> {
    let mut cfg = config.inner().clone();
    cfg.library.auto_analyze_on_import = enabled;
    cfg.save()?;
    Ok(())
}
