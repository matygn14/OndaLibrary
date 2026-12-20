//! Beat grid generation and quantization (Rekordbox-compatible)

use crate::analysis::types::{AnalysisHandle, AnalysisStage, BeatGrid, BeatGridBeat};
use crate::utils::error::{AppError, AppResult};

/// Beat grid configuration
#[derive(Debug, Clone)]
pub struct BeatGridConfig {
    pub min_beats: usize,
    pub max_beats: usize,
    pub quantization_strength: f32, // 0.0 - 1.0
    pub downbeat_detection: bool,
    /// Variable tempo mode (like Rekordbox Dynamic mode)
    pub variable_tempo: bool,
    /// Minimum tempo change threshold for variable tempo (BPM)
    pub tempo_change_threshold: f32,
}

impl Default for BeatGridConfig {
    fn default() -> Self {
        Self {
            min_beats: 4,
            max_beats: 1024,
            quantization_strength: 0.8,
            downbeat_detection: true,
            variable_tempo: false,
            tempo_change_threshold: 2.0,
        }
    }
}

/// Generate beat grid from onsets and BPM (Rekordbox-compatible)
/// Returns BeatGrid with per-beat tempo information (like Rekordbox ANLZ PQTZ)
pub fn generate_beatgrid(
    onsets: &[f64],
    bpm: f32,
    config: &BeatGridConfig,
    handle: &AnalysisHandle,
) -> AppResult<BeatGrid> {
    handle.set_progress(0.1);
    handle.set_stage(AnalysisStage::GeneratingBeatgrid);

    if onsets.is_empty() {
        return Ok(BeatGrid {
            beats: Vec::new(),
            downbeats: Vec::new(),
            bpm,
            time_signature: (4, 4),
            first_beat_offset: 0.0,
            beat_details: Vec::new(),
        });
    }

    if handle.is_cancelled() {
        return Err(AppError::Analysis(
            crate::utils::error::AnalysisError::Cancelled,
        ));
    }

    let beat_interval = 60.0 / bpm as f64;

    // Estimate first beat position
    let first_beat = estimate_first_beat(onsets, beat_interval);

    handle.set_progress(0.3);

    if handle.is_cancelled() {
        return Err(AppError::Analysis(
            crate::utils::error::AnalysisError::Cancelled,
        ));
    }

    if config.variable_tempo {
        // Dynamic mode: estimate tempo per beat using local onset intervals
        let beat_details = generate_variable_beatgrid(first_beat, onsets, config, handle)?;

        handle.set_progress(0.7);

        if handle.is_cancelled() {
            return Err(AppError::Analysis(
                crate::utils::error::AnalysisError::Cancelled,
            ));
        }

        // Extract beats and downbeats from details
        let beats: Vec<f64> = beat_details.iter().map(|b| b.time).collect();
        let downbeats: Vec<f64> = beat_details
            .iter()
            .filter(|b| b.beat_number == 1)
            .map(|b| b.time)
            .collect();

        handle.set_progress(0.9);

        // Limit to max beats
        let limited_beats: Vec<f64> = beats.into_iter().take(config.max_beats).collect();
        let limited_downbeats: Vec<f64> =
            downbeats.into_iter().take(config.max_beats / 4).collect();
        let limited_details: Vec<BeatGridBeat> =
            beat_details.into_iter().take(config.max_beats).collect();

        handle.set_progress(1.0);

        Ok(BeatGrid {
            beats: limited_beats,
            downbeats: limited_downbeats,
            bpm,
            time_signature: (4, 4),
            first_beat_offset: first_beat,
            beat_details: limited_details,
        })
    } else {
        // Normal mode: constant tempo
        generate_constant_beatgrid(onsets, bpm, first_beat, config, handle)
    }
}

