//! BPM detection using onset detection + autocorrelation (Rekordbox-compatible)

use crate::analysis::types::{AnalysisHandle, AnalysisStage};
use crate::audio::decoder::decode_file;
use crate::audio::types::DecodedTrack;
use crate::utils::error::{AppError, AppResult};

/// BPM detection configuration
#[derive(Debug, Clone)]
pub struct BpmConfig {
    pub min_bpm: f32,
    pub max_bpm: f32,
    pub default_bpm: f32,
    pub onset_threshold: f32,
    pub sample_rate: u32,
    /// Enable variable tempo analysis (Rekordbox Dynamic mode)
    pub variable_tempo: bool,
}

impl Default for BpmConfig {
    fn default() -> Self {
        Self {
            min_bpm: 60.0,
            max_bpm: 200.0,
            default_bpm: 120.0,
            onset_threshold: 0.3,
            sample_rate: 48000,
            variable_tempo: false,
        }
    }
}

/// BPM detection result with onsets for beatgrid generation
#[derive(Debug, Clone)]
pub struct BpmResult {
    pub bpm: f32,
    pub confidence: f32,
    pub onsets: Vec<f64>,
    /// Per-beat tempo estimates for variable tempo tracks (Rekordbox Dynamic mode)
    pub beat_tempos: Option<Vec<f32>>,
}

/// Detect BPM from audio file
pub fn detect_bpm(
    path: &std::path::Path,
    config: &BpmConfig,
    handle: &AnalysisHandle,
) -> AppResult<(f32, f32)> {
    let result = detect_bpm_detailed(path, config, handle)?;
    Ok((result.bpm, result.confidence))
}

/// Detect BPM with detailed onset information for beatgrid generation
pub fn detect_bpm_detailed(
    path: &std::path::Path,
    config: &BpmConfig,
    handle: &AnalysisHandle,
) -> AppResult<BpmResult> {
    // Update progress
    handle.set_progress(0.1);
    handle.set_stage(AnalysisStage::Decoding);

    // Decode audio
    let decoded = decode_file(path, config.sample_rate)?;

    // Check cancellation
    if handle.is_cancelled() {
        return Err(AppError::Analysis(
            crate::utils::error::AnalysisError::Cancelled,
        ));
    }

    // Resample to analysis sample rate if needed
    let audio = if decoded.sample_rate != config.sample_rate {
        handle.set_progress(0.3);
        resample_audio(&decoded, config.sample_rate)?
    } else {
        decoded.data
    };

    if handle.is_cancelled() {
        return Err(AppError::Analysis(
            crate::utils::error::AnalysisError::Cancelled,
        ));
    }

    // Convert to mono if stereo
    let mono = if decoded.channels == 2 {
        convert_to_mono(&audio)
    } else {
        audio
    };

    handle.set_progress(0.3);
    handle.set_stage(AnalysisStage::ComputingOnsets);

    // Detect onsets
    let onsets = detect_onsets(&mono, config.sample_rate, config.onset_threshold, handle)?;

    if handle.is_cancelled() {
        return Err(AppError::Analysis(
            crate::utils::error::AnalysisError::Cancelled,
        ));
    }

    handle.set_progress(0.5);
    handle.set_stage(AnalysisStage::EstimatingTempo);

    // Estimate tempo from onsets
    let (bpm, confidence, beat_tempos) = estimate_tempo(
        &onsets,
        config.sample_rate,
        config.min_bpm,
        config.max_bpm,
        config.variable_tempo,
    )?;

    handle.set_progress(0.7);

    Ok(BpmResult {
        bpm,
        confidence,
        onsets,
        beat_tempos,
    })
}

/// Resample audio to target sample rate (simple linear interpolation)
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

/// Detect onsets using spectral flux (simple implementation)
fn detect_onsets(
    audio: &[f32],
    sample_rate: u32,
    threshold: f32,
    handle: &AnalysisHandle,
) -> AppResult<Vec<f64>> {
    // onset times in seconds
    if handle.is_cancelled() {
        return Err(AppError::Analysis(
            crate::utils::error::AnalysisError::Cancelled,
        ));
    }

    // Simple spectral flux onset detection
    let frame_size = 2048;
    let hop_size = 512;
    let mut prev_magnitude = vec![0.0f32; frame_size / 2];
    let mut onsets = Vec::new();

    for (frame_idx, frame) in audio.chunks(hop_size).enumerate() {
        if frame.len() < frame_size {
            break;
        }

        // Compute magnitude spectrum (simplified - using first frame_size samples)
        let mut magnitude = vec![0.0f32; frame_size / 2];
        for i in 0..frame_size / 2 {
            let real = frame[i * 2];
            let imag = if i * 2 + 1 < frame_size {
                frame[i * 2 + 1]
            } else {
                0.0
            };
            magnitude[i] = (real * real + imag * imag).sqrt();
        }

        // Compute spectral flux
        let mut flux = 0.0f32;
        for i in 0..frame_size / 2 {
            let diff = magnitude[i] - prev_magnitude[i];
            if diff > 0.0 {
                flux += diff;
            }
        }

        prev_magnitude = magnitude;

        // Detect onset
        if flux > threshold * 100.0 {
            let time = frame_idx as f64 * hop_size as f64 / sample_rate as f64;
            onsets.push(time);
        }

        if handle.is_cancelled() {
            return Err(AppError::Analysis(
                crate::utils::error::AnalysisError::Cancelled,
            ));
        }
    }

    Ok(onsets)
}

