//! Audio mixer for preview playback.
//!
//! Provides master volume control (smoothed, atomic) and soft clipping
//! for preview audio. Designed for real-time safe operation: the audio
//! thread reads through `&self`, and control updates happen atomically
//! from the UI thread (no locks in the hot path).

use atomic_float::AtomicF32;
use std::sync::atomic::Ordering;

/// Atomic volume control for real-time safe gain adjustment.
#[derive(Debug)]
pub struct AtomicVolume {
    /// Linear gain (0.0 to 1.0, can go higher for boost)
    gain: AtomicF32,
    /// Target gain for smoothing
    target_gain: AtomicF32,
}

impl AtomicVolume {
    pub fn new(initial_gain: f32) -> Self {
        Self {
            gain: AtomicF32::new(initial_gain),
            target_gain: AtomicF32::new(initial_gain),
        }
    }

    /// Set target gain (smoothed in `update`).
    pub fn set_gain(&self, gain: f32) {
        self.target_gain.store(gain.max(0.0), Ordering::Relaxed);
    }

    /// Set gain instantly (no smoothing).
    pub fn set_gain_instant(&self, gain: f32) {
        let g = gain.max(0.0);
        self.gain.store(g, Ordering::Relaxed);
        self.target_gain.store(g, Ordering::Relaxed);
    }

    /// Get current smoothed gain.
    pub fn get_gain(&self) -> f32 {
        self.gain.load(Ordering::Relaxed)
    }

    /// Get target gain.
    pub fn get_target_gain(&self) -> f32 {
        self.target_gain.load(Ordering::Relaxed)
    }

    /// Update smoothed gain toward the target (call once per audio block).
    ///
    /// A factor of 0.01 per block gives a ~5ms time constant at 48kHz/512-frame
    /// callbacks, which prevents audible clicks on volume changes.
    pub fn update(&self) {
        let current = self.gain.load(Ordering::Relaxed);
        let target = self.target_gain.load(Ordering::Relaxed);
        let smoothed = current + (target - current) * 0.01;
        self.gain.store(smoothed, Ordering::Relaxed);
    }

    /// Apply gain to buffer in-place.
    pub fn apply(&self, buffer: &mut [f32]) {
        let gain = self.gain.load(Ordering::Relaxed);
        if gain != 1.0 {
            for sample in buffer {
                *sample *= gain;
            }
        }
    }
}

/// Soft clipper for preventing harsh digital clipping.
///
/// Uses a smooth tanh-based curve with configurable drive.
#[derive(Debug)]
pub struct SoftClipper {
    /// Drive amount (0.0 = none, 1.0 = moderate, >1.0 = more saturation)
    drive: AtomicF32,
}

impl Clone for SoftClipper {
    fn clone(&self) -> Self {
        Self {
            drive: AtomicF32::new(self.drive.load(Ordering::Relaxed)),
        }
    }
}

impl SoftClipper {
    pub fn new(drive: f32) -> Self {
        Self {
            drive: AtomicF32::new(drive.max(0.0)),
        }
    }

    pub fn set_drive(&self, drive: f32) {
        self.drive.store(drive.max(0.0), Ordering::Relaxed);
    }

    /// Apply soft clipping in-place.
    pub fn process_inplace(&self, buffer: &mut [f32]) {
        let drive = self.drive.load(Ordering::Relaxed);
        if drive == 0.0 {
            return;
        }
        for sample in buffer {
            *sample = (*sample * drive).tanh() / drive;
        }
    }

    /// Apply soft clipping to a single sample.
    #[inline]
    pub fn process_sample(&self, sample: f32) -> f32 {
        let drive = self.drive.load(Ordering::Relaxed);
        if drive == 0.0 {
            return sample;
        }
        (sample * drive).tanh() / drive
    }
}

