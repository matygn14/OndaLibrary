//! BPM detection using onset detection + autocorrelation (Rekordbox-compatible)

use crate::analysis::types::{AnalysisHandle, AnalysisStage};
use crate::audio::decoder::decode_file;
use crate::audio::utils::{convert_to_mono, resample_audio};
use crate::utils::error::{AppError, AppResult};
use std::collections::VecDeque;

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
    pub beat_tempos: Option<Vec<u16>>,
}

/// Helper to convert f32 BPM to centi-BPM (Rekordbox format: BPM * 100)
fn to_centi_bpm(bpm: f32) -> u16 {
    (bpm * 100.0).round() as u16
}

/// Legacy BPM reconciliation (Rekordbox Normal mode octave rules):
/// - If BPM * 2 ≈ detected and detected ≤ 90 → double (half-tempo fix)
/// - If BPM / 2 ≈ detected and detected ≥ 140 → halve (double-tempo fix)
/// - Else snap to 70–180 range
///
/// This fixes the classic 68.45 vs 138 half-tempo ambiguity.
fn reconcile_legacy_bpm(bpm: f32) -> f32 {
    // If detected BPM is in the low range (≤90), check if doubling gives a more standard tempo
    if bpm <= 90.0 {
        let doubled = bpm * 2.0;
        // Check if doubled is in the common DJ range (120-180)
        if (110.0..=190.0).contains(&doubled) {
            return doubled;
        }
    }

    // If detected BPM is in the high range (≥140), check if halving gives a more standard tempo
    if bpm >= 140.0 {
        let halved = bpm / 2.0;
        // Check if halved is in the common DJ range (70-100)
        if (65.0..=100.0).contains(&halved) {
            return halved;
        }
    }

    // Snap to reasonable DJ range
    bpm.clamp(60.0, 200.0)
}

