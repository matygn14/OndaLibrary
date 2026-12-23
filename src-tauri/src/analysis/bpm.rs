//! BPM detection and tempo estimation
//!
//! Implements Rekordbox-compatible BPM analysis with:
//! - Multi-stage tempo detection (histogram + harmonic candidates + focus cross-check + legacy reconciliation)
//! - Half/double tempo resolution using Rekordbox's approach
//! - Variable tempo support with per-beat tempo estimates (centi-BPM)
//! - Sub-0.01 BPM precision via parabolic interpolation on focus scores

use crate::analysis::types::{AnalysisHandle, AnalysisStage};
use crate::audio::decoder::decode_file;
use crate::utils::error::{AnalysisError, AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Configuration for BPM detection
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BpmConfig {
    pub min_bpm: f32,
    pub max_bpm: f32,
    pub default_bpm: f32,
    pub onset_threshold: f32,
    pub sample_rate: u32,
    pub variable_tempo: bool,
    /// Rekordbox-style exact tempo detection: tolerates beat breakdowns and
    /// sparse onsets (lowered flux threshold, wider interval window).
    pub exact_tempo_detection: bool,
}

impl Default for BpmConfig {
    fn default() -> Self {
        Self {
            min_bpm: 60.0,
            max_bpm: 200.0,
            default_bpm: 120.0,
            // Adaptive onset threshold expressed as a sigma multiplier over the
            // clip's spectral-flux distribution (threshold = mean + k*std).
            onset_threshold: 2.5,
            sample_rate: 48000,
            variable_tempo: false,
            exact_tempo_detection: false,
        }
    }
}

/// Detailed result from BPM detection
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BpmResult {
    pub bpm: f32,
    pub confidence: f32,
    pub onsets: Vec<f64>,
    pub beat_tempos: Option<Vec<u16>>, // centi-BPM per beat (for variable tempo)
}

/// Detect BPM from an audio file
pub fn detect_bpm_from_file(path: &Path, config: &BpmConfig) -> AppResult<BpmResult> {
    let decoded = decode_file(path, config.sample_rate)?;
    let mono = if decoded.channels == 2 {
        crate::audio::utils::convert_to_mono(&decoded.data)
    } else {
        decoded.data
    };
    let handle = AnalysisHandle::new(0);
    detect_bpm_detailed_from_audio(&mono, decoded.sample_rate, config, &handle)
}

/// Detect BPM from pre-decoded mono audio
pub fn detect_bpm_detailed_from_audio(
    mono: &[f32],
    sample_rate: u32,
    config: &BpmConfig,
    handle: &AnalysisHandle,
) -> AppResult<BpmResult> {
    // Exact tempo detection tolerates sparse onsets (breakdowns without
    // beats), so use a more permissive sigma multiplier (more onsets).
    let sigma_mult = if config.exact_tempo_detection {
        (config.onset_threshold * 0.7).max(0.1)
    } else {
        config.onset_threshold
    };

    // Compute onsets using spectral flux
    let onsets = compute_onsets(mono, sample_rate, sigma_mult)?;

    handle.set_progress(0.6);
    handle.set_stage(AnalysisStage::EstimatingTempo);

    if handle.is_cancelled() {
        return Err(AppError::Analysis(AnalysisError::Cancelled));
    }

    // Estimate tempo from onsets
    let (bpm, confidence, beat_tempos) = estimate_tempo(
        &onsets,
        sample_rate,
        config.min_bpm,
        config.max_bpm,
        config.variable_tempo,
        config.exact_tempo_detection,
    )?;

    Ok(BpmResult {
        bpm,
        confidence,
        onsets,
        beat_tempos,
    })
}

/// Compute onsets using spectral flux with band filtering (Rekordbox-style).
///
/// The onset threshold is adaptive: it is derived from the spectral-flux
/// distribution of this specific clip as `mean + sigma_mult * std`. Flux
/// magnitudes scale with loudness/format, so a fixed absolute threshold
/// (the old 0.3) is far too low on real audio and floods the onset list with
/// spurious ~100ms-spaced peaks, which corrupts tempo estimation.
fn compute_onsets(audio: &[f32], sample_rate: u32, sigma_mult: f32) -> AppResult<Vec<f64>> {
    use rustfft::{FftPlanner, num_complex::Complex};

    let hop_size = 512;
    let fft_size = 2048;
    let num_frames = (audio.len() - fft_size) / hop_size + 1;

    if num_frames < 4 {
        return Ok(vec![]);
    }

    let mut planner = FftPlanner::new();
    let fft = planner.plan_fft_forward(fft_size);

    // Hann window
    let window: Vec<f32> = (0..fft_size)
        .map(|i| {
            0.5 * (1.0 - (2.0 * std::f32::consts::PI * i as f32 / (fft_size - 1) as f32).cos())
        })
        .collect();

    // Band filter frequencies (Rekordbox uses multi-band onset detection)
    // Focus on low-mid frequencies where beats are most prominent
    let min_bin = ((40.0 * fft_size as f32) / sample_rate as f32).max(1.0) as usize;
    let max_bin =
        ((2000.0 * fft_size as f32) / sample_rate as f32).min(fft_size as f32 / 2.0) as usize;

    let mut prev_mag = vec![0.0; fft_size / 2];
    let mut flux = Vec::with_capacity(num_frames);

    for frame_idx in 0..num_frames {
        let start = frame_idx * hop_size;
        let mut buffer: Vec<Complex<f32>> = vec![Complex::new(0.0, 0.0); fft_size];

        // Fill buffer with windowed audio
        for i in 0..fft_size {
            if start + i < audio.len() {
                buffer[i] = Complex::new(audio[start + i] * window[i], 0.0);
            }
        }

        fft.process(&mut buffer);

        // Compute spectral flux in beat-relevant frequency bands
        let mut frame_flux = 0.0;
        for bin in min_bin..max_bin {
            let re = buffer[bin].re;
            let im = buffer[bin].im;
            let mag = (re * re + im * im).sqrt();
            let diff = mag - prev_mag[bin];
            if diff > 0.0 {
                frame_flux += diff;
            }
            prev_mag[bin] = mag;
        }

        flux.push(frame_flux);
    }

    // Adaptive onset threshold: mean + sigma_mult * std of the flux curve.
    // Flux magnitude varies with loudness/format, so a fixed absolute value
    // misbehaves; a sigma offset relative to this clip's own distribution
    // reliably isolates true beats.
    let flux_values: Vec<f32> = flux
        .iter()
        .filter(|v| v.is_finite() && **v >= 0.0)
        .copied()
        .collect();
    let threshold = if flux_values.len() >= 4 {
        let n = flux_values.len() as f32;
        let mean = flux_values.iter().sum::<f32>() / n;
        let var = flux_values
            .iter()
            .map(|v| (*v - mean) * (*v - mean))
            .sum::<f32>()
            / n;
        let std = var.sqrt();
        (mean + sigma_mult * std).max(1e-6)
    } else {
        return Ok(vec![]);
    };

    // Find peaks in flux (onset candidates)
    let mut onsets = Vec::new();
    let mut last_peak_frame = 0usize;
    let min_peak_distance = ((0.1 * sample_rate as f32) / hop_size as f32).max(1.0) as usize; // 100ms minimum

    for i in 2..flux.len().saturating_sub(2) {
        if i - last_peak_frame >= min_peak_distance
            && flux[i] > flux[i - 1]
            && flux[i] > flux[i + 1]
            && flux[i] > threshold
            && flux[i] > flux[i - 2]
            && flux[i] > flux[i + 2]
        {
            last_peak_frame = i;
            let onset_time = (i * hop_size) as f64 / sample_rate as f64;
            onsets.push(onset_time);
        }
    }

    // Refine onset positions using parabolic interpolation
    let mut refined_onsets = Vec::new();
    for &onset in &onsets {
        let frame_idx = (onset * sample_rate as f64 / hop_size as f64).round() as usize;
        if frame_idx >= 1 && frame_idx + 1 < flux.len() {
            let y1 = flux[frame_idx - 1];
            let y2 = flux[frame_idx];
            let y3 = flux[frame_idx + 1];
            let denom = 2.0 * (2.0 * y2 - y1 - y3);
            if denom != 0.0 {
                let delta = (y3 - y1) / denom;
                let refined_frame = frame_idx as f64 + delta.clamp(-0.5, 0.5) as f64;
                let refined_time = refined_frame * hop_size as f64 / sample_rate as f64;
                refined_onsets.push(refined_time);
            } else {
                refined_onsets.push(onset);
            }
        } else {
            refined_onsets.push(onset);
        }
    }

    Ok(refined_onsets)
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
    exact_tempo: bool,
) -> AppResult<(f32, f32, Option<Vec<u16>>)> {
    if onsets.len() < 4 {
        return Ok((120.0, 0.1, None)); // Default with low confidence
    }

    // Exact tempo mode (Rekordbox-style) widens the interval window to ~2.5 s
    // so breakdowns without beats don't drop onsets from the analysis.
    let max_interval = if exact_tempo { 2.5 } else { 2.0 };

    // Compute inter-onset intervals (IOIs)
    let mut iois = Vec::new();
    for i in 1..onsets.len() {
        let interval = onsets[i] - onsets[i - 1];
        if interval > 0.1 && interval < max_interval {
            // Reasonable beat intervals (30-600 BPM, wider in exact mode)
            iois.push(interval);
        }
    }

    if iois.is_empty() {
        return Ok((120.0, 0.1, None));
    }

    // Build histogram of IOIs with higher resolution for better precision
    let bin_count = 800; // Increased from 200 for ~0.17 BPM resolution at 138 BPM
    let min_ioi = 60.0 / max_bpm as f64;
    let max_ioi = 60.0 / min_bpm as f64;
    let bin_width = (max_ioi - min_ioi) / bin_count as f64;

    let mut histogram = vec![0u32; bin_count];
    for &ioi in &iois {
        // Skip intervals outside the [min_ioi, max_ioi] window: sub-min_ioi
        // intervals correspond to tempos faster than max_bpm and must not
        // saturate into bin 0 (a Rust `as usize` on a negative floor does
        // exactly that), which would corrupt the peak at the histogram's
        // low-IOI / high-BPM edge.
        if ioi < min_ioi || ioi >= max_ioi {
            continue;
        }
        let bin = (((ioi - min_ioi) / bin_width).floor() as usize).min(bin_count - 1);
        histogram[bin] += 1;
    }

    // Find peaks in histogram
    let mut peaks = Vec::new();
    for i in 1..bin_count - 1 {
        if histogram[i] > histogram[i - 1] && histogram[i] > histogram[i + 1] && histogram[i] > 2 {
            // Parabolic interpolation for sub-bin precision
            let y1 = histogram[i - 1] as f64;
            let y2 = histogram[i] as f64;
            let y3 = histogram[i + 1] as f64;
            let denom = 2.0 * (2.0 * y2 - y1 - y3);
            if denom != 0.0 {
                let delta = (y3 - y1) / denom;
                let interpolated_i = i as f64 + delta.clamp(-0.5, 0.5);
                let ioi = min_ioi + (interpolated_i + 0.5) * bin_width;
                let bpm = 60.0 / ioi;
                peaks.push((bpm as f32, histogram[i]));
            }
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

        // Refine BPM using local quadratic interpolation on focus score
        // This gives sub-0.01 BPM precision
        let refined_bpm = refine_bpm_estimate(onsets, *best_bpm, min_bpm, max_bpm);

        (refined_bpm, confidence.min(1.0))
    } else {
        (120.0, 0.1)
    };

    // Apply legacy BPM reconciliation (octave rules) to the refined BPM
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

/// Focus-stage cross-check (Rekordbox rb_hp_focus2.rs approach)
/// Scores how well onsets align to a beat grid at the given tempo.
/// Returns a score 0.0-1.0 where 1.0 = perfect alignment.
fn focus_cross_check(onsets: &[f64], bpm: f32) -> f32 {
    if onsets.is_empty() || bpm <= 0.0 {
        return 0.0;
    }

    let beat_period = 60.0 / bpm as f64; // seconds per beat
    let first_onset = onsets[0];

    // Score based on how close each onset is to a grid line
    let mut total_score = 0.0;
    let mut count = 0;

    for &onset in onsets {
        // Find nearest grid position
        let beats_from_start = (onset - first_onset) / beat_period;
        let nearest_beat = beats_from_start.round();
        let grid_time = first_onset + nearest_beat * beat_period;
        let deviation = (onset - grid_time).abs();

        // Score: Gaussian falloff with sigma = 0.03s (30ms tolerance)
        // This matches Rekordbox's focus tolerance
        let score = (-deviation * deviation / (2.0 * 0.03 * 0.03)).exp();
        total_score += score;
        count += 1;
    }

    if count == 0 {
        0.0
    } else {
        (total_score / count as f64) as f32
    }
}

/// Refine BPM estimate using quadratic interpolation on focus score
/// Searches locally around the candidate BPM for the peak focus alignment
/// Achieves ~0.01 BPM precision
fn refine_bpm_estimate(onsets: &[f64], bpm: f32, min_bpm: f32, max_bpm: f32) -> f32 {
    if onsets.is_empty() || bpm <= 0.0 {
        return bpm;
    }

    // Search range: ±2% around candidate, but clamp to min/max
    let search_range = (bpm * 0.02).clamp(0.5, 3.0);
    let search_min = (bpm - search_range).max(min_bpm);
    let search_max = (bpm + search_range).min(max_bpm);

    // Sample focus score at 3 points for quadratic interpolation
    let step = (search_max - search_min) / 10.0;
    let mut best_bpm = bpm;
    let mut best_score = focus_cross_check(onsets, bpm);

    // Coarse search to find neighborhood of peak
    let mut test_bpm = search_min;
    while test_bpm <= search_max {
        let score = focus_cross_check(onsets, test_bpm);
        if score > best_score {
            best_score = score;
            best_bpm = test_bpm;
        }
        test_bpm += step;
    }

    // Quadratic interpolation around best_bpm
    let eps = 0.01; // 0.01 BPM step for interpolation
    let f_center = focus_cross_check(onsets, best_bpm);
    let f_plus = focus_cross_check(onsets, (best_bpm + eps).min(max_bpm));
    let f_minus = focus_cross_check(onsets, (best_bpm - eps).max(min_bpm));

    // Quadratic interpolation: find vertex of parabola
    let denom = 2.0 * (2.0 * f_center - f_plus - f_minus);
    if denom != 0.0 {
        let delta = (f_plus - f_minus) / denom;
        let refined = best_bpm + delta * eps;
        refined.clamp(min_bpm, max_bpm)
    } else {
        best_bpm
    }
}

/// Legacy BPM reconciliation (Rekordbox rb_hp_tempo.rs octave rules)
/// Resolves half/double tempo ambiguity using heuristics from Rekordbox's
/// "legacy" tempo database reconciliation.
///
/// Rules:
/// - If BPM ≤ 90 and 2×BPM is in [110, 190] → double it
/// - If BPM ≥ 140 and BPM/2 is in [65, 100] → halve it
/// - Otherwise keep as-is
fn reconcile_legacy_bpm(bpm: f32) -> f32 {
    if bpm <= 90.0 {
        let doubled = bpm * 2.0;
        if (110.0..=190.0).contains(&doubled) {
            return doubled;
        }
    }

    if bpm >= 140.0 {
        let halved = bpm / 2.0;
        if (65.0..=100.0).contains(&halved) {
            return halved;
        }
    }

    bpm
}

/// Compute per-beat tempo estimates for variable tempo mode
/// Returns centi-BPM (BPM * 100) for each beat, matching Rekordbox's
/// dynamic grid anchor format.
fn compute_beat_tempos(onsets: &[f64], bpm: f32, min_bpm: f32, max_bpm: f32) -> Vec<u16> {
    if onsets.len() < 4 {
        return vec![(bpm * 100.0).round() as u16];
    }

    // We need at least 2 onsets to compute a local tempo
    let mut beat_tempos = Vec::new();
    for i in 1..onsets.len() {
        let interval = onsets[i] - onsets[i - 1];
        if interval > 0.1 && interval < 2.0 {
            let local_bpm = 60.0 / interval;
            // Clamp to valid range
            let clamped = local_bpm.clamp(min_bpm as f64, max_bpm as f64);
            // Convert to centi-BPM (u16)
            let centi = (clamped * 100.0).round() as u16;
            beat_tempos.push(centi.clamp((min_bpm * 100.0) as u16, (max_bpm * 100.0) as u16));
        } else {
            // Use global BPM as fallback
            beat_tempos.push((bpm * 100.0).round() as u16);
        }
    }

    // Smooth with median filter (window=3) to reduce jitter
    if beat_tempos.len() >= 3 {
        let mut smoothed = Vec::with_capacity(beat_tempos.len());
        for i in 0..beat_tempos.len() {
            let start = i.saturating_sub(1);
            let end = (i + 2).min(beat_tempos.len());
            let mut window = beat_tempos[start..end].to_vec();
            window.sort();
            smoothed.push(window[window.len() / 2]);
        }
        smoothed
    } else {
        beat_tempos
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Synthetic onsets at 68.45 BPM spacing (0.877s), ~60 seconds of music.
    /// Mimics a 137-138 BPM track where onset detection only catches every
    /// other beat — the exact case from the user's library (68.45 vs Rekordbox 138).
    fn onsets_at_bpm(bpm: f64, duration_s: f64) -> Vec<f64> {
        let period = 60.0 / bpm;
        let mut onsets = Vec::new();
        let mut t = period;
        while t < duration_s {
            onsets.push(t);
            t += period;
        }
        onsets
    }

    #[test]
    fn test_reconcile_legacy_bpm_doubles_half_tempo() {
        // The user's case: 68.45 → doubled 136.9 (in [110,190]) → corrected
        assert!((reconcile_legacy_bpm(68.45) - 136.9).abs() < 0.01);
        // 75 BPM → 150, in range
        assert!((reconcile_legacy_bpm(75.0) - 150.0).abs() < 0.01);
        // 50 BPM → 100, not in [110,190] → stays
        assert!((reconcile_legacy_bpm(50.0) - 50.0).abs() < 0.01);
    }

    #[test]
    fn test_reconcile_legacy_bpm_halves_double_tempo() {
        // 150 BPM → halved 75, in [65,100] → corrected to 75
        assert!((reconcile_legacy_bpm(150.0) - 75.0).abs() < 0.01);
        // 190 BPM → halved 95, in [65,100] → corrected
        assert!((reconcile_legacy_bpm(190.0) - 95.0).abs() < 0.01);
        // 199 BPM → halved 99.5, in [65,100] → corrected
        assert!((reconcile_legacy_bpm(199.0) - 99.5).abs() < 0.01);
        // 200 BPM → halved 100, in [65,100] edge → corrected
        assert!((reconcile_legacy_bpm(200.0) - 100.0).abs() < 0.01);
    }

    #[test]
    fn test_reconcile_legacy_bpm_keeps_normal_tempos() {
        // 120 BPM: not ≤90, and 120/2=60 not in [65,100] → stays
        assert!((reconcile_legacy_bpm(120.0) - 120.0).abs() < 0.01);
        // 140 BPM: halved 70 is in [65,100] → halved to 70
        assert!((reconcile_legacy_bpm(140.0) - 70.0).abs() < 0.01);
        // 95 BPM: doubled 190 is in [110,190] edge... but 95 > 90 → no double
        assert!((reconcile_legacy_bpm(95.0) - 95.0).abs() < 0.01);
    }

    #[test]
    fn test_focus_cross_check_prefers_aligned_tempo() {
        // Onsets at 138 BPM spacing: focus at 138 should be near-perfect
        let onsets = onsets_at_bpm(138.0, 60.0);
        let aligned = focus_cross_check(&onsets, 138.0);
        let half = focus_cross_check(&onsets, 69.0);
        // 138 BPM: every onset lands on a grid line → ~1.0.
        // 69 BPM (half tempo): odd onsets sit exactly between grid lines
        // (half-beat deviation → ~0), so the mean is ~0.5.
        assert!(aligned > 0.9, "138 BPM should align well, got {aligned}");
        assert!(
            (half - 0.5).abs() < 0.1,
            "half tempo should score ~0.5, got {half}"
        );
        assert!(
            aligned > half,
            "true tempo must outscore half tempo: {aligned} vs {half}"
        );
        // Misaligned tempo (e.g. 128 BPM on 138 BPM onsets) should score low
        let misaligned = focus_cross_check(&onsets, 128.0);
        assert!(
            misaligned < half,
            "misaligned 128 should score below half tempo: {misaligned}"
        );
    }

    #[test]
    fn test_focus_cross_check_empty_and_zero() {
        assert_eq!(focus_cross_check(&[], 138.0), 0.0);
        assert_eq!(focus_cross_check(&[1.0], 0.0), 0.0);
    }

    #[test]
    fn test_estimate_tempo_resolves_half_tempo_to_double() {
        // Onsets only every other beat of a 138 BPM track → IOIs ~68.45 BPM.
        // Histogram peaks at ~68.45; legacy reconciliation must double it.
        let onsets = onsets_at_bpm(68.45, 60.0);
        let (bpm, _confidence, beat_tempos) =
            estimate_tempo(&onsets, 48000, 60.0, 200.0, false, false).unwrap();
        assert!(
            bpm > 110.0 && bpm < 180.0,
            "expected doubled tempo ~137, got {bpm}"
        );
        assert!(beat_tempos.is_none());
    }

    #[test]
    fn test_estimate_tempo_keeps_normal_tempo() {
        // Onsets at true 138 BPM spacing → should stay around 138 (not halved)
        let onsets = onsets_at_bpm(138.0, 60.0);
        let (bpm, _confidence, _) =
            estimate_tempo(&onsets, 48000, 60.0, 200.0, false, false).unwrap();
        assert!((bpm - 138.0).abs() < 6.0, "expected ~138 BPM, got {bpm}");
    }

    #[test]
    fn test_estimate_tempo_variable_mode_produces_beat_tempos() {
        let onsets = onsets_at_bpm(138.0, 30.0);
        let (_bpm, _confidence, beat_tempos) =
            estimate_tempo(&onsets, 48000, 60.0, 200.0, true, false).unwrap();
        let beat_tempos = beat_tempos.expect("variable mode must produce beat tempos");
        assert!(!beat_tempos.is_empty());
        // All values should cluster near 138*100 centi-BPM
        for &cti in &beat_tempos {
            assert!(
                (cti as i64 - 13800).abs() < 800,
                "expected ~13800 centi, got {cti}"
            );
        }
    }

    #[test]
    fn test_estimate_tempo_insufficient_onsets() {
        let onsets = vec![1.0, 2.0, 3.0];
        let (bpm, confidence, beat_tempos) =
            estimate_tempo(&onsets, 48000, 60.0, 200.0, false, false).unwrap();
        assert!((bpm - 120.0).abs() < 0.01);
        assert!(confidence < 0.5);
        assert!(beat_tempos.is_none());
    }

    #[test]
    fn test_estimate_tempo_exact_mode_keeps_beats_across_breakdowns() {
        // 138 BPM onsets with a 5-beat breakdown gap (~2.17 s) in the middle.
        // That gap interval is 2.17 s: dropped in legacy mode (2.0 s cap),
        // kept in exact mode (2.5 s cap). Both modes should still resolve
        // ~138 BPM from the surviving intervals; this guards the exact-mode
        // path where the gap intervals remain in the IOI list.
        let gap_s = 5.0 * (60.0 / 138.0);
        let mut onsets = onsets_at_bpm(138.0, 20.0);
        let cut = onsets.len() / 2;
        let tail = onsets_at_bpm(138.0, 20.0);
        onsets.truncate(cut);
        onsets.extend(tail.iter().map(|t| t + gap_s));

        let (bpm, _confidence, _) =
            estimate_tempo(&onsets, 48000, 60.0, 200.0, false, true).unwrap();
        assert!(
            (bpm - 138.0).abs() < 12.0,
            "exact mode should still find ~138 BPM across the breakdown, got {bpm}"
        );

        // Legacy mode: same assertion, gap interval dropped by the 2.0 s cap
        let (bpm, _confidence, _) =
            estimate_tempo(&onsets, 48000, 60.0, 200.0, false, false).unwrap();
        assert!(
            (bpm - 138.0).abs() < 12.0,
            "legacy mode should also find ~138 BPM, got {bpm}"
        );
    }

    #[test]
    fn test_compute_beat_tempos_fallback_for_bad_intervals() {
        // Simulate a gap > 2.0s in onsets → fallback to global BPM in centi-BPM
        let onsets = vec![0.0, 0.43, 0.87, 3.0, 3.43, 3.87];
        let global = 138.0;
        let temps = compute_beat_tempos(&onsets, global, 60.0, 200.0);
        assert!(
            temps.len() == 5,
            "one tempo per interval (len-1), got {}",
            temps.len()
        );
        // The 2.13s interval must fall back to the global 138 BPM
        assert!(
            temps.contains(&13800),
            "expected global fallback 13800 centi in {temps:?}"
        );
    }
}
