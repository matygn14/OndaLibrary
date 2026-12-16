# OndaLibrary — Stage 1: Project Base + CI (Windows, macOS, Linux)

## Goal

Working Tauri + React + Rust project that:
- Compiles and runs on Windows, macOS, Linux
- Has CI pipeline building all three platforms
- Includes all dependencies for audio (cpal, symphonia), DB (rusqlite), analysis (rubato, rayon)
- Establishes module structure per ARCHITECTURE.md
- Passes `cargo fmt`, `cargo clippy`, `cargo test`, `npm run lint`, `npm run typecheck`

---

## Deliverables

| Item | Description |
|------|-------------|
| `src-tauri/Cargo.toml` | All dependencies, feature flags |
| `src-tauri/src/lib.rs` | Module declarations, command registration |
| `src-tauri/src/main.rs` | Entry point |
| `src-tauri/src/audio/mod.rs` | AudioEngine stub + types |
| `src-tauri/src/library/mod.rs` | Library stub + types |
| `src-tauri/src/analysis/mod.rs` | AnalysisWorker stub + types |
| `src-tauri/src/commands/mod.rs` | Command registration |
| `src-tauri/src/utils/error.rs` | Error types |
| `src-tauri/src/utils/config.rs` | AppConfig |
| `.github/workflows/ci.yml` | Matrix build for 3 OS |
| `package.json` | Scripts for dev, build, lint, typecheck |
| `tsconfig.json` | Strict TypeScript config |
| `README.md` | Updated with dev instructions |

---

## Step-by-Step Implementation

### 1. Update Cargo.toml (src-tauri)

```toml
[package]
name = "ondalibrary"
version = "0.1.0"
edition = "2024"
description = "Cross-platform DJ library and player"
license = "MIT"
repository = "https://github.com/yourname/ondalibrary"

[lib]
name = "ondalibrary_lib"
crate-type = ["staticlib", "cdylib", "rlib"]

[build-dependencies]
tauri-build = { version = "2", features = [] }

[dependencies]
# Tauri
tauri = { version = "2", features = [] }
tauri-plugin-opener = "2"
tauri-plugin-fs = "2"
tauri-plugin-dialog = "2"
tauri-plugin-shell = "2"
tauri-plugin-store = "2"

# Serialization
serde = { version = "1", features = ["derive"] }
serde_json = "1"
serde_bytes = "0.11"

# Error handling
thiserror = "2"
anyhow = "1"

# Async runtime
tokio = { version = "1", features = ["full", "rt-multi-thread"] }

# Audio
cpal = { version = "0.15", default-features = false, features = ["default"] }
symphonia = { version = "0.5", features = ["default", "vorbis", "mp3", "flac", "aac", "isomp4", "wav"] }
rubato = "0.15"           # Resampling
heapless = { version = "0.8", features = ["alloc"] }  # Lock-free queues
crossbeam = "0.8"         # Channels
parking_lot = "0.12"      # Fast mutex for config (not audio thread)
atomic-float = "0.1"      # AtomicF32

# Database
rusqlite = { version = "0.31", features = ["bundled", "modern_sqlite", "load_extension", "vtab"] }
rusqlite_migration = "0.1"

# Filesystem / Metadata
notify = { version = "6", features = ["crossbeam-channel"] }
lofty = "0.3"             # Tag reading (ID3, Vorbis, APE, MP4)
xxhash-rust = { version = "0.8", features = ["xxh3"] }

# Analysis
rayon = "1.10"
mezzanine = "0.3"         # Chroma features for key detection
hound = "3.5"             # WAV writing (for analysis debug)

# Utilities
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter", "fmt", "json"] }
directories = "5"         # Config/data dirs
uuid = { version = "1", features = ["v4", "serde"] }

[features]
default = ["cpal/default"]
# Platform-specific audio backends
asio = ["cpal/asio"]           # Windows ASIO
jack = ["cpal/jack"]           # Linux JACK
coreaudio = ["cpal/coreaudio"] # macOS
wasapi = ["cpal/wasapi"]       # Windows
alsa = ["cpal/alsa"]           # Linux

# Profile overrides
[profile.release]
codegen-units = 1
lto = true
opt-level = 3
panic = "abort"
strip = true

[profile.dev]
opt-level = 1
debug = true

[workspace]
members = []
resolver = "2"
```