/// Generate beatgrid with constant tempo (Normal mode)
fn generate_constant_beatgrid(
    onsets: &[f64],
    bpm: f32,
    first_beat: f64,
    config: &BeatGridConfig,
    handle: &AnalysisHandle,
) -> AppResult<BeatGrid> {
    let beat_interval = 60.0 / bpm as f64;

    // Generate regular beat grid
    let beats = generate_regular_grid(
        first_beat,
        beat_interval,
        onsets
            .last()
            .copied()
            .unwrap_or(first_beat + beat_interval * config.max_beats as f64),
    );

    handle.set_progress(0.5);

    if handle.is_cancelled() {
        return Err(AppError::Analysis(
            crate::utils::error::AnalysisError::Cancelled,
        ));
    }

    // Quantize beats to onsets
    let quantized_beats = quantize_beats(&beats, onsets, config.quantization_strength);

    handle.set_progress(0.7);

    if handle.is_cancelled() {
        return Err(AppError::Analysis(
            crate::utils::error::AnalysisError::Cancelled,
        ));
    }

    // Detect downbeats (every 4th beat for 4/4 time)
    let downbeats = if config.downbeat_detection {
        detect_downbeats(&quantized_beats, onsets, bpm)
    } else {
        quantized_beats.iter().step_by(4).copied().collect()
    };

    handle.set_progress(0.9);

    // Create beat details with constant tempo (BPM * 100 for Rekordbox compatibility)
    let tempo_centi = (bpm * 100.0).round() as u16;
    let beat_details: Vec<BeatGridBeat> = quantized_beats
        .iter()
        .enumerate()
        .map(|(i, &time)| BeatGridBeat {
            beat_number: ((i % 4) + 1) as u8,
            tempo: tempo_centi,
            time,
        })
        .collect();

    // Limit to max beats
    let limited_beats: Vec<f64> = quantized_beats.into_iter().take(config.max_beats).collect();
    let limited_downbeats: Vec<f64> = downbeats.into_iter().take(config.max_beats / 4).collect();
    let limited_details: Vec<BeatGridBeat> =
        beat_details.into_iter().take(config.max_beats).collect();

    handle.set_progress(1.0);

    Ok(BeatGrid {
        beats: limited_beats,
        downbeats: limited_downbeats,
        bpm,
        time_signature: (4, 4),
        first_beat_offset: first_beat,
        beat_details: limited_details,
    })
}

/// Generate beatgrid with variable tempo (Dynamic mode - like Rekordbox Dynamic)
fn generate_variable_beatgrid(
    first_beat: f64,
    onsets: &[f64],
    config: &BeatGridConfig,
    handle: &AnalysisHandle,
) -> AppResult<Vec<BeatGridBeat>> {
    // Build a grid by finding the closest onset for each expected beat position
    // and measuring local tempo between consecutive beats

    let mut beat_details = Vec::new();
    let mut current_time = first_beat;
    let mut beat_index = 0;
    let max_time = onsets.last().copied().unwrap_or(first_beat + 300.0);

    // Initial tempo estimate from first few onsets
    let mut current_bpm = estimate_local_tempo(onsets, first_beat, 0);
    let mut current_interval = 60.0 / current_bpm as f64;

    while current_time < max_time && beat_index < config.max_beats {
        // Find closest onset to expected beat position
        let closest_onset = onsets
            .iter()
            .min_by(|a, b| {
                (*a - current_time)
                    .abs()
                    .partial_cmp(&(*b - current_time).abs())
                    .unwrap()
            })
            .copied()
            .unwrap_or(current_time);

        // Quantize towards onset
        let quantized_time = current_time * (1.0 - config.quantization_strength as f64)
            + closest_onset * config.quantization_strength as f64;

        let beat_number = ((beat_index % 4) + 1) as u8;

        // Store beat with current tempo (in centi-BPM like Rekordbox)
        let tempo_centi = (current_bpm * 100.0).round().clamp(6000.0, 20000.0) as u16;
        beat_details.push(BeatGridBeat {
            beat_number,
            tempo: tempo_centi,
            time: quantized_time,
        });

        // Estimate next tempo from upcoming onsets
        if beat_index + 1 < config.max_beats {
            current_bpm = estimate_local_tempo(onsets, quantized_time, beat_index + 1);
            current_interval = 60.0 / current_bpm as f64;
        }

        current_time = quantized_time + current_interval;
        beat_index += 1;

        if beat_index % 100 == 0 && handle.is_cancelled() {
            return Err(AppError::Analysis(
                crate::utils::error::AnalysisError::Cancelled,
            ));
        }
    }

    Ok(beat_details)
}

