//! Loudness measurement (EBU R128 / ITU-R BS.1770)

use crate::analysis::types::{AnalysisHandle, AnalysisStage};
use crate::audio::decoder::decode_file;
use crate::audio::utils::resample_audio;
use crate::utils::error::{AppError, AppResult};

/// Loudness measurement result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoudnessResult {
    pub integrated_lufs: f32,
    pub true_peak_db: f32,
    pub momentary_max_lufs: f32,
    pub short_term_max_lufs: f32,
}

/// Loudness measurement configuration
#[derive(Debug, Clone)]
pub struct LoudnessConfig {
    pub sample_rate: u32,
    pub target_lufs: f32,
    pub channel_config: ChannelConfig,
}

impl Default for LoudnessConfig {
    fn default() -> Self {
        Self {
            sample_rate: 48000,
            target_lufs: -14.0, // Streaming standard
            channel_config: ChannelConfig::Stereo,
        }
    }
}

/// Channel configuration for loudness measurement
#[derive(Debug, Clone, Copy)]
pub enum ChannelConfig {
    Mono,
    Stereo,
    FiveDotOne,
}

impl ChannelConfig {
    /// Get EBU R128 channel weights
    fn weights(&self) -> Vec<f32> {
        match self {
            ChannelConfig::Mono => vec![1.0],
            ChannelConfig::Stereo => vec![1.0, 1.0], // Left, Right
            ChannelConfig::FiveDotOne => vec![1.0, 1.0, 1.0, 1.41, 1.41, 1.0], // L, R, C, LFE, Ls, Rs
        }
    }
}

/// Measure loudness from audio file (EBU R128)
pub fn measure_loudness(
    path: &std::path::Path,
    config: &LoudnessConfig,
    handle: &AnalysisHandle,
) -> AppResult<LoudnessResult> {
    handle.set_progress(0.1);
    handle.set_stage(AnalysisStage::MeasuringLoudness);

    // Decode audio at the target sample rate
    let decoded = decode_file(path, config.sample_rate)?;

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

    if handle.is_cancelled() {
        return Err(AppError::Analysis(
            crate::utils::error::AnalysisError::Cancelled,
        ));
    }

    // Convert to channel layout
    let channels = prepare_channels(&audio, decoded.channels, config.channel_config);
    // Clone for true peak calculation later
    let channels_for_true_peak = channels.clone();

    handle.set_progress(0.4);

    // Apply K-weighting filter (pre-filter + RLB filter)
    let mut k_weighted = Vec::new();
    for channel in channels {
        k_weighted.push(apply_k_weighting(&channel, config.sample_rate));
    }

    if handle.is_cancelled() {
        return Err(AppError::Analysis(
            crate::utils::error::AnalysisError::Cancelled,
        ));
    }

    handle.set_progress(0.6);

    // Calculate momentary loudness (400ms window)
    let momentary =
        compute_momentary_loudness(&k_weighted, config.sample_rate, config.channel_config);

    if handle.is_cancelled() {
        return Err(AppError::Analysis(
            crate::utils::error::AnalysisError::Cancelled,
        ));
    }

    handle.set_progress(0.7);

    // Calculate short-term loudness (3s window)
    let short_term =
        compute_short_term_loudness(&k_weighted, config.sample_rate, config.channel_config);

    handle.set_progress(0.8);

    // Calculate integrated loudness (gated)
    let integrated =
        compute_integrated_loudness(&k_weighted, config.sample_rate, config.channel_config);

    handle.set_progress(0.9);

    // Calculate true peak
    let true_peak = compute_true_peak(&channels_for_true_peak, config.sample_rate);

    handle.set_progress(1.0);

    Ok(LoudnessResult {
        integrated_lufs: integrated,
        true_peak_db: true_peak,
        momentary_max_lufs: momentary,
        short_term_max_lufs: short_term,
    })
}