### 2. Create Module Structure (src-tauri/src/)

```
src/
├── lib.rs
├── main.rs
├── audio/
│   ├── mod.rs
│   ├── types.rs
│   ├── engine.rs       # stub
│   ├── decoder.rs      # stub
│   ├── mixer.rs        # stub
│   ├── buffer.rs       # stub
│   └── asio.rs         # cfg(feature = "asio")
├── library/
│   ├── mod.rs
│   ├── types.rs
│   ├── db.rs           # stub
│   ├── repository.rs   # stub
│   └── scanner.rs      # stub
├── analysis/
│   ├── mod.rs
│   ├── types.rs
│   ├── bpm.rs          # stub
│   ├── key.rs          # stub
│   ├── loudness.rs     # stub
│   ├── beatgrid.rs     # stub
│   └── worker.rs       # stub
├── commands/
│   ├── mod.rs
│   ├── audio.rs        # stub
│   ├── library.rs      # stub
│   ├── analysis.rs     # stub
│   └── settings.rs     # stub
└── utils/
    ├── mod.rs
    ├── error.rs
    ├── config.rs
    ├── logging.rs
    └── constants.rs
```

### 3. Core Stubs (key files)

#### `src-tauri/src/utils/constants.rs`
```rust
pub const MAX_DECKS: usize = 4;
pub const DEFAULT_SAMPLE_RATE: u32 = 48000;
pub const DEFAULT_BUFFER_SIZE: u32 = 256;
pub const RING_BUFFER_CAPACITY: usize = 8192; // frames per channel
```

#### `src-tauri/src/utils/error.rs`
```rust
use thiserror::Error;
use serde::Serialize;

#[derive(Error, Debug, Serialize)]
#[serde(tag = "type", content = "message")]
pub enum AppError {
    #[error("Audio error: {0}")]
    Audio(#[from] AudioError),
    #[error("Library error: {0}")]
    Library(#[from] LibraryError),
    #[error("Analysis error: {0}")]
    Analysis(#[from] AnalysisError),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("Config error: {0}")]
    Config(String),
}

#[derive(Error, Debug, Serialize)]
pub enum AudioError {
    #[error("Device not found: {0}")]
    DeviceNotFound(String),
    #[error("Stream error: {0}")]
    StreamError(String),
    #[error("Decoder error: {0}")]
    DecoderError(String),
    #[error("Invalid deck index: {0}")]
    InvalidDeck(usize),
    #[error("Track not loaded")]
    TrackNotLoaded,
}

#[derive(Error, Debug, Serialize)]
pub enum LibraryError {
    #[error("Track not found: {0}")]
    TrackNotFound(i64),
    #[error("Playlist not found: {0}")]
    PlaylistNotFound(i64),
    #[error("Duplicate track: {0}")]
    DuplicateTrack(String),
    #[error("Invalid path: {0}")]
    InvalidPath(String),
}

#[derive(Error, Debug, Serialize)]
pub enum AnalysisError {
    #[error("Decode failed: {0}")]
    DecodeFailed(String),
    #[error("Analysis cancelled")]
    Cancelled,
    #[error("Track already analyzed")]
    AlreadyAnalyzed,
}

impl From<AppError> for tauri::Error {
    fn from(e: AppError) -> Self {
        tauri::Error::from(e.to_string())
    }
}
```

