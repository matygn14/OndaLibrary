# OndaLibrary — src-tauri Architecture Plan

## Module Overview

```
src/
├── lib.rs              # Tauri entry point, command registration
├── main.rs             # Binary entry (calls lib::run)
├── audio/              # Audio decode + preview playback (NOT real-time mixing)
├── library/            # Track library, SQLite persistence, scanning
├── analysis/           # Offline audio analysis (BPM, key, loudness, beatgrid)
├── export/             # Export to USB / DJ software formats
├── commands/           # Thin Tauri command handlers (delegate to modules)
└── utils/              # Shared: errors, config, logging
```

---

## 1. audio/ — Audio Decode & Preview Playback

**Goal**: Decode audio files for analysis and provide simple preview playback (play/pause/seek). No mixing, no decks, no real-time constraints.

### Files

| File | Responsibility |
|------|----------------|
| `mod.rs` | Public API: `AudioDecoder`, `PreviewPlayer`, `AudioConfig` |
| `decoder.rs` | Symphonia decoding, format conversion, resampling (rubato) |
| `preview.rs` | Simple CPAL playback: play, pause, seek, stop |
| `asio.rs` | ASIO-specific setup (Windows, `#[cfg(feature = "asio")]`) |

### Core Types

```rust
// audio/types.rs (re-exported from mod.rs)
pub struct AudioConfig {
    pub sample_rate: u32,        // 44100 / 48000 / 96000
    pub buffer_size: u32,        // frames per callback (256–1024)
    pub device_name: Option<String>,
    pub use_asio: bool,          // Windows only
}

pub struct DecodedTrack {
    pub sample_rate: u32,
    pub channels: u16,
    pub duration_frames: u64,
    pub data: Vec<f32>,          // Interleaved, mono or stereo
}

pub struct PreviewHandle {
    pub track_id: i64,
    pub position: std::sync::atomic::AtomicU64, // Sample frames
    pub playing: std::sync::atomic::AtomicBool,
    pub stream: Option<cpal::Stream>,
}
```

### Decoder Flow

```rust
// decoder.rs
pub fn decode_file(path: &Path, target_sr: u32) -> Result<DecodedTrack, AudioError> {
    let source = symphonia::default::get_probe()
        .format(&std::fs::File::open(path)?, ...)?
        .decode()?;
    
    let mut decoded = Vec::new();
    while let Ok(packet) = source.next_packet() {
        decoded.extend(packet.decode()?);
    }
    
    // Resample if needed (rubato)
    if source.spec().rate != target_sr {
        decoded = resample(decoded, source.spec().rate, target_sr, source.spec().channels)?;
    }
    
    // Convert to mono for analysis
    let mono = if source.spec().channels == 2 {
        downmix_to_mono(&decoded)
    } else {
        decoded
    };
    
    Ok(DecodedTrack { ... })
}
```

### Preview Player

```rust
// preview.rs
pub struct PreviewPlayer {
    config: AudioConfig,
    current: Option<PreviewHandle>,
}

impl PreviewPlayer {
    pub fn play(&mut self, track_id: i64, decoded: DecodedTrack, start_ms: u64) -> Result<(), AudioError>;
    pub fn pause(&mut self);
    pub fn seek(&mut self, position_ms: u64);
    pub fn stop(&mut self);
    pub fn get_position(&self) -> Option<u64>;
}
```

- Single track at a time
- Decodes full track to memory (OK for preview, max ~10 min tracks)
- CPAL callback reads from `Vec<f32>` with atomic position
- On seek: update atomic position, callback continues from new position

---

## 2. library/ — Track Library & Persistence

### Files

| File | Responsibility |
|------|----------------|
| `mod.rs` | Public API: `Library`, `TrackRepository`, `PlaylistRepository` |
| `db.rs` | Connection pool, migrations, pragmas (WAL, busy_timeout) |
| `repository.rs` | CRUD: tracks, playlists, cues, export jobs |
| `scanner.rs` | Folder watch (notify), metadata extraction (symphonia + lofty) |
| `types.rs` | `Track`, `Playlist`, `CuePoint`, `TrackFilter`, `PagedResult`, `ExportJob` |

