use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Audio configuration for the preview player
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioConfig {
    pub sample_rate: u32,
    pub buffer_size: u32,
    pub device_name: Option<String>,
    pub use_asio: bool,
    pub channels: u16,
}

impl Default for AudioConfig {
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

impl From<crate::utils::config::AudioConfig> for AudioConfig {
    fn from(config: crate::utils::config::AudioConfig) -> Self {
        Self {
            sample_rate: config.sample_rate,
            buffer_size: config.buffer_size,
            device_name: config.device_name,
            use_asio: config.use_asio,
            channels: 2,
        }
    }
}

/// A decoded audio track ready for preview playback
#[derive(Debug, Clone)]
pub struct DecodedTrack {
    pub track_id: i64,
    pub sample_rate: u32,
    pub channels: u16,
    pub duration_frames: u64,
    pub duration_ms: u64,
    pub data: Vec<f32>,         // Interleaved samples
    pub bit_depth: Option<i32>, // Source bit depth (e.g., 16, 24), when known
}

/// Preview player handle - tracks playback state
#[derive(Debug)]
pub struct PreviewHandle {
    pub track_id: i64,
    pub position: AtomicU64, // Sample frame position
    pub playing: AtomicBool,
    pub duration_frames: u64,
    pub sample_rate: u32,
    pub channels: u16,
}

impl Clone for PreviewHandle {
    fn clone(&self) -> Self {
        Self {
            track_id: self.track_id,
            position: AtomicU64::new(self.position.load(Ordering::Relaxed)),
            playing: AtomicBool::new(self.playing.load(Ordering::Relaxed)),
            duration_frames: self.duration_frames,
            sample_rate: self.sample_rate,
            channels: self.channels,
        }
    }
}

impl PreviewHandle {
    pub fn new(track_id: i64, decoded: &DecodedTrack) -> Self {
        Self {
            track_id,
            position: AtomicU64::new(0),
            playing: AtomicBool::new(false),
            duration_frames: decoded.duration_frames,
            sample_rate: decoded.sample_rate,
            channels: decoded.channels,
        }
    }

    pub fn get_position_ms(&self) -> u64 {
        let frames = self.position.load(Ordering::Relaxed);
        (frames * 1000) / self.sample_rate as u64
    }

    pub fn set_position_ms(&self, ms: u64) {
        let frames = (ms * self.sample_rate as u64) / 1000;
        self.position
            .store(frames.min(self.duration_frames), Ordering::Relaxed);
    }

    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::Relaxed)
    }

    pub fn set_playing(&self, playing: bool) {
        self.playing.store(playing, Ordering::Relaxed);
    }

    pub fn get_progress(&self) -> f32 {
        let pos = self.position.load(Ordering::Relaxed);
        if self.duration_frames == 0 {
            0.0
        } else {
            pos as f32 / self.duration_frames as f32
        }
    }
}

/// CPAL output device info
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDevice {
    pub name: String,
    pub is_default: bool,
    pub sample_rates: Vec<u32>,
    pub max_channels: u16,
}