#### `src-tauri/src/utils/config.rs`
```rust
use serde::{Deserialize, Serialize};
use directories::ProjectDirs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub audio: AudioConfig,
    pub library: LibraryConfig,
    pub analysis: AnalysisConfig,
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisConfig {
    pub thread_count: usize,
    pub priority: String, // "low", "normal", "high"
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            audio: AudioConfig {
                sample_rate: crate::utils::constants::DEFAULT_SAMPLE_RATE,
                buffer_size: crate::utils::constants::DEFAULT_BUFFER_SIZE,
                device_name: None,
                use_asio: cfg!(target_os = "windows"),
                master_gain: 1.0,
            },
            library: LibraryConfig {
                watch_folders: vec![],
                auto_analyze_on_import: true,
            },
            analysis: AnalysisConfig {
                thread_count: num_cpus::get(),
                priority: "normal".into(),
            },
        }
    }
}

impl AppConfig {
    pub fn load() -> Result<Self, crate::utils::error::AppError> {
        let proj = ProjectDirs::from("com", "ondalibrary", "OndaLibrary")
            .ok_or_else(|| crate::utils::error::AppError::Config("No project dirs".into()))?;
        let config_path = proj.config_dir().join("config.json");
        
        if config_path.exists() {
            let content = std::fs::read_to_string(config_path)?;
            Ok(serde_json::from_str(&content)?)
        } else {
            Ok(Self::default())
        }
    }
    
    pub fn save(&self) -> Result<(), crate::utils::error::AppError> {
        let proj = ProjectDirs::from("com", "ondalibrary", "OndaLibrary")
            .ok_or_else(|| crate::utils::error::AppError::Config("No project dirs".into()))?;
        std::fs::create_dir_all(proj.config_dir())?;
        let config_path = proj.config_dir().join("config.json");
        std::fs::write(config_path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
}
```

#### `src-tauri/src/audio/types.rs`
```rust
use atomic_float::AtomicF32;
use std::sync::atomic::{AtomicU64, AtomicBool, Ordering};
use crate::utils::constants::MAX_DECKS;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Eq3Band {
    pub low: AtomicF32,
    pub mid: AtomicF32,
    pub high: AtomicF32,
}

impl Default for Eq3Band {
    fn default() -> Self {
        Self {
            low: AtomicF32::new(1.0),
            mid: AtomicF32::new(1.0),
            high: AtomicF32::new(1.0),
        }
    }
}

#[derive(Debug, Default)]
pub struct DeckHandle {
    pub index: usize,
    pub track_id: Option<i64>,
    pub gain: AtomicF32,
    pub eq: Eq3Band,
    pub position: AtomicU64,
    pub playing: AtomicBool,
    pub loaded: AtomicBool,
}

impl DeckHandle {
    pub fn new(index: usize) -> Self {
        Self { index, ..Default::default() }
    }
}

#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub sample_rate: u32,
    pub buffer_size: u32,
    pub device_name: Option<String>,
    pub use_asio: bool,
    pub channels: u16,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            sample_rate: crate::utils::constants::DEFAULT_SAMPLE_RATE,
            buffer_size: crate::utils::constants::DEFAULT_BUFFER_SIZE,
            device_name: None,
            use_asio: cfg!(target_os = "windows"),
            channels: 2,
        }
    }
}

pub enum DecodeCommand {
    LoadTrack { deck: usize, path: String, track_id: i64 },
    Seek { deck: usize, frame: u64 },
    Stop { deck: usize },
}
```