### Database Schema (Migrations in `db.rs`)

```sql
-- Migration 1: Core tables
CREATE TABLE tracks (
    id INTEGER PRIMARY KEY,
    path TEXT NOT NULL UNIQUE,
    hash TEXT NOT NULL,           -- xxHash64 for change detection
    title TEXT, artist TEXT, album TEXT, genre TEXT,
    bpm REAL, key TEXT,           -- Analysis results (nullable)
    duration_ms INTEGER NOT NULL,
    sample_rate INTEGER, channels INTEGER, bitrate INTEGER,
    date_added INTEGER NOT NULL,  -- Unix ms
    date_modified INTEGER NOT NULL
);
CREATE INDEX idx_tracks_artist ON tracks(artist);
CREATE INDEX idx_tracks_bpm ON tracks(bpm);
CREATE INDEX idx_tracks_genre ON tracks(genre);

CREATE TABLE playlists (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    parent_id INTEGER REFERENCES playlists(id),
    order_index INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE playlist_tracks (
    playlist_id INTEGER REFERENCES playlists(id) ON DELETE CASCADE,
    track_id INTEGER REFERENCES tracks(id) ON DELETE CASCADE,
    order_index INTEGER NOT NULL,
    PRIMARY KEY (playlist_id, track_id)
);

CREATE TABLE cue_points (
    id INTEGER PRIMARY KEY,
    track_id INTEGER REFERENCES tracks(id) ON DELETE CASCADE,
    cue_type TEXT NOT NULL,       -- 'hot', 'memory', 'load', 'fade_in', 'fade_out'
    position_beats REAL NOT NULL, -- Beat-relative (for quantized UI)
    position_ms INTEGER NOT NULL, -- Absolute ms
    color TEXT, label TEXT, hotkey INTEGER
);

CREATE TABLE analysis (
    track_id INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
    bpm REAL, key TEXT,
    beatgrid_json TEXT NOT NULL,  -- Serialized BeatGrid
    loudness_lufs REAL,
    loudness_true_peak REAL,
    analyzed_at INTEGER NOT NULL
);

CREATE TABLE export_jobs (
    id INTEGER PRIMARY KEY,
    job_type TEXT NOT NULL,       -- 'usb', 'rekordbox', 'serato', 'traktor', 'engine'
    target_path TEXT NOT NULL,
    source_type TEXT NOT NULL,    -- 'playlist', 'library', 'tracks'
    source_id TEXT,               -- playlist ID or JSON track list
    status TEXT NOT NULL,         -- 'pending', 'running', 'completed', 'failed'
    progress REAL DEFAULT 0.0,
    error_message TEXT,
    created_at INTEGER NOT NULL,
    started_at INTEGER,
    completed_at INTEGER
);

-- Pragmas (set on every connection)
PRAGMA journal_mode = WAL;
PRAGMA busy_timeout = 5000;
PRAGMA foreign_keys = ON;
PRAGMA synchronous = NORMAL;
```

### Repository Patterns

```rust
// repository.rs
pub struct TrackRepository { pool: Arc<Mutex<Connection>> }

impl TrackRepository {
    pub fn list(&self, filter: TrackFilter, page: Page) -> Result<PagedResult<Track>>;
    pub fn get(&self, id: i64) -> Result<Option<Track>>;
    pub fn get_with_analysis(&self, id: i64) -> Result<Option<TrackWithAnalysis>>;
    pub fn insert(&self, track: &NewTrack) -> Result<i64>;
    pub fn update(&self, track: &Track) -> Result<()>;
    pub fn update_analysis(&self, track_id: i64, analysis: &AnalysisResult) -> Result<()>;
    pub fn update_cues(&self, track_id: i64, cues: &[CuePoint]) -> Result<()>;
    pub fn delete(&self, id: i64) -> Result<()>;
    pub fn search_fts(&self, query: &str, page: Page) -> Result<PagedResult<Track>>; // SQLite FTS5
    pub fn get_by_hash(&self, hash: &str) -> Result<Option<Track>>;
}
```

