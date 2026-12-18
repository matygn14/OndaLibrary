//! Shared audio utilities (resampling, mono conversion, etc.)

use crate::utils::error::{AppError, AppResult};

/// Resample interleaved audio from source sample rate to target sample rate.
///
/// Simple linear interpolation (good enough for analysis/preview needs).
pub fn resample_audio(
    input: Vec<f32>,
    source_rate: u32,
    target_rate: u32,
    channels: u16,
) -> AppResult<Vec<f32>> {
    if input.is_empty() || source_rate == 0 {
        return Ok(vec![]);
    }

    if source_rate == target_rate {
        return Ok(input);
    }

    let ch = channels.max(1) as usize;
    let frames_in = input.len() / ch;
    let frames_out = ((frames_in as f64 * target_rate as f64) / source_rate as f64).ceil() as usize;

    let ratio = source_rate as f64 / target_rate as f64;
    let mut output = Vec::with_capacity(frames_out * ch);

    for out_frame in 0..frames_out {
        let pos = out_frame as f64 * ratio;
        let idx = pos.floor() as usize;
        let frac = (pos - idx as f64) as f32;
        let idx_next = (idx + 1).min(frames_in);

        for c in 0..ch {
            let a = input.get(idx * ch + c).copied().unwrap_or(0.0);
            let b = input.get(idx_next * ch + c).copied().unwrap_or(0.0);
            output.push(a + (b - a) * frac);
        }
    }

    Ok(output)
}

/// Convert interleaved stereo to mono
#[allow(clippy::chunks_exact_to_as_chunks)]
pub fn convert_to_mono(stereo: &[f32]) -> Vec<f32> {
    stereo
        .chunks_exact(2)
        .map(|frame| (frame[0] + frame[1]) * 0.5)
        .collect()
}

/// Convert interleaved audio to mono (handles any channel count)
pub fn convert_to_mono_general(audio: &[f32], channels: u16) -> Vec<f32> {
    if channels <= 1 {
        return audio.to_vec();
    }

    let ch = channels as usize;
    let frames = audio.len() / ch;
    let mut output = Vec::with_capacity(frames);

    for i in 0..frames {
        let mut sum = 0.0;
        for c in 0..ch {
            sum += audio[i * ch + c];
        }
        output.push(sum / ch as f32);
    }

    output
}

/// Verify an audio file is valid by probing its header only (no full decode)
pub fn verify_audio_file(path: &std::path::Path) -> AppResult<()> {
    let file = std::fs::File::open(path)
        .map_err(|e| AppError::Audio(crate::utils::error::AudioError::DecoderError(format!(
            "Failed to open file: {}", e
        ))))?;

    let mss = symphonia::core::io::MediaSourceStream::new(Box::new(file), Default::default());
    let hint = symphonia::core::probe::Hint::new();

    let _probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &symphonia::core::formats::FormatOptions::default(),
            &symphonia::core::meta::MetadataOptions::default(),
        )
        .map_err(|e| AppError::Audio(crate::utils::error::AudioError::DecoderError(format!(
            "Format probe failed: {}", e
        ))))?;

    // Check that there's at least one supported audio track
    // Note: We can't easily access the format after the probe without keeping it alive,
    // so we just verify the probe succeeded. The actual decode will validate further.
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resample_same_rate() {
        let input = vec![1.0, 2.0, 3.0, 4.0]; // stereo: 2 frames
        let result = resample_audio(input.clone(), 44100, 44100, 2).unwrap();
        assert_eq!(result, input);
    }

    #[test]
    fn test_resample_upsample() {
        let input = vec![1.0, 1.0, 2.0, 2.0, 3.0, 3.0]; // stereo: 3 frames at 44100
        let result = resample_audio(input, 44100, 88200, 2).unwrap();
        // Should have 6 frames (doubled)
        assert_eq!(result.len(), 12);
    }

    #[test]
    fn test_convert_to_mono() {
        let stereo = vec![1.0, -1.0, 0.5, -0.5]; // 2 frames
        let mono = convert_to_mono(&stereo);
        assert_eq!(mono, vec![0.0, 0.0]);
    }
}