#### `src-tauri/src/audio/mod.rs`
```rust
pub mod types;
pub mod buffer;
pub mod decoder;
pub mod engine;
pub mod mixer;
#[cfg(feature = "asio")]
pub mod asio;

use std::sync::Arc;
use parking_lot::Mutex;
use crossbeam::channel::{bounded, Sender, Receiver};
use crate::audio::types::{EngineConfig, DeckHandle, DecodeCommand, MAX_DECKS};
use crate::utils::error::AudioError;

pub struct AudioEngine {
    config: EngineConfig,
    stream: Option<cpal::Stream>,
    decode_tx: Sender<DecodeCommand>,
    decode_rx: Receiver<DecodeCommand>,
    decks: [DeckHandle; MAX_DECKS],
    master_gain: atomic_float::AtomicF32,
    crossfader: atomic_float::AtomicF32,
    frame_counter: std::sync::atomic::AtomicU64,
}

impl AudioEngine {
    pub fn new(config: EngineConfig) -> Result<Self, AudioError> {
        let (decode_tx, decode_rx) = bounded(32);
        let mut decks: [DeckHandle; MAX_DECKS] = std::array::from_fn(DeckHandle::new);
        
        Ok(Self {
            config,
            stream: None,
            decode_tx,
            decode_rx,
            decks,
            master_gain: atomic_float::AtomicF32::new(1.0),
            crossfader: atomic_float::AtomicF32::new(0.0),
            frame_counter: std::sync::atomic::AtomicU64::new(0),
        })
    }
    
    pub fn start(&mut self) -> Result<(), AudioError> {
        // TODO: Initialize CPAL stream
        Ok(())
    }
    
    pub fn stop(&mut self) {
        self.stream = None;
    }
    
    pub fn load_deck(&self, deck: usize, path: &str, track_id: i64) -> Result<(), AudioError> {
        if deck >= MAX_DECKS { return Err(AudioError::InvalidDeck(deck)); }
        self.decode_tx.try_send(DecodeCommand::LoadTrack { 
            deck, path: path.into(), track_id 
        }).map_err(|_| AudioError::StreamError("Decode channel full".into()))?;
        Ok(())
    }
    
    pub fn play(&self, deck: usize) -> Result<(), AudioError> {
        if deck >= MAX_DECKS { return Err(AudioError::InvalidDeck(deck)); }
        self.decks[deck].playing.store(true, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }
    
    pub fn pause(&self, deck: usize) -> Result<(), AudioError> {
        if deck >= MAX_DECKS { return Err(AudioError::InvalidDeck(deck)); }
        self.decks[deck].playing.store(false, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }
    
    pub fn set_crossfader(&self, value: f32) {
        self.crossfader.store(value.clamp(0.0, 1.0), std::sync::atomic::Ordering::Relaxed);
    }
    
    pub fn set_master_gain(&self, value: f32) {
        self.master_gain.store(value.clamp(0.0, 2.0), std::sync::atomic::Ordering::Relaxed);
    }
    
    pub fn get_devices() -> Result<Vec<String>, AudioError> {
        // TODO: Enumerate CPAL devices
        Ok(vec![])
    }
}
```

#### `src-tauri/src/library/types.rs`
```rust
use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Track {
    pub id: i64,
    pub path: String,
    pub hash: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub bpm: Option<f32>,
    pub key: Option<String>,
    pub duration_ms: i64,
    pub sample_rate: Option<i32>,
    pub channels: Option<i32>,
    pub bitrate: Option<i32>,
    pub date_added: DateTime<Utc>,
    pub date_modified: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub parent_id: Option<i64>,
    pub order_index: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CuePoint {
    pub id: i64,
    pub track_id: i64,
    pub cue_type: CueType,
    pub position_beats: f64,
    pub position_ms: i64,
    pub color: Option<String>,
    pub label: Option<String>,
    pub hotkey: Option<i32>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum CueType {
    Hot,
    Memory,
    Load,
    FadeIn,
    FadeOut,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TrackFilter {
    pub query: Option<String>,
    pub artist: Option<String>,
    pub genre: Option<String>,
    pub bpm_min: Option<f32>,
    pub bpm_max: Option<f32>,
    pub key: Option<String>,
    pub playlist_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Page {
    pub offset: i64,
    pub limit: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PagedResult<T> {
    pub items: Vec<T>,
    pub total: i64,
    pub offset: i64,
    pub limit: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewTrack {
    pub path: String,
    pub hash: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub duration_ms: i64,
    pub sample_rate: Option<i32>,
    pub channels: Option<i32>,
    pub bitrate: Option<i32>,
}
```