### Scanner

- `notify` crate for filesystem events (debounced 500ms)
- On new file: compute xxHash64, extract metadata via Symphonia (duration, SR, channels, bitrate) + Lofty (tags: title, artist, album, genre, cover art)
- Insert or update `tracks` row (upsert on path + hash)
- Emit Tauri event `library://track-added` for UI
- Optionally spawn analysis job if `auto_analyze_on_import` enabled

---

## 3. analysis/ — Offline Audio Analysis

**Runs on Rayon thread pool. Reports progress via Tauri events.**

### Files

| File | Responsibility |
|------|----------------|
| `mod.rs` | Public API: `AnalysisWorker`, `AnalysisResult` |
| `bpm.rs` | Onset detection → tempo estimation (autocorrelation + harmonic product spectrum) |
| `key.rs` | Chroma features (mezzanine) → Krumhansl-Schmuckler key profile matching |
| `loudness.rs` | EBU R128 / ITU-R BS.1770-4 (K-weighted, gated) |
| `beatgrid.rs` | Beat tracking (dynamic programming), downbeat detection, quantization |
| `worker.rs` | Rayon pool, job queue, progress callbacks, cancellation |

### Types

```rust
// analysis/types.rs
pub struct AnalysisJob {
    pub track_id: i64,
    pub path: PathBuf,
    pub priority: JobPriority,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobPriority { Low, Normal, High }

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
    pub first_beat_ms: f64,         // Offset of beat 0
    pub bpm: f32,                   // Average BPM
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
    Resampling,
    Bpm,
    Key,
    Loudness,
    Beatgrid,
}
```

### Worker Flow

```rust
// worker.rs
pub struct AnalysisWorker {
    pool: rayon::ThreadPool,
    job_tx: crossbeam::channel::Sender<AnalysisJob>,
    progress_rx: crossbeam::channel::Receiver<AnalysisProgress>,
}

impl AnalysisWorker {
    pub fn new(thread_count: usize) -> Result<Self, AnalysisError> { ... }
    
    pub fn submit(&self, job: AnalysisJob) -> Result<(), AnalysisError> { ... }
    
    pub fn try_recv_progress(&self) -> Option<AnalysisProgress> { ... }
    
    fn process_job(job: AnalysisJob, progress_tx: &crossbeam::channel::Sender<AnalysisProgress>) {
        progress_tx.send(AnalysisProgress::Started { track_id: job.track_id }).ok();
        
        // 1. Decode full track (mono, 44.1kHz for analysis)
        let audio = match decode_for_analysis(&job.path) {
            Ok(a) => a,
            Err(e) => { progress_tx.send(AnalysisProgress::Failed { ... }).ok(); return; }
        };
        progress_tx.send(AnalysisProgress::Stage { track_id: job.track_id, stage: AnalysisStage::Decoding, progress: 1.0 }).ok();
        
        // 2. Run analysis stages (some parallel, beatgrid depends on BPM)
        let bpm_result = analyze_bpm(&audio);
        progress_tx.send(AnalysisProgress::Stage { track_id: job.track_id, stage: AnalysisStage::Bpm, progress: 1.0 }).ok();
        
        let (key_result, loudness_result) = rayon::join(
            || analyze_key(&audio),
            || analyze_loudness(&audio),
        );
        progress_tx.send(AnalysisProgress::Stage { track_id: job.track_id, stage: AnalysisStage::Key, progress: 1.0 }).ok();
        progress_tx.send(AnalysisProgress::Stage { track_id: job.track_id, stage: AnalysisStage::Loudness, progress: 1.0 }).ok();
        
        let beatgrid_result = analyze_beatgrid(&audio, bpm_result.bpm);
        progress_tx.send(AnalysisProgress::Stage { track_id: job.track_id, stage: AnalysisStage::Beatgrid, progress: 1.0 }).ok();
        
        // 3. Combine and send result
        let result = AnalysisResult { ... };
        progress_tx.send(AnalysisProgress::Complete(result)).ok();
    }
}
```

