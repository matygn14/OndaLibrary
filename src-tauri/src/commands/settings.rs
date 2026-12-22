//! Settings-related Tauri commands

use crate::utils::config::AppConfig;
use crate::utils::error::{AppError, AppResult};
use tauri::State;
use tauri_plugin_dialog::DialogExt;

/// Sample rates supported by the preview engine (Hz).
const SUPPORTED_SAMPLE_RATES: [u32; 4] = [44100, 48000, 88200, 96000];

/// Buffer sizes supported by the preview engine (frames).
const SUPPORTED_BUFFER_SIZES: [u32; 4] = [256, 512, 1024, 2048];

/// Master gain range (dB-ish linear factor): 0.0..=2.0
const MIN_MASTER_GAIN: f32 = 0.0;
const MAX_MASTER_GAIN: f32 = 2.0;

/// Analysis thread range (1..=64)
const MAX_ANALYSIS_THREADS: usize = 64;

/// Allowed analysis priorities
const VALID_PRIORITIES: [&str; 3] = ["low", "normal", "high"];

/// Allowed export targets
const VALID_EXPORT_TARGETS: [&str; 5] = ["usb", "rekordbox", "serato", "traktor", "engine"];

/// Allowed conversion formats
const VALID_CONVERT_FORMATS: [&str; 4] = ["mp3", "aac", "flac", "wav"];

/// Waveform zoom range (pixels per beat): 1..=16
const MAX_WAVEFORM_ZOOM: u8 = 16;

/// Allowed custom hotkey combos (stored uppercase; empty = no binding)
const VALID_HOTKEYS: [&str; 5] = ["", "Alt+G", "Ctrl+G", "Shift+G", "Ctrl+Shift+G"];