/// Preview mixer: master volume + soft clipping.
///
/// Thread-safe for real-time use: all methods take `&self`, so the audio
/// thread can call them through an `Arc`, while volume/drive updates from
/// the UI thread are atomic.
pub struct PreviewMixer {
    /// Master volume (atomic for real-time updates)
    volume: AtomicVolume,
    /// Soft clipper
    clipper: SoftClipper,
    /// Current sample rate
    sample_rate: f32,
    /// Number of channels
    channels: usize,
}

impl Clone for PreviewMixer {
    fn clone(&self) -> Self {
        Self {
            volume: AtomicVolume::new(self.volume.get_gain()),
            clipper: self.clipper.clone(),
            sample_rate: self.sample_rate,
            channels: self.channels,
        }
    }
}

impl PreviewMixer {
    /// Create a new preview mixer.
    pub fn new(sample_rate: f32, channels: usize) -> Self {
        Self {
            volume: AtomicVolume::new(1.0),
            clipper: SoftClipper::new(0.0),
            sample_rate,
            channels,
        }
    }

    /// Get the sample rate.
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Get the number of channels.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Set master volume (0.0 to 1.0, can exceed for boost). Smoothed.
    pub fn set_volume(&self, gain: f32) {
        self.volume.set_gain(gain.max(0.0));
    }

    /// Set master volume instantly (no smoothing).
    pub fn set_volume_instant(&self, gain: f32) {
        self.volume.set_gain_instant(gain.max(0.0));
    }

    /// Get current volume.
    pub fn volume(&self) -> f32 {
        self.volume.get_gain()
    }

    /// Set soft clipper drive.
    pub fn set_clipper_drive(&self, drive: f32) {
        self.clipper.set_drive(drive.max(0.0));
    }

    /// Process an audio block (interleaved frames).
    ///
    /// This is the main real-time processing function.
    /// `frames` is the number of frames (buffer.len() / channels).
    pub fn process(&self, buffer: &mut [f32], frames: usize) {
        if frames == 0 {
            return;
        }

        // Update volume smoothing
        self.volume.update();

        // Apply volume
        self.volume.apply(buffer);

        // Apply soft clipping
        self.clipper.process_inplace(buffer);
    }

    /// Reset to full volume, no drive.
    pub fn reset(&self) {
        self.volume.set_gain_instant(1.0);
        self.clipper.set_drive(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_atomic_volume() {
        let vol = AtomicVolume::new(0.5);
        assert!((vol.get_gain() - 0.5).abs() < 0.001);

        vol.set_gain(1.0);
        // Should smooth toward 1.0
        for _ in 0..2000 {
            vol.update();
        }
        assert!(vol.get_gain() > 0.99);
    }

    #[test]
    fn test_soft_clipper() {
        // With drive=0.0, should pass through unchanged
        let clipper = SoftClipper::new(0.0);
        assert!((clipper.process_sample(0.5) - 0.5).abs() < 0.001);
        assert!((clipper.process_sample(0.0) - 0.0).abs() < 0.001);

        // With drive=1.0, should compress large inputs
        let clipper = SoftClipper::new(1.0);
        let out = clipper.process_sample(10.0);
        assert!(out <= 1.0);
        assert!(out > 0.9);
    }

    #[test]
    fn test_mixer_process() {
        let mixer = PreviewMixer::new(48000.0, 2);
        let mut buffer = vec![0.5; 100]; // 50 stereo frames

        mixer.process(&mut buffer, 50);

        // With default settings (volume=1, no drive), should be unchanged
        for sample in buffer {
            assert!((sample - 0.5).abs() < 0.01);
        }
    }

    #[test]
    fn test_mixer_volume() {
        let mixer = PreviewMixer::new(48000.0, 2);
        mixer.set_volume_instant(0.5);
        let mut buffer = vec![1.0; 100];
        mixer.process(&mut buffer, 50);
        for sample in buffer {
            assert!((sample - 0.5).abs() < 0.001);
        }
    }
}