#### `src-tauri/src/library/mod.rs`
```rust
pub mod types;
pub mod db;
pub mod repository;
pub mod scanner;

use crate::library::types::{Track, Playlist, CuePoint, TrackFilter, Page, PagedResult, NewTrack};
use crate::utils::error::{AppError, LibraryError};
use std::sync::Arc;
use rusqlite::Connection;

pub struct Library {
    pool: Arc<rusqlite::Connection>, // Will be replaced with pool
}

impl Library {
    pub fn new(db_path: &std::path::Path) -> Result<Self, AppError> {
        let conn = Connection::open(db_path)?;
        // Pragmas
        conn.execute("PRAGMA journal_mode = WAL", [])?;
        conn.execute("PRAGMA busy_timeout = 5000", [])?;
        conn.execute("PRAGMA foreign_keys = ON", [])?;
        conn.execute("PRAGMA synchronous = NORMAL", [])?;
        
        // Run migrations (stub)
        // crate::library::db::run_migrations(&conn)?;
        
        Ok(Self { pool: Arc::new(conn) })
    }
    
    pub fn list_tracks(&self, filter: TrackFilter, page: Page) -> Result<PagedResult<Track>, AppError> {
        // TODO: Implement
        Ok(PagedResult { items: vec![], total: 0, offset: page.offset, limit: page.limit })
    }
    
    pub fn get_track(&self, id: i64) -> Result<Option<Track>, AppError> {
        // TODO: Implement
        Ok(None)
    }
    
    pub fn insert_track(&self, track: &NewTrack) -> Result<i64, AppError> {
        // TODO: Implement
        Ok(0)
    }
    
    pub fn import_folder(&self, path: &std::path::Path) -> Result<Vec<Track>, AppError> {
        // TODO: Implement scanner
        Ok(vec![])
    }
}
```

#### `src-tauri/src/analysis/types.rs`
```rust
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisJob {
    pub track_id: i64,
    pub path: PathBuf,
    pub priority: JobPriority,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum JobPriority { Low, Normal, High }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisResult {
    pub track_id: i64,
    pub bpm: f32,
    pub bpm_confidence: f32,
    pub key: Key,
    pub key_confidence: f32,
    pub beatgrid: BeatGrid,
    pub loudness_lufs: f32,
    pub loudness_true_peak: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Key {
    pub tonic: PitchClass,
    pub mode: Mode,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum PitchClass { C, Cs, D, Ds, E, F, Fs, G, Gs, A, As, B }

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Mode { Major, Minor }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeatGrid {
    pub beats: Vec<Beat>,
    pub first_beat_ms: f64,
    pub bpm: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Beat {
    pub position_ms: f64,
    pub confidence: f32,
    pub is_downbeat: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum AnalysisProgress {
    Started { track_id: i64 },
    Stage { track_id: i64, stage: AnalysisStage, progress: f32 },
    Complete(AnalysisResult),
    Failed { track_id: i64, error: String },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisStage {
    Decoding,
    Bpm,
    Key,
    Loudness,
    Beatgrid,
}
```