/// Estimate local tempo around a given time position
fn estimate_local_tempo(onsets: &[f64], around_time: f64, _beat_hint: usize) -> f32 {
    // Find onsets near this position
    let window = 4.0; // 4 seconds window
    let nearby: Vec<f64> = onsets
        .iter()
        .filter(|&&o| (o - around_time).abs() < window)
        .copied()
        .collect();

    if nearby.len() < 2 {
        return 120.0; // Default
    }

    // Compute intervals between nearby onsets
    let mut intervals = Vec::new();
    for i in 1..nearby.len() {
        let interval = nearby[i] - nearby[i - 1];
        if interval > 0.2 && interval < 2.0 {
            // 30-300 BPM
            intervals.push(interval);
        }
    }

    if intervals.is_empty() {
        return 120.0;
    }

    // Use median interval for robustness
    intervals.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median_interval = intervals[intervals.len() / 2];
    60.0 / median_interval as f32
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

/// Generate regular beat grid
fn generate_regular_grid(first_beat: f64, beat_interval: f64, end_time: f64) -> Vec<f64> {
    let mut beats = Vec::new();
    let mut time = first_beat;

    while time < end_time {
        beats.push(time);
        time += beat_interval;
    }

    beats
}

/// Quantize beats to nearby onsets
fn quantize_beats(beats: &[f64], onsets: &[f64], strength: f32) -> Vec<f64> {
    let mut quantized = Vec::with_capacity(beats.len());

    for &beat in beats {
        // Find closest onset
        let mut closest_onset = beat;
        let mut min_dist = f64::INFINITY;

        for &onset in onsets {
            let dist = (onset - beat).abs();
            if dist < min_dist {
                min_dist = dist;
                closest_onset = onset;
            }
        }

        // Only quantize if onset is close enough
        let beat_interval_estimate = if beats.len() > 1 {
            beats[1] - beats[0]
        } else {
            0.5 // default
        };

        if min_dist < beat_interval_estimate * 0.3 {
            // Blend between grid position and onset
            quantized.push(beat * (1.0 - strength as f64) + closest_onset * strength as f64);
        } else {
            quantized.push(beat);
        }
    }

    quantized
}

/// Detect downbeats using spectral flux or simple heuristic
fn detect_downbeats(beats: &[f64], _onsets: &[f64], _bpm: f32) -> Vec<f64> {
    // Simple heuristic: every 4th beat is a downbeat for 4/4 time
    // In a real implementation, this would use chroma or spectral analysis
    beats.iter().step_by(4).copied().collect()
}

/// Quantize beat grid to musical grid (snap to bars/beats)
pub fn quantize_beatgrid_to_grid(grid: &BeatGrid, beat_interval: f64) -> BeatGrid {
    let mut quantized_beats = Vec::with_capacity(grid.beats.len());

    for beat in &grid.beats {
        let quantized = (beat / beat_interval).round() * beat_interval;
        quantized_beats.push(quantized);
    }

    let mut quantized_downbeats = Vec::with_capacity(grid.downbeats.len());
    for downbeat in &grid.downbeats {
        let quantized = (downbeat / beat_interval).round() * beat_interval;
        quantized_downbeats.push(quantized);
    }

    BeatGrid {
        beats: quantized_beats,
        downbeats: quantized_downbeats,
        bpm: grid.bpm,
        time_signature: grid.time_signature,
        first_beat_offset: (grid.first_beat_offset / beat_interval).round() * beat_interval,
        beat_details: grid
            .beat_details
            .iter()
            .map(|b| BeatGridBeat {
                beat_number: b.beat_number,
                tempo: b.tempo,
                time: (b.time / beat_interval).round() * beat_interval,
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::types::AnalysisHandle;

    /// Empty onsets must produce an empty grid, not a panic (old code path
    /// reached `estimate_first_beat`'s `onsets[0]` only through the guarded branch).
    #[test]
    fn beatgrid_with_empty_onsets_is_empty() {
        let handle = AnalysisHandle::new(0);
        let grid = generate_beatgrid(&[], 128.0, &BeatGridConfig::default(), &handle).unwrap();
        assert!(grid.beats.is_empty());
        assert!(grid.downbeats.is_empty());
    }

    /// A synthetic onset grid (beats every 0.5s) must not panic and must
    /// produce a reasonable number of beats with downbeats every 4th.
    #[test]
    fn beatgrid_with_regular_onsets_produces_beats() {
        let onsets: Vec<f64> = (0..200).map(|i| i as f64 * 0.5).collect();
        let handle = AnalysisHandle::new(0);
        let grid = generate_beatgrid(&onsets, 120.0, &BeatGridConfig::default(), &handle).unwrap();
        assert!(grid.beats.len() >= 10, "beats: {}", grid.beats.len());
        assert!(
            grid.downbeats.len() >= 2,
            "downbeats: {}",
            grid.downbeats.len()
        );
        assert!(grid.first_beat_offset < 1.0);
    }
}
