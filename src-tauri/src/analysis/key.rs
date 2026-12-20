//! Key detection using chroma features and Krumhansl-Schmuckler algorithm

use crate::analysis::types::{AnalysisHandle, AnalysisStage};
use crate::audio::decoder::decode_file;
use crate::audio::utils::{convert_to_mono, resample_audio};
use crate::utils::error::{AppError, AppResult};

/// Key detection configuration
#[derive(Debug, Clone)]
pub struct KeyConfig {
    pub sample_rate: u32,
}

impl Default for KeyConfig {
    fn default() -> Self {
        Self { sample_rate: 48000 }
    }
}

/// Musical keys
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Key {
    C,
    CSharp,
    D,
    DSharp,
    E,
    F,
    FSharp,
    G,
    GSharp,
    A,
    ASharp,
    B,
}

impl Key {
    pub fn from_index(index: usize) -> Self {
        match index % 12 {
            0 => Key::C,
            1 => Key::CSharp,
            2 => Key::D,
            3 => Key::DSharp,
            4 => Key::E,
            5 => Key::F,
            6 => Key::FSharp,
            7 => Key::G,
            8 => Key::GSharp,
            9 => Key::A,
            10 => Key::ASharp,
            11 => Key::B,
            _ => Key::C,
        }
    }

    #[allow(clippy::inherent_to_string)]
    pub fn to_string(&self) -> String {
        match self {
            Key::C => "C".to_string(),
            Key::CSharp => "C#".to_string(),
            Key::D => "D".to_string(),
            Key::DSharp => "D#".to_string(),
            Key::E => "E".to_string(),
            Key::F => "F".to_string(),
            Key::FSharp => "F#".to_string(),
            Key::G => "G".to_string(),
            Key::GSharp => "G#".to_string(),
            Key::A => "A".to_string(),
            Key::ASharp => "A#".to_string(),
            Key::B => "B".to_string(),
        }
    }

    pub fn to_camelot(&self, is_minor: bool) -> String {
        let major_camelot = [
            "8B", "3B", "10B", "5B", "12B", "7B", "2B", "9B", "4B", "11B", "6B", "1B",
        ];
        let minor_camelot = [
            "5A", "12A", "7A", "2A", "9A", "4A", "11A", "6A", "1A", "8A", "3A", "10A",
        ];
        let idx = *self as usize;
        if is_minor {
            minor_camelot[idx].to_string()
        } else {
            major_camelot[idx].to_string()
        }
    }
}

/// Key with mode (major/minor)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyResult {
    pub key: Key,
    pub is_minor: bool,
    pub confidence: f32,
    pub camelot: String,
}

/// Krumhansl-Schmuckler key profiles
const MAJOR_PROFILE: [f64; 12] = [
    6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
];

const MINOR_PROFILE: [f64; 12] = [
    6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
];

/// Detect key from audio file
pub fn detect_key(
    path: &std::path::Path,
    config: &KeyConfig,
    handle: &AnalysisHandle,
) -> AppResult<KeyResult> {
    handle.set_progress(0.1);
    handle.set_stage(AnalysisStage::DetectingKey);

    // Decode audio at the target sample rate
    let decoded = decode_file(path, config.sample_rate)?;

    // Check cancellation
    if handle.is_cancelled() {
        return Err(AppError::Analysis(
            crate::utils::error::AnalysisError::Cancelled,
        ));
    }

    // Resample if needed
    let audio = if decoded.sample_rate != config.sample_rate {
        handle.set_progress(0.2);
        resample_audio(
            decoded.data,
            decoded.sample_rate,
            config.sample_rate,
            decoded.channels,
        )?
    } else {
        decoded.data
    };

    // Convert to mono
    let mono = if decoded.channels == 2 {
        convert_to_mono(&audio)
    } else {
        audio
    };

    handle.set_progress(0.4);

    // Extract chroma features
    let chroma = extract_chroma(&mono, config.sample_rate);

    handle.set_progress(0.7);

    // Apply Krumhansl-Schmuckler algorithm
    let result = krumhansl_schmuckler(&chroma);

    handle.set_progress(0.9);

    Ok(result)
}

/// Detect key from pre-decoded mono audio buffer (for unified analysis pipeline)
pub fn detect_key_from_audio(
    mono_audio: &[f32],
    sample_rate: u32,
    _config: &KeyConfig,
    handle: &AnalysisHandle,
) -> AppResult<KeyResult> {
    handle.set_progress(0.4);

    // Extract chroma features
    let chroma = extract_chroma(mono_audio, sample_rate);

    handle.set_progress(0.7);

    // Apply Krumhansl-Schmuckler algorithm
    let result = krumhansl_schmuckler(&chroma);

    handle.set_progress(0.9);

    Ok(result)
}

