pub mod config;
pub mod constants;
pub mod error;
pub mod logging;

// Re-export commonly used types
pub use config::AppConfig;
pub use constants::{DEFAULT_BUFFER_SIZE, DEFAULT_SAMPLE_RATE, MAX_DECKS};
pub use error::{AnalysisError, AppError, AppResult, AudioError, ExportError, LibraryError};