#### `src-tauri/src/analysis/mod.rs`
```rust
pub mod types;
pub mod bpm;
pub mod key;
pub mod loudness;
pub mod beatgrid;
pub mod worker;

use crate::analysis::types::{AnalysisJob, AnalysisProgress, AnalysisResult};
use crate::utils::error::AnalysisError;
use std::sync::mpsc;
use rayon::ThreadPoolBuilder;

pub struct AnalysisWorker {
    pool: rayon::ThreadPool,
    job_tx: mpsc::Sender<AnalysisJob>,
    progress_rx: mpsc::Receiver<AnalysisProgress>,
}

impl AnalysisWorker {
    pub fn new(thread_count: usize) -> Result<Self, AnalysisError> {
        let pool = ThreadPoolBuilder::new()
            .num_threads(thread_count)
            .build()?;
        
        let (job_tx, job_rx) = mpsc::channel();
        let (progress_tx, progress_rx) = mpsc::channel();
        
        // Spawn worker loop
        std::thread::spawn(move || {
            for job in job_rx {
                let _ = Self::process_job(job, &progress_tx);
            }
        });
        
        Ok(Self { pool, job_tx, progress_rx })
    }
    
    fn process_job(job: AnalysisJob, progress_tx: &mpsc::Sender<AnalysisProgress>) -> Result<(), AnalysisError> {
        progress_tx.send(AnalysisProgress::Started { track_id: job.track_id }).ok();
        
        // TODO: Implement full analysis pipeline
        // 1. Decode full track
        // 2. Run BPM, Key, Loudness, Beatgrid in parallel
        // 3. Send progress updates
        // 4. Send complete result
        
        progress_tx.send(AnalysisProgress::Failed { 
            track_id: job.track_id, 
            error: "Not implemented".into() 
        }).ok();
        
        Ok(())
    }
    
    pub fn submit(&self, job: AnalysisJob) -> Result<(), AnalysisError> {
        self.job_tx.send(job).map_err(|_| AnalysisError::DecodeFailed("Channel closed".into()))
    }
    
    pub fn try_recv_progress(&self) -> Option<AnalysisProgress> {
        self.progress_rx.try_recv().ok()
    }
}
```

#### `src-tauri/src/commands/mod.rs`
```rust
pub mod audio;
pub mod library;
pub mod analysis;
pub mod settings;

use tauri::Manager;

pub fn register_commands(builder: tauri::Builder) -> tauri::Builder {
    builder
        .invoke_handler(tauri::generate_handler![
            // Audio
            audio::load_deck,
            audio::play,
            audio::pause,
            audio::seek,
            audio::set_crossfader,
            audio::set_eq,
            audio::set_master_gain,
            audio::get_devices,
            audio::set_device,
            audio::get_engine_state,
            // Library
            library::list_tracks,
            library::get_track,
            library::import_folder,
            library::create_playlist,
            library::add_to_playlist,
            library::remove_from_playlist,
            library::delete_track,
            library::search_tracks,
            // Analysis
            analysis::analyze_track,
            analysis::analyze_tracks_batch,
            analysis::get_analysis_status,
            analysis::cancel_analysis,
            // Settings
            settings::get_settings,
            settings::set_audio_device,
            settings::set_sample_rate,
            settings::set_buffer_size,
            settings::get_audio_devices,
        ])
}
```

#### `src-tauri/src/lib.rs`
```rust
mod audio;
mod library;
mod analysis;
mod commands;
mod utils;

use tauri::Manager;
use std::sync::{Arc, Mutex};
use crate::audio::AudioEngine;
use crate::library::Library;
use crate::analysis::AnalysisWorker;
use crate::utils::config::AppConfig;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let config = AppConfig::load().unwrap_or_default();
    
    let audio_engine = AudioEngine::new(config.audio.into()).expect("Failed to create audio engine");
    let library = Library::new(&dirs::data_dir().unwrap().join("ondalibrary").join("library.db"))
        .expect("Failed to open library");
    let analysis_worker = AnalysisWorker::new(config.analysis.thread_count)
        .expect("Failed to create analysis worker");
    
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .manage(Mutex::new(audio_engine))
        .manage(Arc::new(library))
        .manage(Mutex::new(analysis_worker))
        .setup(|app| {
            // Initialize audio engine
            let engine = app.state::<Mutex<AudioEngine>>();
            engine.lock().unwrap().start().ok();
            Ok(())
        })
        .invoke_handler(commands::register_commands(tauri::generate_handler![]))
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
```

#### `src-tauri/src/main.rs`
```rust
fn main() {
    ondalibrary_lib::run();
}
```

### 4. GitHub Actions CI (`.github/workflows/ci.yml`)