/// Helper: read-modify-save a field on the managed config.
///
/// After persisting to disk, replaces the managed in-memory state so that
/// subsequent `get_settings()` calls return the fresh value instead of a
/// stale clone. This is what makes settings changes (e.g. waveform color)
/// take effect immediately across the UI without an app restart.
fn update_config<F>(config: &State<'_, std::sync::Mutex<AppConfig>>, mutator: F) -> AppResult<()>
where
    F: FnOnce(&mut AppConfig),
{
    let mut cfg = config.lock().unwrap();
    mutator(&mut cfg);
    cfg.save()?; // save on the AppConfig through the guard
    Ok(())
}

// ===== Settings Commands =====

/// Get current settings
#[tauri::command]
pub fn get_settings(config: State<'_, std::sync::Mutex<AppConfig>>) -> AppResult<AppConfig> {
    let cfg = config.lock().unwrap();
    Ok(cfg.clone())
}

/// Set audio output device. An empty name clears the override and
/// restores the system default device.
#[tauri::command]
pub fn set_audio_device(
    device_name: String,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    let name = device_name.trim().to_string();
    update_config(&config, |cfg| {
        cfg.audio.device_name = if name.is_empty() { None } else { Some(name) };
    })
}

/// Set audio sample rate
#[tauri::command]
pub fn set_sample_rate(
    sample_rate: u32,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    if !SUPPORTED_SAMPLE_RATES.contains(&sample_rate) {
        return Err(AppError::Audio(
            crate::utils::error::AudioError::InvalidSampleRate(sample_rate.to_string()),
        ));
    }
    update_config(&config, |cfg| {
        cfg.audio.sample_rate = sample_rate;
    })
}

/// Set audio buffer size
#[tauri::command]
pub fn set_buffer_size(
    buffer_size: u32,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    if !SUPPORTED_BUFFER_SIZES.contains(&buffer_size) {
        return Err(AppError::Audio(
            crate::utils::error::AudioError::InvalidBufferSize(buffer_size.to_string()),
        ));
    }
    update_config(&config, |cfg| {
        cfg.audio.buffer_size = buffer_size;
    })
}

/// Set preview master gain (linear factor, 0.0..=2.0)
#[tauri::command]
pub fn set_master_gain(
    master_gain: f32,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    if !master_gain.is_finite() || master_gain < MIN_MASTER_GAIN || master_gain > MAX_MASTER_GAIN {
        return Err(AppError::Audio(
            crate::utils::error::AudioError::InvalidGain(master_gain.to_string()),
        ));
    }
    update_config(&config, |cfg| {
        cfg.audio.master_gain = master_gain;
    })
}

/// Enable or disable ASIO (Windows preview backend)
#[tauri::command]
pub fn set_use_asio(
    enabled: bool,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    update_config(&config, |cfg| {
        cfg.audio.use_asio = enabled;
    })
}

/// Set number of analysis threads
#[tauri::command]
pub fn set_analysis_threads(
    threads: usize,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    let threads = threads.clamp(1, MAX_ANALYSIS_THREADS);
    update_config(&config, |cfg| {
        cfg.analysis.thread_count = threads;
    })
}

/// Set analysis thread priority ("low", "normal", "high")
#[tauri::command]
pub fn set_analysis_priority(
    priority: String,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    let normalized = priority.to_ascii_lowercase();
    if !VALID_PRIORITIES.contains(&normalized.as_str()) {
        return Err(AppError::Analysis(
            crate::utils::error::AnalysisError::InvalidData(format!(
                "Invalid priority: {priority} (expected: low/normal/high)"
            )),
        ));
    }
    update_config(&config, |cfg| {
        cfg.analysis.priority = normalized;
    })
}

/// Set auto-analyze on import
#[tauri::command]
pub fn set_auto_analyze(
    enabled: bool,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    update_config(&config, |cfg| {
        cfg.library.auto_analyze_on_import = enabled;
    })
}

/// Set default export target ("usb", "rekordbox", "serato", "traktor", "engine")
#[tauri::command]
pub fn set_export_target(
    target: String,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    let normalized = target.to_ascii_lowercase();
    if !VALID_EXPORT_TARGETS.contains(&normalized.as_str()) {
        return Err(AppError::Export(crate::utils::error::ExportError::IoError(
            format!("Invalid export target: {target}"),
        )));
    }
    update_config(&config, |cfg| {
        cfg.export.default_target = normalized;
    })
}

/// Set whether export copies files or writes references only
#[tauri::command]
pub fn set_export_copy_files(
    copy_files: bool,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    update_config(&config, |cfg| {
        cfg.export.copy_files = copy_files;
    })
}

/// Set export conversion format ("mp3", "aac", "flac", "wav") or clear it
#[tauri::command]
pub fn set_export_convert_format(
    convert_format: Option<String>,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    let format = convert_format
        .as_deref()
        .map(str::trim)
        .filter(|f| !f.is_empty())
        .map(str::to_ascii_lowercase);
    let validated = match &format {
        Some(f) => {
            if !VALID_CONVERT_FORMATS.contains(&f.as_str()) {
                return Err(AppError::Export(crate::utils::error::ExportError::IoError(
                    format!("Invalid conversion format: {f} (expected: mp3/aac/flac/wav)"),
                )));
            }
            Some(f.clone())
        }
        None => None,
    };
    update_config(&config, |cfg| {
        cfg.export.convert_format = validated;
    })
}

/// Add a folder to the watched library folders
#[tauri::command]
pub fn add_watch_folder(
    folder: String,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    let path = std::path::PathBuf::from(folder.trim());
    if !path.is_absolute() {
        return Err(AppError::Library(
            crate::utils::error::LibraryError::InvalidPath(folder),
        ));
    }
    update_config(&config, |cfg| {
        if !cfg.library.watch_folders.iter().any(|p| p == &path) {
            cfg.library.watch_folders.push(path);
        }
    })
}

/// Remove a folder from the watched library folders
#[tauri::command]
pub fn remove_watch_folder(
    folder: String,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    let path = std::path::PathBuf::from(folder.trim());
    update_config(&config, |cfg| {
        cfg.library.watch_folders.retain(|p| p != &path);
    })
}

/// Show or hide beat-grid markers on the player waveform
#[tauri::command]
pub fn set_show_beat_markers(
    enabled: bool,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    update_config(&config, |cfg| {
        cfg.ui.show_beat_markers = enabled;
    })
}

/// Set the waveform zoom level (pixels per beat, clamped to 1..=MAX_WAVEFORM_ZOOM)
#[tauri::command]
pub fn set_waveform_zoom(
    zoom: u8,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    let zoom = zoom.clamp(1, MAX_WAVEFORM_ZOOM);
    update_config(&config, |cfg| {
        cfg.ui.waveform_zoom = zoom;
    })
}

/// Allowed waveform color modes (Rekordbox-style): monochrome blue, RGB gradient, 3-band
const VALID_WAVEFORM_COLORS: [&str; 3] = ["blue", "rgb", "3band"];

/// Set the waveform color mode ("blue", "rgb" or "3band")
#[tauri::command]
pub fn set_waveform_color(
    color: String,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    let normalized = color.trim().to_ascii_lowercase();
    if !VALID_WAVEFORM_COLORS.contains(&normalized.as_str()) {
        return Err(AppError::Config(format!(
            "Invalid waveform color: {color} (expected: blue/rgb/3band)"
        )));
    }
    update_config(&config, |cfg| {
        cfg.ui.waveform_color = normalized;
    })
}

/// Set the next-downbeat hotkey. Only a fixed set of combos is allowed
/// ("" means no custom binding).
#[tauri::command]
pub fn set_next_downbeat_hotkey(
    hotkey: String,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    let normalized = hotkey.trim().to_ascii_uppercase();
    let key = normalized.as_str();
    if !VALID_HOTKEYS.contains(&key) {
        return Err(AppError::Config(format!(
            "Invalid hotkey: {hotkey} (expected: '', 'Alt+G', 'Ctrl+G', 'Shift+G', 'Ctrl+Shift+G')"
        )));
    }
    update_config(&config, |cfg| {
        cfg.hotkeys.next_downbeat = key.to_string();
    })
}

/// Generate and export the iTunes-style library XML (iTunes Library.xml) to the configured masterdb folder.
/// The path is derived from config.library.masterdb_path.
#[tauri::command]
pub fn export_library_xml(
    config: State<'_, std::sync::Mutex<AppConfig>>,
    library: State<'_, crate::library::Library>,
) -> AppResult<String> {
    let masterdb_path = {
        let cfg = config.lock().unwrap();
        cfg.library
            .masterdb_path
            .clone()
            .ok_or_else(|| AppError::Config("masterdb_path not set in config".into()))?
    };

    // Derive the XML output path from the masterdb path (same folder, different filename)
    let masterdb_path_buf = std::path::PathBuf::from(masterdb_path);
    let xml_path = masterdb_path_buf
        .parent()
        .ok_or_else(|| AppError::Config("masterdb_path has no parent directory".into()))?
        .join("iTunes Library.xml");

    library.export_library_xml(&xml_path)?;

    Ok(xml_path.to_string_lossy().to_string())
}

/// Set the output path for the master database (masterdb).
/// The path is persisted in config.json.
#[tauri::command]
pub fn set_masterdb_path(
    path: String,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    let trimmed = path.trim().to_string();
    update_config(&config, |cfg| {
        cfg.library.masterdb_path = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        };
    })
}