/// Detect BPM from audio file
pub fn detect_bpm(
    path: &std::path::Path,
    config: &BpmConfig,
    handle: &AnalysisHandle,
) -> AppResult<(f32, f32)> {
    let result = detect_bpm_detailed(path, config, handle)?;
    // Apply legacy BPM reconciliation (Rekordbox Normal mode octave rules)
    let reconciled_bpm = reconcile_legacy_bpm(result.bpm);
    Ok((reconciled_bpm, result.confidence))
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

/// Detect BPM from pre-decoded mono audio buffer (for unified analysis pipeline)
pub fn detect_bpm_detailed_from_audio(
    mono_audio: &[f32],
    sample_rate: u32,
    config: &BpmConfig,
    handle: &AnalysisHandle,
) -> AppResult<BpmResult> {
    handle.set_progress(0.3);
    handle.set_stage(AnalysisStage::ComputingOnsets);

    // Detect onsets
    let onsets = detect_onsets(mono_audio, sample_rate, config.onset_threshold, handle)?;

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
        sample_rate,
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

/// Detect onsets using a real FFT + half-wave-rectified spectral flux with
/// an adaptive local threshold (mean + k·std of recent flux history), like
/// Rekordbox-style onset detection.
fn detect_onsets(
    audio: &[f32],
    sample_rate: u32,
    threshold: f32,
    handle: &AnalysisHandle,
) -> AppResult<Vec<f64>> {
    if audio.len() < 4096 {
        return Ok(Vec::new());
    }

    let frame_size = 2048;
    let hop_size = 512;
    let num_frames = 1 + (audio.len() - frame_size) / hop_size;
    if num_frames < 8 {
        return Ok(Vec::new());
    }

    let window = super::fft::hann_window(frame_size);

    // --- Pass 1: per-frame half-wave-rectified spectral flux ---
    let mut prev_mag = vec![0.0f32; frame_size / 2];
    let mut flux = vec![0.0f32; num_frames];

    for (f, flux_f) in flux.iter_mut().enumerate() {
        let start = f * hop_size;
        let mut windowed = vec![0.0f32; frame_size];
        for i in 0..frame_size {
            windowed[i] = audio[start + i] * window[i];
        }
        let out = super::fft::fft_real(&windowed, frame_size);
        let mag: Vec<f32> = (0..frame_size / 2)
            .map(|k| (out[2 * k] * out[2 * k] + out[2 * k + 1] * out[2 * k + 1]).sqrt())
            .collect();

        let mut frame_flux = 0.0f32;
        for (i, &prev) in mag.iter().zip(prev_mag.iter()) {
            let diff = *i - prev;
            if diff > 0.0 {
                frame_flux += diff;
            }
        }
        *flux_f = frame_flux;
        prev_mag = mag;

        if handle.is_cancelled() {
            return Err(AppError::Analysis(
                crate::utils::error::AnalysisError::Cancelled,
            ));
        }
    }

    // Normalize flux to [0,1] so the threshold config is meaningful
    let peak = flux.iter().fold(0.0f32, |m, &v| v.max(m));
    if peak <= 0.0 {
        return Ok(Vec::new());
    }
    let inv_peak = 1.0 / peak;
    for v in flux.iter_mut() {
        *v *= inv_peak;
    }

    // --- Pass 2: adaptive threshold + refractory de-duplication ---
    let mut onsets: Vec<f64> = Vec::new();
    let history_len = 43; // ~0.42s at 102.4 Hz frame rate
    let mut history: VecDeque<f32> = VecDeque::with_capacity(history_len);
    let mut last_onset_frame: Option<i64> = None;

    for (f, &v) in flux.iter().enumerate() {
        if history.len() >= 43 {
            let mean = history.iter().sum::<f32>() / history.len() as f32;
            let var =
                history.iter().map(|x| (x - mean) * (x - mean)).sum::<f32>() / history.len() as f32;
            let std = var.sqrt();
            let thr = mean + 1.5 * std;
            if v > thr && v > threshold * 0.1 {
                // Refractory: min interval of 60 / max_bpm ≈ 0.3s → ~31 frames.
                // `last_onset_frame` is an `Option` (not an `i64::MIN` sentinel)
                // so the distance check can never overflow on the first onset.
                const REFRACTORY: i64 = 31;
                let f_i = f as i64;
                let passes = match last_onset_frame {
                    None => true,
                    Some(last) => f_i - last >= REFRACTORY,
                };
                if passes {
                    let time = f_i as f64 * hop_size as f64 / sample_rate as f64;
                    onsets.push(time);
                    last_onset_frame = Some(f_i);
                }
            }
        }
        history.push_back(v);
        if history.len() > history_len {
            history.pop_front();
        }
    }

    Ok(onsets)
}

/// Estimate tempo from onset intervals using autocorrelation with
/// Rekordbox-style half/double tempo resolution:
/// 1. Histogram of IOIs → peak candidates
/// 2. Harmonic candidates (half/double)
/// 3. Focus-stage cross-check: validate grid alignment at candidate tempos
/// 4. Legacy reconciliation (octave rules)
fn estimate_tempo(
    onsets: &[f64],
    _sample_rate: u32,
    min_bpm: f32,
    max_bpm: f32,
    variable_tempo: bool,
) -> AppResult<(f32, f32, Option<Vec<u16>>)> {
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

    // Build candidate tempos with harmonics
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

    // FOCUS-STAGE CROSS-CHECK (Rekordbox rb_hp_focus2.rs approach):
    // Validate each candidate by how well onsets align to the grid at that tempo.
    // This resolves half/double tempo ambiguity by preferring the tempo
    // that gives the best grid alignment.
    let mut scored_candidates = Vec::new();
    for (bpm, hist_weight) in grouped.iter().take(5) {
        let focus_score = focus_cross_check(onsets, *bpm);
        // Combine histogram weight with focus alignment score
        let combined = hist_weight * 0.5 + focus_score * 0.5;
        scored_candidates.push((*bpm, combined));
    }

    scored_candidates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());

    let (best_bpm, confidence) = if let Some((best_bpm, best_weight)) = scored_candidates.first() {
        let total_weight: f32 = scored_candidates.iter().map(|(_, w)| *w).sum();
        let confidence = best_weight / total_weight;
        (*best_bpm, confidence.min(1.0))
    } else {
        (120.0, 0.1)
    };

    // Apply legacy BPM reconciliation (octave rules)
    let reconciled_bpm = reconcile_legacy_bpm(best_bpm);

    // If variable tempo mode, compute per-beat tempo estimates
    let beat_tempos = if variable_tempo {
        Some(compute_beat_tempos(
            onsets,
            reconciled_bpm,
            min_bpm,
            max_bpm,
        ))
    } else {
        None
    };

    Ok((reconciled_bpm, confidence, beat_tempos))
}

/// Focus-stage cross-check (inspired by Rekordbox rb_hp_focus2.rs):
/// Score how well onsets align to a regular grid at the given BPM.
/// Returns a score 0.0-1.0 where 1.0 = perfect alignment.
fn focus_cross_check(onsets: &[f64], bpm: f32) -> f32 {
    if onsets.is_empty() {
        return 0.0;
    }

    let beat_interval = 60.0 / bpm as f64;

    // Try multiple potential first beat positions (first 5 onsets)
    let mut best_score = 0.0;
    for &first_beat in onsets.iter().take(5.min(onsets.len())) {
        let mut aligned_count = 0;
        let mut total_deviation = 0.0;

        for &onset in onsets {
            let beats_from_start = (onset - first_beat) / beat_interval;
            if beats_from_start < 0.0 {
                continue;
            }
            let nearest_beat = beats_from_start.round();
            let deviation = (beats_from_start - nearest_beat).abs();
            total_deviation += deviation;
            if deviation < 0.15 {
                // Within 15% of beat interval = aligned
                aligned_count += 1;
            }
        }

        if aligned_count > 0 {
            let alignment_ratio = aligned_count as f32 / onsets.len() as f32;
            let avg_deviation = total_deviation / onsets.len() as f64;
            // Score: alignment ratio weighted by inverse deviation
            let score = alignment_ratio * (1.0 - (avg_deviation as f32).min(1.0));
            if score > best_score {
                best_score = score;
            }
        }
    }

    best_score
}

/// Compute per-beat tempo estimates for variable tempo tracks (Rekordbox Dynamic mode)
fn compute_beat_tempos(onsets: &[f64], global_bpm: f32, min_bpm: f32, max_bpm: f32) -> Vec<u16> {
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

        beat_tempos.push(to_centi_bpm(local_bpm));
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

#[cfg(test)]
mod tests {
    use super::*;

    /// 8 s de transientes percusivos (0.5 s de intervalo) que generan onsets
    /// reales: el *primer* onset ejercita el camino del sentinel
    /// `last_onset_frame` (antes `i64::MIN`, que desbordaba la resta en
    /// `f as i64 - last_onset_frame`).
    fn transient_audio() -> Vec<f32> {
        let sr = 48000.0_f64;
        let seconds = 8.0;
        let len = (sr * seconds) as usize;
        let mut audio = vec![0.0f32; len];
        let gap = 0.5;
        let burst_dur = 0.05;
        let (mut t, mut i_burst) = (0.25, 0);
        while t < seconds {
            let start = (t * sr) as usize;
            let end = std::cmp::min(start + (burst_dur * sr) as usize, len);
            let freq = 60.0 + 40.0 * i_burst as f64;
            for (k, s) in audio[start..end].iter_mut().enumerate() {
                let tt = k as f64 / sr;
                // Envelope: ataque rápido + decaimiento exponencial → onset fuerte
                let env = (-40.0 * tt).exp();
                let sample = (40.0 * std::f64::consts::PI * freq * tt).sin() * env * 0.5;
                *s = sample as f32;
            }
            i_burst += 1;
            t += gap;
        }
        audio
    }

    #[test]
    fn detect_onsets_no_panic_on_first_onset() {
        let audio = transient_audio();
        let handle = AnalysisHandle::new(1);
        let onsets = detect_onsets(&audio, 48000, 0.3, &handle).unwrap();

        // Hay transientes suficientes como para detectar varios onsets
        assert!(
            onsets.len() >= 8,
            "se esperaban al menos 8 onsets, se detectaron {}",
            onsets.len()
        );
        // Los onsets son estrictamente crecientes
        for pair in onsets.windows(2) {
            assert!(pair[1] > pair[0]);
        }
    }

    #[test]
    fn detect_onsets_respects_refractory() {
        let audio = transient_audio();
        let handle = AnalysisHandle::new(1);
        let onsets = detect_onsets(&audio, 48000, 0.3, &handle).unwrap();
        // Intervalo mínimo (refractario) ≈ 31 frames * 512 / 48000 s
        const MIN_SPACING: f64 = 31.0 * 512.0 / 48000.0;
        for pair in onsets.windows(2) {
            assert!(
                pair[1] - pair[0] >= MIN_SPACING - 1e-9,
                "onsets {pair:?} violan el periodo refractario"
            );
        }
    }
}
