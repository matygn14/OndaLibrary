//! Analysis types: jobs, results, beatgrid, progress

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Analysis job status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Cancelled,
}

/// Analysis job for a single track
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisJob {
    pub id: u64,
    pub track_id: i64,
    pub track_path: String,
    pub status: AnalysisStatus,
    pub progress: f32,
    pub error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

/// Analysis result for a track
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisResult {
    pub track_id: i64,
    pub bpm: f32,
    pub bpm_confidence: f32,
    pub key: String,
    #[serde(default)]
    pub is_minor: bool,
    #[serde(default)]
    pub camelot: String,
    pub key_confidence: f32,
    pub beatgrid: BeatGrid,
    pub loudness_lufs: f32,
    pub loudness_true_peak: f32,
    pub waveform_json: String,
    #[serde(default)]
    pub band_energy_json: String,
    pub analyzed_at: DateTime<Utc>,
}

/// Per-beat tempo information (Rekordbox ANLZ PQTZ compatible)
/// Stores tempo in centi-BPM (BPM * 100) like Rekordbox
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeatGridBeat {
    /// Beat number within measure (1-4 for 4/4 time)
    pub beat_number: u8,
    /// Tempo in centi-BPM (BPM * 100) - Rekordbox format
    pub tempo: u16,
    /// Beat time position in seconds
    pub time: f64,
}

/// Anchor for variable tempo beatgrid (Rekordbox Dynamic mode compatible)
/// Each anchor represents a tempo segment: (time_microseconds, bpm_centi, beat_number)
/// Matches Rekordbox's grid anchor format from rb_hp_focus.rs / model.rs
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GridAnchor {
    /// Anchor time in microseconds (integer for precision)
    pub time_us: i64,
    /// Tempo in centi-BPM (BPM * 100) - Rekordbox format
    pub bpm_centi: u16,
    /// Beat number (1-indexed, matches Rekordbox beat_number in anchor)
    pub beat_number: u32,
}

/// Beat grid with beats and downbeats (Rekordbox-compatible)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeatGrid {
    /// Beat positions in seconds
    pub beats: Vec<f64>,
    /// Downbeat positions in seconds (subset of beats)
    pub downbeats: Vec<f64>,
    /// Average BPM
    pub bpm: f32,
    /// Time signature (numerator, denominator) - typically (4, 4)
    pub time_signature: (u8, u8),
    /// Offset of first beat in seconds
    pub first_beat_offset: f64,
    /// Per-beat tempo details (for variable tempo / Dynamic mode)
    #[serde(default)]
    pub beat_details: Vec<BeatGridBeat>,
    /// Anchor-based tempo segments (Rekordbox Dynamic mode format)
    /// Empty for constant tempo, populated for variable tempo
    #[serde(default)]
    pub anchors: Vec<GridAnchor>,
}

/// Analysis progress for UI updates
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisProgress {
    pub job_id: u64,
    pub track_id: i64,
    pub stage: AnalysisStage,
    pub progress: f32, // 0.0 - 1.0
    pub message: String,
}

/// Analysis processing stages
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisStage {
    Decoding,
    ComputingOnsets,
    EstimatingTempo,
    DetectingKey,
    MeasuringLoudness,
    GeneratingWaveform,
    GeneratingBeatgrid,
    Saving,
    Complete,
}

/// Batch analysis request
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchAnalysisRequest {
    pub track_ids: Vec<i64>,
    pub force_reanalyze: bool,
}

/// Analysis configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisConfig {
    pub min_bpm: f32,
    pub max_bpm: f32,
    pub default_bpm: f32,
    /// Adaptive onset threshold as a sigma multiplier: the flux onset cutoff
    /// is `mean + onset_threshold * std` of the clip's spectral-flux curve.
    pub onset_threshold: f32,
    pub loudness_target_lufs: f32,
    pub beatgrid_min_beats: usize,
    pub beatgrid_max_beats: usize,
    /// Enable variable tempo analysis (Rekordbox Dynamic mode)
    pub variable_tempo: bool,
    /// Rekordbox-style exact tempo detection (tolerates beat breakdowns)
    pub exact_tempo_detection: bool,
}

impl Default for AnalysisConfig {
    fn default() -> Self {
        Self {
            min_bpm: 60.0,
            max_bpm: 200.0,
            default_bpm: 120.0,
            // Adaptive onset threshold as a sigma multiplier (threshold =
            // mean + k*std of the spectral-flux curve).
            onset_threshold: 2.5,
            loudness_target_lufs: -14.0,
            beatgrid_min_beats: 4,
            beatgrid_max_beats: 1024,
            variable_tempo: false,
            exact_tempo_detection: true,
        }
    }
}

/// Thread-safe analysis job handle for cancellation
pub struct AnalysisHandle {
    pub job_id: u64,
    pub cancelled: Arc<AtomicBool>,
    pub progress: Arc<AtomicU64>, // Store as u64 * 10000 for precision
    pub stage: Arc<AtomicU64>,    // Store AnalysisStage as u64
}

impl AnalysisHandle {
    pub fn new(job_id: u64) -> Self {
        Self {
            job_id,
            cancelled: Arc::new(AtomicBool::new(false)),
            progress: Arc::new(AtomicU64::new(0)),
            stage: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    pub fn set_progress(&self, progress: f32) {
        let val = (progress * 10000.0) as u64;
        self.progress.store(val, Ordering::Relaxed);
    }

    pub fn get_progress(&self) -> f32 {
        self.progress.load(Ordering::Relaxed) as f32 / 10000.0
    }

    pub fn get_cancelled_flag(&self) -> Arc<AtomicBool> {
        self.cancelled.clone()
    }

    pub fn set_stage(&self, stage: AnalysisStage) {
        self.stage.store(stage as u64, Ordering::Relaxed);
    }

    pub fn get_stage(&self) -> AnalysisStage {
        let val = self.stage.load(Ordering::Relaxed);
        match val {
            0 => AnalysisStage::Decoding,
            1 => AnalysisStage::ComputingOnsets,
            2 => AnalysisStage::EstimatingTempo,
            3 => AnalysisStage::DetectingKey,
            4 => AnalysisStage::MeasuringLoudness,
            5 => AnalysisStage::GeneratingWaveform,
            6 => AnalysisStage::GeneratingBeatgrid,
            7 => AnalysisStage::Saving,
            _ => AnalysisStage::Complete,
        }
    }
}

/// Analysis result stored in database
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredAnalysis {
    pub track_id: i64,
    pub bpm: f32,
    pub bpm_confidence: f32,
    pub key: String,
    #[serde(default)]
    pub is_minor: bool,
    #[serde(default)]
    pub camelot: String,
    pub key_confidence: f32,
    pub beatgrid_json: String,
    pub waveform_json: String,
    #[serde(default)]
    pub band_energy_json: String,
    pub loudness_lufs: f32,
    pub loudness_true_peak: f32,
    pub analyzed_at: DateTime<Utc>,
}
