use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Track metadata stored in the library
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Track {
    pub id: i64,
    pub path: String,
    pub hash: String, // xxHash64 for change detection
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub bpm: Option<f32>,
    pub key: Option<String>, // e.g., "8A", "3B", "C Major"
    pub duration_ms: i64,
    pub sample_rate: Option<i32>,
    pub channels: Option<i32>,
    pub bitrate: Option<i32>,
    // Extended metadata read from file tags at import (null if the tag is absent)
    pub comment: Option<String>,
    pub composer: Option<String>,
    pub year: Option<i32>,
    pub label: Option<String>,
    pub track_number: Option<i32>,
    pub disc_number: Option<i32>,
    pub album_artist: Option<String>,
    pub remixer: Option<String>,
    pub original_artist: Option<String>,
    pub release_date: Option<String>,
    pub file_size: Option<i64>,
    pub created_date: Option<i64>, // file creation time, unix epoch seconds
    // Additional categories: tags where a standard key exists, app state otherwise
    pub rating: Option<i32>,     // normalized 0-100
    pub artwork: Option<String>, // data-URI (data:<mime>;base64,...)
    pub mix_dj: Option<String>,
    pub bit_depth: Option<i32>,
    pub message: Option<String>,
    pub color: Option<String>,
    pub my_label: Option<String>,
    pub attribute: Option<String>,
    pub preview: Option<String>,
    pub publish_track_info: Option<String>,
    pub dj_play: Option<String>,
    pub date_added: DateTime<Utc>,
    pub date_modified: DateTime<Utc>,
}

/// Track with analysis data included
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackWithAnalysis {
    pub track: Track,
    pub analysis: Option<AnalysisData>,
}

/// Analysis data stored separately
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisData {
    pub track_id: i64,
    pub bpm: f32,
    pub bpm_confidence: f32,
    pub key: String,
    /// Whether the detected key is a minor mode (false = major)
    #[serde(default)]
    pub is_minor: bool,
    /// Camelot wheel code (e.g. "6A" for Gm, "9B" for G major)
    #[serde(default)]
    pub camelot: String,
    pub key_confidence: f32,
    pub beatgrid_json: String, // Serialized BeatGrid
    pub waveform_json: String, // Serialized WaveformData
    #[serde(default)]
    pub band_energy_json: String, // Serialized BandEnergies (3-band, for colored waveforms)
    pub loudness_lufs: f32,
    pub loudness_true_peak: f32,
    pub analyzed_at: DateTime<Utc>,
}

/// Playlist
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub parent_id: Option<i64>,
    pub order_index: i32,
    #[serde(default)]
    pub children: Vec<Playlist>,
}

/// Cue point
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CuePoint {
    pub id: i64,
    pub track_id: i64,
    pub cue_type: CueType,
    pub position_beats: f64, // Beat-relative (for quantized UI)
    pub position_ms: i64,    // Absolute ms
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

/// Track filter for queries
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TrackFilter {
    pub query: Option<String>, // General search (title, artist, album)
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub bpm_min: Option<f32>,
    pub bpm_max: Option<f32>,
    pub key: Option<String>,
    pub playlist_id: Option<i64>,
    pub has_analysis: Option<bool>,
    pub date_from: Option<DateTime<Utc>>,
    pub date_to: Option<DateTime<Utc>>,
}

/// Pagination parameters
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Page {
    pub offset: i64,
    pub limit: i64,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            offset: 0,
            limit: 50,
        }
    }
}

/// Paged result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PagedResult<T> {
    pub items: Vec<T>,
    pub total: i64,
    pub offset: i64,
    pub limit: i64,
}

/// New track to insert (as extracted by the scanner)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewTrack {
    pub path: PathBuf,
    pub hash: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub duration_ms: u64,
    pub sample_rate: u32,
    pub channels: u16,
    pub bitrate: u32,
    pub comment: Option<String>,
    pub composer: Option<String>,
    pub year: Option<i32>,
    pub label: Option<String>,
    pub track_number: Option<i32>,
    pub disc_number: Option<i32>,
    pub album_artist: Option<String>,
    pub remixer: Option<String>,
    pub original_artist: Option<String>,
    pub release_date: Option<String>,
    pub file_size: Option<i64>,
    pub created_date: Option<i64>,
    pub rating: Option<i32>,
    pub artwork: Option<String>,
    pub mix_dj: Option<String>,
    pub bit_depth: Option<i32>,
    pub message: Option<String>,
    pub color: Option<String>,
    pub my_label: Option<String>,
    pub attribute: Option<String>,
    pub preview: Option<String>,
    pub publish_track_info: Option<String>,
    pub dj_play: Option<String>,
}

/// Progress reported during folder import
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImportProgress {
    pub total: u64,
    pub processed: u64,
    pub current_file: Option<String>,
}

/// Export job
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportJob {
    pub id: i64,
    pub job_type: String, // "usb", "rekordbox", "serato", "traktor", "engine"
    pub target_path: String,
    pub source_type: String,       // "playlist", "library", "tracks"
    pub source_id: Option<String>, // playlist ID or JSON track list
    pub status: ExportStatus,
    pub progress: f32,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ExportStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Cancelled,
}

/// Import result
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImportResult {
    pub imported: Vec<NewTrack>,
    pub imported_count: usize,
    pub skipped_count: usize,
    pub failed: Vec<(String, String)>,
    pub failed_count: usize,
}

/// Rekordbox XML import result
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RekordboxImportResult {
    pub tracks_imported: usize,
    pub tracks_skipped: usize,
    pub tracks_failed: usize,
    pub playlists_imported: usize,
    pub cues_imported: usize,
    pub beatgrids_imported: usize,
    pub errors: Vec<String>,
}

impl std::fmt::Display for CueType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            CueType::Hot => "hot",
            CueType::Memory => "memory",
            CueType::Load => "load",
            CueType::FadeIn => "fade_in",
            CueType::FadeOut => "fade_out",
        };
        f.write_str(s)
    }
}

impl std::fmt::Display for ExportStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            ExportStatus::Pending => "pending",
            ExportStatus::Running => "running",
            ExportStatus::Completed => "completed",
            ExportStatus::Failed => "failed",
            ExportStatus::Cancelled => "cancelled",
        };
        f.write_str(s)
    }
}