/// Measure loudness from pre-decoded audio buffer (for unified analysis pipeline)
pub fn measure_loudness_from_audio(
    audio: &[f32],
    sample_rate: u32,
    channels: u16,
    config: &LoudnessConfig,
    handle: &AnalysisHandle,
) -> AppResult<LoudnessResult> {
    handle.set_progress(0.4);

    // Convert to channel layout
    let prepared_channels = prepare_channels(audio, channels, config.channel_config);
    // Clone for true peak calculation later
    let channels_for_true_peak = prepared_channels.clone();

    // Apply K-weighting filter (pre-filter + RLB filter)
    let mut k_weighted = Vec::new();
    for channel in prepared_channels {
        k_weighted.push(apply_k_weighting(&channel, sample_rate));
    }

    if handle.is_cancelled() {
        return Err(AppError::Analysis(
            crate::utils::error::AnalysisError::Cancelled,
        ));
    }

    // Calculate momentary loudness (400ms window)
    let momentary = compute_momentary_loudness(&k_weighted, sample_rate, config.channel_config);

    if handle.is_cancelled() {
        return Err(AppError::Analysis(
            crate::utils::error::AnalysisError::Cancelled,
        ));
    }

    // Calculate short-term loudness (3s window)
    let short_term = compute_short_term_loudness(&k_weighted, sample_rate, config.channel_config);

    // Calculate integrated loudness (gated)
    let integrated = compute_integrated_loudness(&k_weighted, sample_rate, config.channel_config);

    // Calculate true peak
    let true_peak = compute_true_peak(&channels_for_true_peak, sample_rate);

    Ok(LoudnessResult {
        integrated_lufs: integrated,
        true_peak_db: true_peak,
        momentary_max_lufs: momentary,
        short_term_max_lufs: short_term,
    })
}

/// Prepare channel data based on configuration
#[allow(clippy::chunks_exact_to_as_chunks)]
fn prepare_channels(audio: &[f32], source_channels: u16, config: ChannelConfig) -> Vec<Vec<f32>> {
    match (source_channels, config) {
        (1, ChannelConfig::Mono) => vec![audio.to_vec()],
        (2, ChannelConfig::Mono) => {
            vec![audio.chunks_exact(2).map(|f| (f[0] + f[1]) * 0.5).collect()]
        }
        (2, ChannelConfig::Stereo) => {
            let left: Vec<f32> = audio.chunks_exact(2).map(|f| f[0]).collect();
            let right: Vec<f32> = audio.chunks_exact(2).map(|f| f[1]).collect();
            vec![left, right]
        }
        (1, ChannelConfig::Stereo) => {
            vec![audio.to_vec(), audio.to_vec()]
        }
        _ => {
            // Fallback: mono mixdown
            let mono: Vec<f32> = audio
                .chunks_exact(source_channels as usize)
                .map(|f| f.iter().sum::<f32>() / f.len() as f32)
                .collect();
            vec![mono]
        }
    }
}

/// Apply K-weighting filter (EBU R128)
/// Consists of a pre-filter (high-pass) and RLB filter (high-shelf)
fn apply_k_weighting(audio: &[f32], sample_rate: u32) -> Vec<f32> {
    // Pre-filter: 2nd order high-pass at ~1.5 Hz
    // RLB filter: 2nd order high-shelf at ~1.5 kHz with +4 dB gain

    // Simplified implementation using biquad filters
    let pre_filter = BiquadFilter::high_pass(1.5, sample_rate as f32, 0.707);
    let rlb_filter = BiquadFilter::high_shelf(1500.0, sample_rate as f32, 4.0, 0.707);

    let mut output = Vec::with_capacity(audio.len());
    let mut pre_state = BiquadState::default();
    let mut rlb_state = BiquadState::default();

    for &sample in audio {
        let pre_out = pre_filter.process(sample, &mut pre_state);
        let rlb_out = rlb_filter.process(pre_out, &mut rlb_state);
        output.push(rlb_out);
    }

    output
}

/// Biquad filter coefficients
struct BiquadCoeffs {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl BiquadCoeffs {
    fn high_pass(freq: f32, sr: f32, q: f32) -> Self {
        let w0 = 2.0 * std::f32::consts::PI * freq / sr;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);

        let b0 = (1.0 + cos_w0) / 2.0;
        let b1 = -(1.0 + cos_w0);
        let b2 = (1.0 + cos_w0) / 2.0;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }

    fn high_shelf(freq: f32, sr: f32, gain_db: f32, q: f32) -> Self {
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * freq / sr;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);

        let sqrt_a = a.sqrt();
        let two_sqrt_a_alpha = 2.0 * sqrt_a * alpha;

        let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
        }
    }
}

/// Biquad filter state
#[derive(Default)]
struct BiquadState {
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

struct BiquadFilter {
    coeffs: BiquadCoeffs,
}

impl BiquadFilter {
    fn high_pass(freq: f32, sr: f32, q: f32) -> Self {
        Self {
            coeffs: BiquadCoeffs::high_pass(freq, sr, q),
        }
    }

    fn high_shelf(freq: f32, sr: f32, gain_db: f32, q: f32) -> Self {
        Self {
            coeffs: BiquadCoeffs::high_shelf(freq, sr, gain_db, q),
        }
    }