/// Set whether to copy added files into the library folder
#[tauri::command]
pub fn set_copy_to_library(
    enabled: bool,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    update_config(&config, |cfg| {
        cfg.library.copy_to_library = enabled;
    })
}

/// Set whether to keep the library folder organized
#[tauri::command]
pub fn set_keep_library_organized(
    enabled: bool,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    update_config(&config, |cfg| {
        cfg.library.keep_library_organized = enabled;
    })
}

/// Set the UI language (e.g. "es", "en", "fr")
#[tauri::command]
pub fn set_language(
    language: String,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    let normalized = language.trim().to_ascii_lowercase();
    update_config(&config, |cfg| {
        cfg.ui.language = normalized;
    })
}

/// Set the UI text size in pixels
#[tauri::command]
pub fn set_text_size(size: u16, config: State<'_, std::sync::Mutex<AppConfig>>) -> AppResult<()> {
    update_config(&config, |cfg| {
        cfg.ui.text_size = size;
    })
}

/// Set the UI line height multiplier
#[tauri::command]
pub fn set_line_height(
    height: f32,
    config: State<'_, std::sync::Mutex<AppConfig>>,
) -> AppResult<()> {
    update_config(&config, |cfg| {
        cfg.ui.line_height = height;
    })
}

/// Open a native directory dialog to select the folder where the masterdb will be created.
/// Returns the selected folder path (without saving it to config).
#[tauri::command]
pub async fn pick_masterdb_folder(app: tauri::AppHandle) -> AppResult<Option<String>> {
    let path = app
        .dialog()
        .file()
        .set_title("Seleccionar carpeta para Base de Datos (masterdb)")
        .blocking_pick_folder();

    Ok(path.map(|p| p.to_string()))
}

/// Open a native directory dialog to select a music folder to import into the library.
/// Returns the selected folder path.
#[tauri::command]
pub async fn pick_import_folder(app: tauri::AppHandle) -> AppResult<Option<String>> {
    let path = app
        .dialog()
        .file()
        .set_title("Seleccionar carpeta para importar")
        .blocking_pick_folder();

    Ok(path.map(|p| p.to_string()))
}

/// Open a native file dialog to select a single audio track to import into the library.
/// Returns the selected file path.
#[tauri::command]
pub async fn pick_import_track(app: tauri::AppHandle) -> AppResult<Option<String>> {
    let file = app
        .dialog()
        .file()
        .set_title("Seleccionar pista de audio")
        .add_filter(
            "Archivos de audio",
            &["mp3", "flac", "ogg", "m4a", "aac", "wav", "opus"],
        )
        .blocking_pick_file();

    Ok(file.map(|p| p.to_string()))
}