---

## 4. export/ — Export to USB / DJ Software

### Files

| File | Responsibility |
|------|----------------|
| `mod.rs` | Public API: `ExportManager`, `ExportJob` |
| `rekordbox.rs` | Rekordbox XML + USB folder structure (PIONEER) |
| `serato.rs` | Serato crate files (crateName.crate) |
| `traktor.rs` | Traktor NML (XML) |
| `engine.rs` | Engine DJ database (SQLite + file copy) |
| `usb.rs` | Generic USB folder structure (artist/album/track) |
| `job.rs` | Export job queue, progress, cancellation |

### Export Types

```rust
// export/types.rs
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ExportTarget {
    Usb { path: PathBuf, structure: UsbStructure },
    Rekordbox { path: PathBuf, create_xml: bool },
    Serato { path: PathBuf, crate_name: String },
    Traktor { path: PathBuf, collection_name: String },
    Engine { path: PathBuf, library_name: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum UsbStructure {
    Flat,
    ByArtist,
    ByGenre,
    ByPlaylist,
}

pub struct ExportJob {
    pub id: i64,
    pub target: ExportTarget,
    pub track_ids: Vec<i64>,      // Empty = all tracks in source
    pub playlist_id: Option<i64>, // If exporting playlist
    pub copy_files: bool,         // Copy audio files or just metadata
    pub convert_format: Option<AudioFormat>, // Optional: convert to MP3/AAC
}

pub struct ExportProgress {
    pub job_id: i64,
    pub stage: ExportStage,
    pub current_track: Option<String>,
    pub completed: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ExportStage {
    Preparing,
    Analyzing,
    CopyingFiles,
    WritingMetadata,
    Finalizing,
}
```

### Rekordbox Export (Key Format)

- Generates `rekordbox.xml` with track metadata, cues, beatgrid
- Creates USB folder structure: `PIONEER/rekordbox/` + `CONTENTS/` with audio files
- Supports CDJ-3000, XDJ-XZ, etc.

### Serato Export

- Creates `.crate` files (binary format) + `_Serato_/Subcrates` directory
- Writes track metadata, cues, beatgrid to crate file

### Traktor Export

- Generates `collection.nml` (XML) with all tracks, playlists, cues
- Optionally copies audio files to target folder

### Engine DJ Export

- Creates Engine DJ SQLite database (`m.db`) + file structure
- Compatible with Prime 4, SC6000, etc.

---

## 5. commands/ — Tauri Command Handlers

**Thin layer: validate input → call module → return serializable result.**

### Files

| File | Commands |
|------|----------|
| `mod.rs` | `register_commands(builder)` — collects all |
| `audio.rs` | `preview_play`, `preview_pause`, `preview_seek`, `preview_stop`, `get_devices`, `set_device` |
| `library.rs` | `list_tracks`, `get_track`, `import_folder`, `create_playlist`, `add_to_playlist`, `remove_from_playlist`, `update_track`, `delete_track`, `search_tracks` |
| `analysis.rs` | `analyze_track`, `analyze_batch`, `get_analysis_status`, `cancel_analysis` |
| `export.rs` | `export_to_usb`, `export_to_rekordbox`, `export_to_serato`, `export_to_traktor`, `export_to_engine`, `get_export_jobs`, `cancel_export_job` |
| `settings.rs` | `get_settings`, `set_audio_device`, `set_analysis_threads`, `set_auto_analyze` |

### Command Pattern

