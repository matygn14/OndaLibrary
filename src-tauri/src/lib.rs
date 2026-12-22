//! OndaLibrary — DJ Library Manager & Exporter
//! Tauri 2 + React + Rust

pub mod analysis;
pub mod audio;
pub mod commands;
pub mod export;
pub mod library;
pub mod utils;

use crate::utils::error::AppResult;
use audio::AudioEngine;
use tauri::Manager;
use utils::config::AppConfig;

/// Initialize all Tauri state
fn init_state(app: &tauri::App) -> AppResult<()> {
    // Load config
    let config = AppConfig::load()?;
    let thread_count = config.analysis.thread_count;
    app.manage(std::sync::Mutex::new(config));

    // Initialize library (SQLite)
    library::init_library(app)?;

    // Initialize audio engine
    let app_config = app.state::<std::sync::Mutex<AppConfig>>();
    let app_audio_config = app_config.lock().unwrap().audio.clone();
    let audio_config = crate::audio::AudioConfig::from(app_audio_config);
    let audio_engine = AudioEngine::new(audio_config)?;
    app.manage(audio_engine);

    // Initialize analysis manager
    let analysis_config = crate::analysis::default_config();
    analysis::init_analysis(app, thread_count, analysis_config)?;

    // Initialize export manager
    export::init_export(app)?;

    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .setup(|app| {
            init_state(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // Audio commands
            commands::audio::preview_play,
            commands::audio::preview_pause,
            commands::audio::preview_resume,
            commands::audio::preview_seek,
            commands::audio::preview_position,
            commands::audio::preview_stop,
            commands::audio::get_devices,
            commands::audio::set_device,
            // Library commands
            commands::library::list_tracks,
            commands::library::get_track,
            commands::library::get_track_with_analysis,
            commands::library::import_folder,
            commands::library::create_playlist,
            commands::library::add_to_playlist,
            commands::library::remove_from_playlist,
            commands::library::get_playlist_tracks,
            commands::library::list_playlists,
            commands::library::delete_playlist,
            commands::library::update_track,
            commands::library::update_analysis,
            commands::library::update_cues,
            commands::library::get_cues,
            commands::library::delete_track,
            commands::library::remove_track_from_collection,
            commands::library::search_tracks,
            commands::library::import_rekordbox_xml,
            commands::library::import_track,
            // Analysis commands
            commands::analysis::analyze_track,
            commands::analysis::analyze_batch,
            commands::analysis::get_status,
            commands::analysis::cancel,
            // Export commands
            commands::export::export_to_usb,
            commands::export::export_to_rekordbox,
            commands::export::export_to_serato,
            commands::export::export_to_traktor,
            commands::export::export_to_engine,
            commands::export::get_jobs,
            // Settings commands
            commands::settings::get_settings,
            commands::settings::set_audio_device,
            commands::settings::set_sample_rate,
            commands::settings::set_buffer_size,
            commands::settings::set_master_gain,
            commands::settings::set_use_asio,
            commands::settings::set_analysis_threads,
            commands::settings::set_analysis_priority,
            commands::settings::set_auto_analyze,
            commands::settings::set_export_target,
            commands::settings::set_export_copy_files,
            commands::settings::set_export_convert_format,
            commands::settings::add_watch_folder,
            commands::settings::remove_watch_folder,
            commands::settings::set_show_beat_markers,
            commands::settings::set_waveform_zoom,
            commands::settings::set_waveform_color,
            commands::settings::set_next_downbeat_hotkey,
            commands::settings::export_library_xml,
            commands::settings::set_masterdb_path,
            commands::settings::pick_masterdb_folder,
            commands::settings::pick_import_folder,
            commands::settings::pick_import_track,
            commands::settings::set_copy_to_library,
            commands::settings::set_keep_library_organized,
            commands::settings::set_language,
            commands::settings::set_text_size,
            commands::settings::set_line_height,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
