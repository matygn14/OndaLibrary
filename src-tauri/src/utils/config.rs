use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::utils::constants::{DEFAULT_BUFFER_SIZE, DEFAULT_SAMPLE_RATE, default_masterdb_path};
use crate::utils::error::AppError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub audio: AudioConfig,
    pub library: LibraryConfig,
    pub analysis: AnalysisConfig,
    pub export: ExportConfig,
    #[serde(default)]
    pub ui: UiConfig,
    #[serde(default)]
    pub hotkeys: HotkeyConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioConfig {
    pub sample_rate: u32,
    pub buffer_size: u32,
    pub device_name: Option<String>,
    pub use_asio: bool,
    pub master_gain: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryConfig {
    pub watch_folders: Vec<PathBuf>,
    pub auto_analyze_on_import: bool,
    /// Path to the master database file (masterdb) inside the configured library folder.
    /// This database contains ALL track metadata, analysis, cues, playlists, etc.
    /// Unlike iTunes Library.xml, this masterdb is not limited and stores everything.
    #[serde(default)]
    pub masterdb_path: Option<String>,
    /// Copy added files into the library folder
    #[serde(default = "default_copy_to_library")]
    pub copy_to_library: bool,
    /// Keep the library folder organized
    #[serde(default = "default_keep_library_organized")]
    pub keep_library_organized: bool,
}

fn default_copy_to_library() -> bool {
    true
}

fn default_keep_library_organized() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisConfig {
    pub thread_count: usize,
    pub priority: String, // "low", "normal", "high"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportConfig {
    pub default_target: String, // "usb", "rekordbox", "serato", "traktor", "engine"
    pub copy_files: bool,
    pub convert_format: Option<String>, // "mp3", "aac", etc.
}

/// Display options for the library UI
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiConfig {
    /// Show beat-grid markers on the player waveform
    #[serde(default = "default_show_beat_markers")]
    pub show_beat_markers: bool,
    /// Default zoom level of the waveform (pixels per beat)
    #[serde(default = "default_waveform_zoom")]
    pub waveform_zoom: u8,
    /// Waveform color mode: "blue", "rgb" or "3band"
    #[serde(default = "default_waveform_color")]
    pub waveform_color: String,
    /// Interface language (e.g. "es", "en", "fr")
    #[serde(default = "default_ui_language")]
    pub language: String,
    /// Text size in pixels for UI elements
    #[serde(default = "default_ui_text_size")]
    pub text_size: u16,
    /// Line height multiplier for UI elements
    #[serde(default = "default_ui_line_height")]
    pub line_height: f32,
}

fn default_show_beat_markers() -> bool {
    true
}

fn default_waveform_zoom() -> u8 {
    4
}

fn default_waveform_color() -> String {
    "blue".into()
}

fn default_ui_language() -> String {
    "es".into()
}

fn default_ui_text_size() -> u16 {
    14
}

fn default_ui_line_height() -> f32 {
    1.5
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            show_beat_markers: default_show_beat_markers(),
            waveform_zoom: default_waveform_zoom(),
            waveform_color: default_waveform_color(),
            language: default_ui_language(),
            text_size: default_ui_text_size(),
            line_height: default_ui_line_height(),
        }
    }
}

/// Custom keyboard shortcuts. Empty string = browser default binding
/// (or no binding, depending on the action).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HotkeyConfig {
    /// Keyboard shortcut that jumps to the next downbeat (e.g. "Ctrl+G")
    pub next_downbeat: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            audio: AudioConfig {
                sample_rate: DEFAULT_SAMPLE_RATE,
                buffer_size: DEFAULT_BUFFER_SIZE,
                device_name: None,
                use_asio: cfg!(target_os = "windows"),
                master_gain: 1.0,
            },
            library: LibraryConfig {
                watch_folders: vec![],
                auto_analyze_on_import: true,
                masterdb_path: default_masterdb_path(),
                copy_to_library: default_copy_to_library(),
                keep_library_organized: default_keep_library_organized(),
            },
            analysis: AnalysisConfig {
                thread_count: num_cpus::get(),
                priority: "normal".into(),
            },
            export: ExportConfig {
                default_target: "usb".into(),
                copy_files: true,
                convert_format: None,
            },
            ui: UiConfig::default(),
            hotkeys: HotkeyConfig {
                next_downbeat: String::new(),
            },
        }
    }
}

impl AppConfig {
    /// Get the platform-specific config directory
    fn config_dir() -> Result<PathBuf, AppError> {
        let proj = ProjectDirs::from("com", "ondalibrary", "OndaLibrary")
            .ok_or_else(|| AppError::Config("No project dirs found".into()))?;
        Ok(proj.config_dir().to_path_buf())
    }

    /// Get the config file path
    fn config_path() -> Result<PathBuf, AppError> {
        Ok(Self::config_dir()?.join("config.json"))
    }

    /// Load configuration from disk
    pub fn load() -> Result<Self, AppError> {
        let config_path = Self::config_path()?;

        if config_path.exists() {
            let content = std::fs::read_to_string(config_path)?;
            Ok(serde_json::from_str(&content)?)
        } else {
            Ok(Self::default())
        }
    }

    /// Save configuration to disk
    pub fn save(&self) -> Result<(), AppError> {
        let config_dir = Self::config_dir()?;
        std::fs::create_dir_all(&config_dir)?;
        let config_path = config_dir.join("config.json");
        std::fs::write(config_path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    /// Get the database path (legacy - used for config directory library.db)
    pub fn database_path() -> Result<PathBuf, AppError> {
        let proj = ProjectDirs::from("com", "ondalibrary", "OndaLibrary")
            .ok_or_else(|| AppError::Config("No project dirs found".into()))?;
        let data_dir = proj.data_dir();
        std::fs::create_dir_all(data_dir)?;
        Ok(data_dir.join("library.db"))
    }

    /// Get the master database path from config
    /// Returns the masterdb path if configured, otherwise falls back to the default database path
    pub fn masterdb_path(&self) -> Result<PathBuf, AppError> {
        if let Some(path) = &self.library.masterdb_path
            && !path.is_empty()
        {
            let path_buf = PathBuf::from(path);
            if let Some(parent) = path_buf.parent() {
                std::fs::create_dir_all(parent)?;
            }
            return Ok(path_buf);
        }
        // Fallback to default database path
        Self::database_path()
    }
}
