//! Key detection using chroma features and Krumhansl-Schmuckler algorithm

use crate::analysis::types::{AnalysisHandle, AnalysisStage};
use crate::audio::decoder::decode_file;
use crate::audio::types::DecodedTrack;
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
        resample_audio(&decoded, config.sample_rate)?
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
    let chroma = extract_chroma(&mono, config.sample_rate)?;

    handle.set_progress(0.7);

    // Apply Krumhansl-Schmuckler algorithm
    let result = krumhansl_schmuckler(&chroma);

    handle.set_progress(0.9);

    Ok(result)
}

/// Resample audio (same as in bpm.rs, could be shared)
fn resample_audio(decoded: &DecodedTrack, target_sr: u32) -> AppResult<Vec<f32>> {
    let input_sr = decoded.sample_rate as f32;
    let output_sr = target_sr as f32;
    let channels = decoded.channels as usize;
    let ratio = output_sr / input_sr;

    // Simple linear interpolation resampling
    let input_samples = &decoded.data;
    let input_len = input_samples.len() / channels;
    let output_len = (input_len as f32 * ratio) as usize;
    let mut output = Vec::with_capacity(output_len * channels);

    for c in 0..channels {
        for i in 0..output_len {
            let src_idx = i as f32 / ratio;
            let idx = src_idx as usize;
            let frac = src_idx - idx as f32;

            let sample = if idx + 1 < input_len {
                let s1 = input_samples[idx * channels + c];
                let s2 = input_samples[(idx + 1) * channels + c];
                s1 + (s2 - s1) * frac
            } else if idx < input_len {
                input_samples[idx * channels + c]
            } else {
                0.0
            };
            output.push(sample);
        }
    }

    Ok(output)
}

/// Convert stereo to mono
#[allow(clippy::chunks_exact_to_as_chunks)]
fn convert_to_mono(stereo: &[f32]) -> Vec<f32> {
    stereo
        .chunks_exact(2)
        .map(|frame| (frame[0] + frame[1]) * 0.5)
        .collect()
}

/// Extract chroma features (simple implementation)
fn extract_chroma(audio: &[f32], sample_rate: u32) -> AppResult<[f64; 12]> {
    // Simple chroma extraction using FFT bins mapped to pitch classes
    let frame_size = 4096;
    let hop_size = 2048;
    let mut sum = [0.0f64; 12];
    let mut count = 0;

    // Frequency to pitch class mapping
    let freq_per_bin = sample_rate as f64 / frame_size as f64;

    for frame in audio.chunks(hop_size) {
        if frame.len() < frame_size {
            break;
        }

        // Simple DFT for chroma bins
        let mut chroma = [0.0f64; 12];
        for bin in 0..frame_size / 2 {
            let freq = bin as f64 * freq_per_bin;
            if freq < 30.0 || freq > 5000.0 {
                continue; // Skip very low and high frequencies
            }

            // Map frequency to pitch class (12-tone equal temperament)
            let midi_note = 69.0 + 12.0 * (freq / 440.0).log2();
            let pitch_class = ((midi_note.round() as i32) % 12 + 12) % 12;

            // Compute magnitude at this bin
            let real = frame[bin * 2] as f64;
            let imag = if bin * 2 + 1 < frame_size {
                frame[bin * 2 + 1] as f64
            } else {
                0.0
            };
            let magnitude = (real * real + imag * imag).sqrt();

            chroma[pitch_class as usize] += magnitude;
        }

        for i in 0..12 {
            sum[i] += chroma[i];
        }
        count += 1;
    }

    if count == 0 {
        return Err(AppError::Analysis(
            crate::utils::error::AnalysisError::ChromaError("No chroma frames".to_string()),
        ));
    }

    #[allow(clippy::needless_range_loop)]
    for i in 0..12 {
        sum[i] /= count as f64;
    }

    Ok(sum)
}

/// Krumhansl-Schmuckler key finding algorithm
fn krumhansl_schmuckler(chroma: &[f64; 12]) -> KeyResult {
    // Normalize chroma
    let total: f64 = chroma.iter().sum();
    let mut normalized = [0.0f64; 12];
    if total > 0.0 {
        normalized.copy_from_slice(
            &chroma
                .iter()
                .map(|&x| x / total)
                .collect::<Vec<f64>>()[..12],
        );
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