/// Extract chroma features (windowed FFT magnitude bins mapped to pitch classes)
fn extract_chroma(audio: &[f32], sample_rate: u32) -> [f64; 12] {
    const FRAME_SIZE: usize = 4096;
    const HOP_SIZE: usize = 2048;
    const MAX_FRAMES: usize = 6000;

    // Graceful fallback for very short audio: no key information, no error.
    if audio.len() < FRAME_SIZE {
        return [0.0f64; 12];
    }

    let window = super::fft::hann_window(FRAME_SIZE);
    let freq_per_bin = sample_rate as f64 / FRAME_SIZE as f64;

    // Evenly sample the track (cap at MAX_FRAMES) instead of only the start,
    // so long tracks stay fast without losing the whole body of the song.
    // Only frame starts whose full FRAME_SIZE window fits in the buffer.
    let total_frames = (audio.len() - FRAME_SIZE) / HOP_SIZE + 1;
    let step = (total_frames / MAX_FRAMES).max(1);

    let mut sum = [0.0f64; 12];
    let mut count = 0usize;

    for frame_idx in (0..total_frames).step_by(step) {
        let start = frame_idx * HOP_SIZE;
        let frame = &audio[start..start + FRAME_SIZE];
        let windowed: Vec<f32> = frame
            .iter()
            .zip(&window)
            .map(|(sample, w)| sample * w)
            .collect();
        let spectrum = super::fft::fft_real(&windowed, FRAME_SIZE);

        for bin in 1..FRAME_SIZE / 2 {
            let freq = bin as f64 * freq_per_bin;
            if freq < 30.0 || freq > 5000.0 {
                continue; // Skip very low and high frequencies
            }

            // Map frequency to pitch class (12-tone equal temperament)
            let midi_note = 69.0 + 12.0 * (freq / 440.0).log2();
            let pitch_class = ((midi_note.round() as i32) % 12 + 12) % 12;

            let re = spectrum[bin * 2] as f64;
            let im = spectrum[bin * 2 + 1] as f64;
            sum[pitch_class as usize] += (re * re + im * im).sqrt();
        }
        count += 1;
    }

    if count == 0 {
        return [0.0f64; 12];
    }

    #[allow(clippy::needless_range_loop)]
    for i in 0..12 {
        sum[i] /= count as f64;
    }

    sum
}

/// Krumhansl-Schmuckler key finding algorithm
fn krumhansl_schmuckler(chroma: &[f64; 12]) -> KeyResult {
    // Normalize chroma
    let total: f64 = chroma.iter().sum();
    let mut normalized = [0.0f64; 12];
    if total > 0.0 {
        normalized.copy_from_slice(&chroma.iter().map(|&x| x / total).collect::<Vec<f64>>()[..12]);
    }

    // Test all 24 keys (12 major + 12 minor)
    let mut correlations = Vec::new();

    #[allow(clippy::needless_range_loop)]
    for tonic in 0..12 {
        // Major key
        let mut major_corr = 0.0;
        for i in 0..12 {
            let profile_idx = (i + 12 - tonic) % 12;
            major_corr += normalized[i] * MAJOR_PROFILE[profile_idx];
        }
        correlations.push((Key::from_index(tonic), false, major_corr));

        // Minor key
        let mut minor_corr = 0.0;
        for i in 0..12 {
            let profile_idx = (i + 12 - tonic) % 12;
            minor_corr += normalized[i] * MINOR_PROFILE[profile_idx];
        }
        correlations.push((Key::from_index(tonic), true, minor_corr));
    }

    // Sort by correlation
    correlations.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());

    let (best_key, best_is_minor, best_correlation) = correlations[0];

    // Confidence is the difference between top two normalized
    let second_best = correlations[1].2;
    let confidence = if best_correlation > 0.0 {
        ((best_correlation - second_best) / best_correlation).min(1.0) as f32
    } else {
        0.0
    };

    KeyResult {
        key: best_key,
        is_minor: best_is_minor,
        confidence,
        camelot: best_key.to_camelot(best_is_minor),
    }
}

use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::types::AnalysisHandle;

    fn sine(freq: f64, sample_rate: u32, duration_s: u32) -> Vec<f32> {
        let samples = sample_rate as f64 * duration_s as f64;
        (0..samples as usize)
            .map(|i| {
                (2.0 * std::f64::consts::PI * freq * i as f64 / sample_rate as f64).sin() as f32
                    * 0.5
            })
            .collect()
    }

    /// A pure 440 Hz sine must land on pitch class A (index 9), not fail.
    #[test]
    fn chroma_of_a4_sine_peaks_on_pitch_class_a() {
        let audio = sine(440.0, 48000, 5);
        let chroma = extract_chroma(&audio, 48000);
        let peak = (0..12)
            .max_by(|a, b| {
                chroma[*a]
                    .partial_cmp(&chroma[*b])
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap();
        assert_eq!(peak, 9, "chroma: {chroma:?}");
    }

    /// Regression: key detection on real-length audio must not fail anymore
    /// (the old implementation returned Err("No chroma frames") for every track).
    #[test]
    fn detect_key_from_audio_succeeds_on_long_tone() {
        let audio = sine(440.0, 48000, 20);
        let handle = AnalysisHandle::new(0);
        let result = detect_key_from_audio(&audio, 48000, &KeyConfig::default(), &handle).unwrap();
        assert!(
            (0.0..=1.0).contains(&result.confidence),
            "confidence {}",
            result.confidence
        );
    }

    /// Short audio (below one frame) must fall back gracefully, not error.
    #[test]
    fn detect_key_from_audio_short_audio_falls_back() {
        let short = vec![0.0f32; 1024]; // shorter than one 4096-sample frame
        let handle = AnalysisHandle::new(0);
        let result = detect_key_from_audio(&short, 48000, &KeyConfig::default(), &handle).unwrap();
        assert_eq!(result.confidence, 0.0, "no energy => zero confidence");
    }
}