/// Estimate tempo from onset intervals using autocorrelation
fn estimate_tempo(
    onsets: &[f64],
    _sample_rate: u32,
    min_bpm: f32,
    max_bpm: f32,
    variable_tempo: bool,
) -> AppResult<(f32, f32, Option<Vec<f32>>)> {
    if onsets.len() < 4 {
        return Ok((120.0, 0.1, None)); // Default with low confidence
    }

    // Compute inter-onset intervals (IOIs)
    let mut iois = Vec::new();
    for i in 1..onsets.len() {
        let interval = onsets[i] - onsets[i - 1];
        if interval > 0.1 && interval < 2.0 {
            // Reasonable beat intervals (30-600 BPM)
            iois.push(interval);
        }
    }

    if iois.is_empty() {
        return Ok((120.0, 0.1, None));
    }

    // Build histogram of IOIs
    let bin_count = 200;
    let min_ioi = 60.0 / max_bpm as f64;
    let max_ioi = 60.0 / min_bpm as f64;
    let bin_width = (max_ioi - min_ioi) / bin_count as f64;

    let mut histogram = vec![0u32; bin_count];
    for &ioi in &iois {
        let bin = ((ioi - min_ioi) / bin_width).floor() as usize;
        if bin < bin_count {
            histogram[bin] += 1;
        }
    }

    // Find peaks in histogram
    let mut peaks = Vec::new();
    for i in 1..bin_count - 1 {
        if histogram[i] > histogram[i - 1] && histogram[i] > histogram[i + 1] && histogram[i] > 2 {
            let ioi = min_ioi + (i as f64 + 0.5) * bin_width;
            let bpm = 60.0 / ioi;
            peaks.push((bpm as f32, histogram[i]));
        }
    }

    // Sort by count
    peaks.sort_by_key(|a| std::cmp::Reverse(a.1));

    // Also check for harmonics (half/double tempo)
    let mut candidates = Vec::new();
    for (bpm, count) in peaks.iter().take(5) {
        candidates.push((*bpm, *count as f32));
        // Check half tempo
        if *bpm / 2.0 >= min_bpm {
            candidates.push((*bpm / 2.0, *count as f32 * 0.8));
        }
        // Check double tempo
        if *bpm * 2.0 <= max_bpm {
            candidates.push((*bpm * 2.0, *count as f32 * 0.8));
        }
    }

    // Group similar tempos
    candidates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    let mut grouped: Vec<(f32, f32)> = Vec::new();
    for (bpm, weight) in candidates {
        let mut found = false;
        for (g_bpm, g_weight) in &mut grouped {
            if (bpm - *g_bpm).abs() < 2.0_f32 {
                *g_weight += weight;
                found = true;
                break;
            }
        }
        if !found {
            grouped.push((bpm, weight));
        }
    }

    grouped.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());

    let (best_bpm, confidence) = if let Some((best_bpm, best_weight)) = grouped.first() {
        let total_weight: f32 = grouped.iter().map(|(_, w)| *w).sum();
        let confidence = best_weight / total_weight;
        (*best_bpm, confidence.min(1.0))
    } else {
        (120.0, 0.1)
    };

    // If variable tempo mode, compute per-beat tempo estimates
    let beat_tempos = if variable_tempo {
        Some(compute_beat_tempos(onsets, best_bpm, min_bpm, max_bpm))
    } else {
        None
    };

    Ok((best_bpm, confidence, beat_tempos))
}

/// Compute per-beat tempo estimates for variable tempo tracks (Rekordbox Dynamic mode)
fn compute_beat_tempos(onsets: &[f64], global_bpm: f32, min_bpm: f32, max_bpm: f32) -> Vec<f32> {
    let mut beat_tempos = Vec::new();
    let beat_interval = 60.0 / global_bpm as f64;

    // Estimate first beat
    let first_beat = estimate_first_beat(onsets, beat_interval);

    // For each expected beat position, find local tempo
    let mut current_time = first_beat;
    let max_time = onsets.last().copied().unwrap_or(first_beat + 300.0);

    while current_time < max_time {
        // Find onsets near this beat position
        let window = beat_interval * 2.0; // 2 beats window
        let nearby: Vec<f64> = onsets
            .iter()
            .filter(|&&o| (o - current_time).abs() < window)
            .copied()
            .collect();

        let local_bpm = if nearby.len() >= 2 {
            // Compute local intervals
            let mut intervals = Vec::new();
            for i in 1..nearby.len() {
                let interval = nearby[i] - nearby[i - 1];
                if interval > 0.2 && interval < 2.0 {
                    intervals.push(interval);
                }
            }

            if !intervals.is_empty() {
                intervals.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let median_interval = intervals[intervals.len() / 2];
                let bpm = 60.0 / median_interval as f32;
                bpm.clamp(min_bpm, max_bpm)
            } else {
                global_bpm
            }
        } else {
            global_bpm
        };

        beat_tempos.push(local_bpm);
        current_time += beat_interval;
    }

    beat_tempos
}

/// Estimate first beat position from onsets
fn estimate_first_beat(onsets: &[f64], beat_interval: f64) -> f64 {
    // Find the onset that best aligns with a regular grid
    // Try each early onset as potential first beat
    let mut best_onset = onsets[0];
    let mut best_score = 0.0;

    // Check first few onsets
    for &onset in onsets.iter().take(10.min(onsets.len())) {
        let mut score = 0.0;
        for &o in onsets {
            // How well does this onset align with the grid starting at 'onset'?
            let beats_from_start = (o - onset) / beat_interval;
            let nearest_beat = beats_from_start.round();
            let deviation = (beats_from_start - nearest_beat).abs();
            if deviation < 0.15 {
                // Within 15% of beat interval
                score += 1.0 - deviation / 0.15;
            }
        }
        if score > best_score {
            best_score = score;
            best_onset = onset;
        }
    }

    best_onset
}