```yaml
name: CI

on:
  push:
    branches: [main, develop]
  pull_request:
    branches: [main, develop]

env:
  RUSTFLAGS: "-D warnings"
  CARGO_TERM_COLOR: always

jobs:
  check:
    name: Check (fmt, clippy, test)
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      
      - name: Install Rust
        uses: dtolnay/rust-toolchain@stable
        with:
          components: rustfmt, clippy
      
      - name: Cache cargo
        uses: Swatinem/rust-cache@v2
      
      - name: Check fmt
        run: cd src-tauri && cargo fmt --all --check
      
      - name: Check clippy
        run: cd src-tauri && cargo clippy --all-targets --all-features -- -D warnings
      
      - name: Run tests
        run: cd src-tauri && cargo test --all-features

  build-matrix:
    name: Build ${{ matrix.os }}
    needs: check
    strategy:
      matrix:
        include:
          - os: windows-latest
            rust_target: x86_64-pc-windows-msvc
            features: "default, asio"
            artifact_name: OndaLibrary-Windows
          - os: macos-latest
            rust_target: x86_64-apple-darwin
            features: "default"
            artifact_name: OndaLibrary-macOS
          - os: ubuntu-latest
            rust_target: x86_64-unknown-linux-gnu
            features: "default, jack"
            artifact_name: OndaLibrary-Linux
    runs-on: ${{ matrix.os }}
    steps:
      - uses: actions/checkout@v4
      
      - name: Install Rust
        uses: dtolnay/rust-toolchain@stable
        with:
          targets: ${{ matrix.rust_target }}
          components: rustfmt, clippy
      
      - name: Cache cargo
        uses: Swatinem/rust-cache@v2
      
      - name: Install system deps (Linux)
        if: runner.os == 'Linux'
        run: |
          sudo apt-get update
          sudo apt-get install -y libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libjack-jackd2-dev
      
      - name: Install system deps (Windows)
        if: runner.os == 'Windows'
        run: |
          # ASIO SDK not needed for cpal/asio feature (header-only)
      
      - name: Install Node
        uses: actions/setup-node@v4
        with:
          node-version: '20'
          cache: 'npm'
      
      - name: Install frontend deps
        run: npm ci
      
      - name: Build frontend
        run: npm run build
      
      - name: Build Tauri app
        uses: tauri-apps/tauri-action@v0
        env:
          GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}
        with:
          tagName: ${{ matrix.artifact_name }}-v__VERSION__
          releaseName: '${{ matrix.artifact_name }} v__VERSION__'
          releaseBody: 'See the assets to download this version.'
          releaseDraft: true
          prerelease: false
          args: --target ${{ matrix.rust_target }} --features ${{ matrix.features }}
      
      - name: Upload artifacts
        uses: actions/upload-artifact@v4
        with:
          name: ${{ matrix.artifact_name }}
          path: src-tauri/target/${{ matrix.rust_target }}/release/bundle/
          retention-days: 7

  frontend-check:
    name: Frontend (lint, typecheck)
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      
      - name: Install Node
        uses: actions/setup-node@v4
        with:
          node-version: '20'
          cache: 'npm'
      
      - name: Install deps
        run: npm ci
      
      - name: Lint
        run: npm run lint
      
      - name: Typecheck
        run: npm run typecheck
```

### 5. Frontend Config Updates

#### `package.json` (add scripts)
```json
{
  "scripts": {
    "dev": "vite",
    "build": "tsc && vite build",
    "preview": "vite preview",
    "tauri": "tauri",
    "lint": "eslint src --ext ts,tsx --report-unused-disable-directives --max-warnings 0",
    "typecheck": "tsc --noEmit",
    "test": "vitest run"
  },
  "devDependencies": {
    "@types/react": "^19.1.8",
    "@types/react-dom": "^19.1.6",
    "@vitejs/plugin-react": "^6.0.2",
    "typescript": "~6.0.3",
    "vite": "^8.0.16",
    "@tauri-apps/cli": "^2",
    "eslint": "^9.0.0",
    "@typescript-eslint/eslint-plugin": "^8.0.0",
    "@typescript-eslint/parser": "^8.0.0",
    "eslint-plugin-react-hooks": "^5.0.0",
    "vitest": "^2.0.0"
  }
}
```