```rust
// commands/audio.rs
#[tauri::command]
async fn preview_play(
    player: State<'_, Mutex<PreviewPlayer>>,
    track_id: i64,
    position_ms: Option<u64>,
) -> Result<(), AudioError> {
    let track = library::get_track(track_id).await?;
    let decoded = audio::decode_file(&track.path, 48000).await?;
    player.lock().unwrap().play(track_id, decoded, position_ms.unwrap_or(0))
}

// commands/library.rs
#[tauri::command]
async fn library_list_tracks(
    repo: State<'_, TrackRepository>,
    filter: TrackFilter,
    page: Page,
) -> Result<PagedResult<Track>> {
    repo.list(filter, page)
}

// commands/export.rs
#[tauri::command]
async fn export_to_rekordbox(
    manager: State<'_, ExportManager>,
    playlist_id: i64,
    target_path: String,
    copy_files: bool,
) -> Result<i64, ExportError> { // Returns job ID
    manager.submit_export(ExportTarget::Rekordbox { ... }, playlist_id, copy_files)
}
```

### State Management

- `PreviewPlayer` — `tauri::State<Mutex<PreviewPlayer>>` (single preview at a time)
- `Library` / `TrackRepository` / `PlaylistRepository` — `tauri::State<Arc<Library>>`
- `AnalysisWorker` — `tauri::State<Mutex<AnalysisWorker>>` (job queue + progress)
- `ExportManager` — `tauri::State<Mutex<ExportManager>>` (job queue + progress)
- `AppConfig` — `tauri::State<Arc<AppConfig>>`

---

## 6. utils/ — Shared Infrastructure

| File | Purpose |
|------|---------|
| `error.rs` | `AppError` (thiserror), `AudioError`, `LibraryError`, `AnalysisError`, `ExportError` — all implement `Serialize` for Tauri |
| `config.rs` | `AppConfig` (deserialized from config file in platform config dir) |
| `logging.rs` | `tracing` setup (file + stdout), `tracing-subscriber` with `EnvFilter` |
| `constants.rs | `MAX_DECKS = 1` (preview only), `DEFAULT_SAMPLE_RATE = 48000`, `DEFAULT_BUFFER_SIZE = 512` |
| `serialization.rs` | `serde` helpers: `Duration` as ms, `PathBuf` as string, `AtomicF32` serialization |

---

## Feature Flags (Cargo.toml)

```toml
[features]
default = ["cpal/default", "rusqlite/load_extension"]
# Audio backends (for preview)
asio = ["cpal/asio"]           # Windows ASIO
coreaudio = ["cpal/coreaudio"] # macOS (default)
wasapi = ["cpal/wasapi"]       # Windows (default)
alsa = ["cpal/alsa"]           # Linux (default)

# Optional
sentry = ["sentry", "tauri/sentry"]
```

---

## Dependency Graph

```
lib.rs
├── commands/
│   ├── audio.rs      → audio::PreviewPlayer, audio::Decoder
│   ├── library.rs    → library::TrackRepository, PlaylistRepository
│   ├── analysis.rs   → analysis::AnalysisWorker
│   ├── export.rs     → export::ExportManager
│   └── settings.rs   → audio::PreviewPlayer, utils::config
├── audio/
│   ├── decoder.rs    → symphonia, rubato
│   ├── preview.rs    → cpal, audio::Decoder
│   └── asio.rs       → cpal/asio (feature-gated)
├── library/
│   ├── db.rs         → rusqlite, rusqlite_migration
│   ├── repository.rs → db::Connection
│   └── scanner.rs    → notify, symphonia, lofty, xxhash-rust
├── analysis/
│   ├── worker.rs     → rayon, audio::decoder (for full decode)
│   └── *.rs          → mezzanine (chroma), rubato (resample)
├── export/
│   ├── *.rs          → library::repository, walkdir, zip
│   └── job.rs        → crossbeam, tauri::Emitter
└── utils/
    └── error.rs      → thiserror, serde
```

---

## Audio Preview Safety Checklist (audio/preview.rs)

- [ ] No allocations in CPAL callback (read from pre-decoded `Vec<f32>`)
- [ ] Position updated via `AtomicU64` (lock-free)
- [ ] Play/pause via `AtomicBool`
- [ ] Seek: update atomic position, callback continues seamlessly
- [ ] Stop: drop stream, join decode thread if any
- [ ] Device change: stop current, restart with new device config