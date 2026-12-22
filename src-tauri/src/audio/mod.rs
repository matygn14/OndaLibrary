pub mod buffer;
pub mod decoder;
pub mod mixer;
pub mod preview;
pub mod types;
pub mod utils;

// #[cfg(feature = "asio")]
// pub mod asio;

use crate::utils::error::AppError;

// Re-export public API
pub use buffer::{AudioRingBuffer, RingBufferHandle};
pub use decoder::{decode_file, decode_for_analysis};
pub use mixer::{AtomicVolume, PreviewMixer, SoftClipper};
pub use preview::PreviewPlayer;
pub use types::{AudioConfig, AudioDevice, DecodedTrack, PreviewHandle};
pub use utils::{convert_to_mono, convert_to_mono_general, resample_audio, verify_audio_file};

/// High-level audio engine for preview playback
pub struct AudioEngine {
    preview_player: PreviewPlayer,
}

/// Safety: AudioEngine contains a PreviewPlayer which is Send+Sync (see preview.rs).
/// All audio operations are serialized through the PreviewPlayer's internal Mutex.
unsafe impl Send for AudioEngine {}
unsafe impl Sync for AudioEngine {}

impl AudioEngine {
    /// Create a new audio engine
    pub fn new(config: AudioConfig) -> Result<Self, AppError> {
        let preview_player = PreviewPlayer::new(config)?;
        Ok(Self { preview_player })
    }

    /// Get available audio output devices
    pub fn get_devices(&self) -> Result<Vec<AudioDevice>, AppError> {
        self.preview_player.get_devices()
    }

    /// Start preview playback for a track
    pub fn preview_play(
        &self,
        track_id: i64,
        path: &str,
        start_ms: Option<u64>,
    ) -> Result<(), AppError> {
        // Decode the file
        let mut decoded = decode_file(
            std::path::Path::new(path),
            self.preview_player.sample_rate(),
        )?;
        decoded.track_id = track_id;

        // Start playback
        self.preview_player
            .play(track_id, decoded, start_ms.unwrap_or(0))
    }

    /// Pause preview playback
    pub fn preview_pause(&self) {
        self.preview_player.pause();
    }

    /// Resume preview playback
    pub fn preview_resume(&self) {
        self.preview_player.resume();
    }

    /// Seek preview to position (milliseconds)
    pub fn preview_seek(&self, position_ms: u64) {
        self.preview_player.seek(position_ms);
    }

    /// Stop preview playback
    pub fn preview_stop(&self) {
        self.preview_player.stop();
    }

    /// Get current playback position in milliseconds
    pub fn preview_position(&self) -> Option<u64> {
        self.preview_player.get_position()
    }

    /// Get current playback progress (0.0 to 1.0)
    pub fn preview_progress(&self) -> Option<f32> {
        self.preview_player.get_progress()
    }

    /// Check if currently playing
    pub fn is_preview_playing(&self) -> bool {
        self.preview_player.is_playing()
    }

    /// Get current track ID if playing
    pub fn current_preview_track(&self) -> Option<i64> {
        self.preview_player.current_track_id()
    }

    /// Decode a file for analysis (mono, 44.1kHz)
    pub fn decode_for_analysis(path: &std::path::Path) -> Result<DecodedTrack, AppError> {
        decode_for_analysis(path)
    }

    /// Get reference to preview player for advanced operations
    pub fn preview_player(&self) -> &PreviewPlayer {
        &self.preview_player
    }
}