    fn process(&self, input: f32, state: &mut BiquadState) -> f32 {
        let c = &self.coeffs;
        let out =
            c.b0 * input + c.b1 * state.x1 + c.b2 * state.x2 - c.a1 * state.y1 - c.a2 * state.y2;

        state.x2 = state.x1;
        state.x1 = input;
        state.y2 = state.y1;
        state.y1 = out;

        out
    }
}

/// Compute momentary loudness (400ms sliding window)
fn compute_momentary_loudness(
    channels: &[Vec<f32>],
    sample_rate: u32,
    config: ChannelConfig,
) -> f32 {
    let window_size = (0.4 * sample_rate as f32) as usize; // 400ms
    let hop_size = window_size / 4; // 75% overlap

    let weights = config.weights();
    let mut max_loudness: f32 = -100.0;

    for ch_idx in 0..channels.len().min(weights.len()) {
        let channel = &channels[ch_idx];
        let weight = weights[ch_idx];

        for i in (0..channel.len().saturating_sub(window_size)).step_by(hop_size) {
            let window = &channel[i..i + window_size];
            let mean_square: f32 = window.iter().map(|&x| x * x).sum::<f32>() / window.len() as f32;

            if mean_square > 0.0 {
                let loudness = -0.691 + 10.0 * mean_square.log10() + 10.0 * weight.log10();
                max_loudness = max_loudness.max(loudness);
            }
        }
    }

    max_loudness
}

/// Compute short-term loudness (3s sliding window)
fn compute_short_term_loudness(
    channels: &[Vec<f32>],
    sample_rate: u32,
    config: ChannelConfig,
) -> f32 {
    let window_size = (3.0 * sample_rate as f32) as usize; // 3s
    let hop_size = window_size / 10; // 90% overlap

    let weights = config.weights();
    let mut max_loudness: f32 = -100.0;

    for ch_idx in 0..channels.len().min(weights.len()) {
        let channel = &channels[ch_idx];
        let weight = weights[ch_idx];

        for i in (0..channel.len().saturating_sub(window_size)).step_by(hop_size) {
            let window = &channel[i..i + window_size];
            let mean_square: f32 = window.iter().map(|&x| x * x).sum::<f32>() / window.len() as f32;

            if mean_square > 0.0 {
                let loudness = -0.691 + 10.0 * mean_square.log10() + 10.0 * weight.log10();
                max_loudness = max_loudness.max(loudness);
            }
        }
    }

    max_loudness
}

/// Compute integrated loudness (gated, EBU R128)
fn compute_integrated_loudness(
    channels: &[Vec<f32>],
    sample_rate: u32,
    config: ChannelConfig,
) -> f32 {
    let window_size = (0.4 * sample_rate as f32) as usize; // 400ms blocks
    let hop_size = window_size / 4; // 75% overlap

    let weights = config.weights();
    let mut block_loudnesses = Vec::new();

    // Compute block loudnesses
    for ch_idx in 0..channels.len().min(weights.len()) {
        let channel = &channels[ch_idx];
        let weight = weights[ch_idx];

        for i in (0..channel.len().saturating_sub(window_size)).step_by(hop_size) {
            let window = &channel[i..i + window_size];
            let mean_square: f32 = window.iter().map(|&x| x * x).sum::<f32>() / window.len() as f32;

            if mean_square > 0.0 {
                let loudness = -0.691 + 10.0 * mean_square.log10() + 10.0 * weight.log10();
                block_loudnesses.push(loudness);
            }
        }
    }

    if block_loudnesses.is_empty() {
        return -100.0;
    }

    // First gate: -70 LUFS
    let mut gated: Vec<f32> = block_loudnesses
        .into_iter()
        .filter(|&l| l >= -70.0)
        .collect();

    if gated.is_empty() {
        return -70.0;
    }

    // Compute mean of gated blocks
    let mean_gated: f32 = gated.iter().sum::<f32>() / gated.len() as f32;

    // Second gate: -10 LU below mean
    let second_gate = mean_gated - 10.0;
    gated.retain(|&l| l >= second_gate);

    if gated.is_empty() {
        return -70.0;
    }

    // Final integrated loudness
    let integrated: f32 = gated.iter().sum::<f32>() / gated.len() as f32;
    integrated
}

/// Compute true peak (4x oversampled peak)
fn compute_true_peak(channels: &[Vec<f32>], _sample_rate: u32) -> f32 {
    let mut max_peak = 0.0f32;

    for channel in channels {
        // Simple peak for now - true peak would need 4x oversampling
        for &sample in channel {
            max_peak = max_peak.max(sample.abs());
        }
    }

    20.0 * max_peak.log10()
}

use serde::{Deserialize, Serialize};