#### `tsconfig.json` (strict)
```json
{
  "compilerOptions": {
    "target": "ES2022",
    "useDefineForClassFields": true,
    "lib": ["ES2022", "DOM", "DOM.Iterable"],
    "module": "ESNext",
    "skipLibCheck": true,
    "moduleResolution": "bundler",
    "allowImportingTsExtensions": true,
    "verbatimModuleSyntax": true,
    "resolveJsonModule": true,
    "isolatedModules": true,
    "noEmit": true,
    "jsx": "react-jsx",
    "strict": true,
    "noUnusedLocals": true,
    "noUnusedParameters": true,
    "noFallthroughCasesInSwitch": true,
    "noUncheckedIndexedAccess": true,
    "forceConsistentCasingInFileNames": true,
    "baseUrl": ".",
    "paths": {
      "@/*": ["src/*"]
    }
  },
  "include": ["src"],
  "references": [{ "path": "./tsconfig.node.json" }]
}
```

#### `eslint.config.js` (flat config)
```js
export default [
  { ignores: ["dist", "node_modules", "src-tauri"] },
  {
    files: ["**/*.{ts,tsx}"],
    languageOptions: {
      ecmaVersion: 2022,
      sourceType: "module",
      parserOptions: { ecmaFeatures: { jsx: true } },
    },
    settings: { react: { version: "19" } },
    plugins: {
      react: await import("eslint-plugin-react"),
      "react-hooks": await import("eslint-plugin-react-hooks"),
      "@typescript-eslint": await import("@typescript-eslint/eslint-plugin"),
    },
    rules: {
      ...(await import("@typescript-eslint/eslint-plugin")).configs.recommended.rules,
      "react-hooks/rules-of-hooks": "error",
      "react-hooks/exhaustive-deps": "warn",
      "react/react-in-jsx-scope": "off",
      "@typescript-eslint/no-unused-vars": ["error", { argsIgnorePattern: "^_" }],
    },
  },
];
```

---

## Verification Checklist

Run locally on each platform (or via CI):

| Check | Command | Expected |
|-------|---------|----------|
| Rust fmt | `cd src-tauri && cargo fmt --all --check` | Pass |
| Rust clippy | `cd src-tauri && cargo clippy --all-targets --all-features -- -D warnings` | Pass (0 warnings) |
| Rust tests | `cd src-tauri && cargo test --all-features` | Pass |
| Frontend lint | `npm run lint` | Pass |
| Frontend typecheck | `npm run typecheck` | Pass |
| Frontend build | `npm run build` | Pass |
| Tauri dev | `npm run tauri dev` | App launches |
| Tauri build (release) | `npm run tauri build` | Bundles created |

---

## Next Steps (Stage 2+)

| Stage | Focus |
|-------|-------|
| 2 | Audio engine: CPAL stream, Symphonia decoder, ring buffer, basic mixer |
| 3 | Library: SQLite migrations, scanner, metadata extraction, FTS5 search |
| 4 | Analysis: BPM, key, loudness, beatgrid workers + progress events |
| 5 | UI: Library browser, deck controls, waveform, settings |
| 6 | Polish: ASIO/Jack config, keyboard shortcuts, MIDI mapping, themes |

---

## Notes

- **ASIO on Windows**: Requires ASIO SDK headers. `cpal` with `asio` feature downloads them at build time via `asio-sys`. No manual install needed.
- **JACK on Linux**: Install `libjack-jackd2-dev` in CI. Runtime needs `jackd` running.
- **Database path**: Uses `dirs::data_dir()` → `~/AppData/Roaming/OndaLibrary` (Win), `~/Library/Application Support/OndaLibrary` (Mac), `~/.local/share/ondalibrary` (Linux).
- **Config file**: Same directory as database, named `config.json`.