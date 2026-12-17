use serde::Serialize;
use thiserror::Error;

/// Top-level application error
#[derive(Error, Debug, Serialize)]
#[serde(tag = "type", content = "message")]
pub enum AppError {
    #[error("Audio error: {0}")]
    Audio(#[from] AudioError),
    #[error("Library error: {0}")]
    Library(#[from] LibraryError),
    #[error("Analysis error: {0}")]
    Analysis(#[from] AnalysisError),
    #[error("Export error: {0}")]
    Export(#[from] ExportError),
    #[error("IO error: {0}")]
    Io(String),
    #[error("Database error: {0}")]
    Database(String),
    #[error("Serialization error: {0}")]
    Serde(String),
    #[error("Config error: {0}")]
    Config(String),
    #[error("Not found: {0}")]
    NotFound(String),
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Database(e.to_string())
    }
}

impl From<notify::Error> for AppError {
    fn from(e: notify::Error) -> Self {
        Self::Io(e.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        Self::Serde(e.to_string())
    }
}

/// Audio-related errors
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
    #[error("Preview not active")]
    PreviewNotActive,
    #[error("Unsupported format: {0}")]
    UnsupportedFormat(String),
    #[error("Resample error: {0}")]
    ResampleError(String),
    #[error("Invalid device: {0}")]
    InvalidDevice(String),
    #[error("Invalid sample rate: {0}")]
    InvalidSampleRate(String),
    #[error("Invalid buffer size: {0}")]
    InvalidBufferSize(String),
    #[error("Invalid master gain: {0}")]
    InvalidGain(String),
}

/// Library-related errors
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
    #[error("Metadata extraction failed: {0}")]
    MetadataError(String),
    #[error("Scanner error: {0}")]
    ScannerError(String),
    #[error("Invalid audio file: {0}")]
    InvalidAudioFile(String),
    #[error("Config error: {0}")]
    ConfigError(String),
    #[error("Import error: {0}")]
    ImportError(String),
}

/// Analysis-related errors
#[derive(Error, Debug, Serialize)]
pub enum AnalysisError {
    #[error("Decode failed: {0}")]
    DecodeFailed(String),
    #[error("Analysis cancelled")]
    Cancelled,
    #[error("Track already analyzed")]
    AlreadyAnalyzed,
    #[error("BPM detection failed: {0}")]
    BpmFailed(String),
    #[error("Key detection failed: {0}")]
    KeyFailed(String),
    #[error("Loudness analysis failed: {0}")]
    LoudnessFailed(String),
    #[error("Beatgrid generation failed: {0}")]
    BeatgridFailed(String),
    #[error("Analysis worker not initialized")]
    WorkerNotInitialized,
    #[error("Analysis worker error: {0}")]
    WorkerError(String),
    #[error("Invalid analysis data: {0}")]
    InvalidData(String),
    #[error("Chroma extraction failed: {0}")]
    ChromaError(String),
}

/// Export-related errors
#[derive(Error, Debug, Serialize)]
pub enum ExportError {
    #[error("Export job not found: {0}")]
    JobNotFound(i64),
    #[error("Target path not writable: {0}")]
    TargetNotWritable(String),
    #[error("File copy failed: {0}")]
    CopyFailed(String),
    #[error("Format write failed: {0}")]
    FormatWriteFailed(String),
    #[error("Cancelled")]
    Cancelled,
    #[error("No tracks to export")]
    NoTracks,
    #[error("IO error: {0}")]
    IoError(String),
}

impl From<std::io::Error> for ExportError {
    fn from(e: std::io::Error) -> Self {
        Self::IoError(e.to_string())
    }
}

impl From<AppError> for tauri::Error {
    fn from(e: AppError) -> Self {
        tauri::Error::Anyhow(anyhow::anyhow!(e))
    }
}

/// Result type alias for the application
pub type AppResult<T> = Result<T, AppError>;
