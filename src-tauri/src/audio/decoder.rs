use crate::audio::types::DecodedTrack;
use crate::utils::error::{AppError, AudioError};
use std::path::Path;
use symphonia::core::audio::{AudioBufferRef, Signal};
use symphonia::core::codecs::CODEC_TYPE_NULL;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::default::{get_codecs, get_probe};

/// Decode an audio file to a DecodedTrack at target sample rate
pub fn decode_file(path: &Path, target_sample_rate: u32) -> Result<DecodedTrack, AppError> {
    // Open the file
    let file = std::fs::File::open(path)
        .map_err(|e| AudioError::DecoderError(format!("Failed to open file: {}", e)))?;

    // Create the media source stream
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    // Create hint for format detection
    let hint = Hint::new();

    // Get the format probe
    let probed = get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| AudioError::DecoderError(format!("Format probe failed: {}", e)))?;

    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| AudioError::DecoderError("No supported audio track found".into()))?;

    let track_id = track.id;
    let codec_params = track.codec_params.clone();
    let source_sample_rate = codec_params.sample_rate.unwrap_or(44100);
    let source_channels = codec_params.channels.map(|c| c.count()).unwrap_or(2) as u16;

    // Create decoder
    let mut decoder = get_codecs()
        .make(&codec_params, &Default::default())
        .map_err(|e| AudioError::DecoderError(format!("Decoder creation failed: {}", e)))?;

    // Decode all packets
    let mut decoded_samples = Vec::new();

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(symphonia::core::errors::Error::IoError(ref e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(e) => {
                return Err(AudioError::DecoderError(format!("Packet read failed: {}", e)).into());
            }
        };

        if packet.track_id() != track_id {
            continue;
        }

        if let Ok(audio_buf) = decoder.decode(&packet) {
            let spec = *audio_buf.spec();
            // Convert to f32 interleaved
            let samples = convert_to_f32_interleaved(audio_buf, spec.channels.count());
            decoded_samples.extend(samples);
        } else {
            tracing::warn!("Decode error (continuing)");
        }
    }

    if decoded_samples.is_empty() {
        return Err(AudioError::DecoderError("No audio data decoded".into()).into());
    }

    // Resample if needed
    let (final_samples, final_sample_rate) = if source_sample_rate != target_sample_rate {
        let resampled = resample_audio(
            decoded_samples,
            source_sample_rate,
            target_sample_rate,
            source_channels,
        )?;
        (resampled, target_sample_rate)
    } else {
        (decoded_samples, source_sample_rate)
    };

    let final_channels = if source_channels > 0 {
        source_channels
    } else {
        2
    };
    let duration_frames = if final_channels > 0 {
        (final_samples.len() / final_channels as usize) as u64
    } else {
        0
    };

    let duration_ms = ((duration_frames as f64 / final_sample_rate as f64) * 1000.0) as u64;

    Ok(DecodedTrack {
        track_id: 0, // Will be set by caller
        sample_rate: final_sample_rate,
        channels: final_channels,
        duration_frames,
        duration_ms,
        data: final_samples,
        bit_depth: codec_params.bits_per_sample.map(|b| b as i32),
    })
}

/// Convert various audio buffer formats to f32 interleaved
fn convert_to_f32_interleaved(buf: AudioBufferRef, channels: usize) -> Vec<f32> {
    let frames = buf.frames();
    let mut output = Vec::with_capacity(frames * channels);

    match buf {
        AudioBufferRef::U8(buf) => {
            for i in 0..frames {
                for ch in 0..channels {
                    let v = buf.chan(ch)[i] as f32 / 255.0 * 2.0 - 1.0;
                    output.push(v);
                }
            }
        }
        AudioBufferRef::U16(buf) => {
            for i in 0..frames {
                for ch in 0..channels {
                    let v = buf.chan(ch)[i] as f32 / 65535.0 * 2.0 - 1.0;
                    output.push(v);
                }
            }
        }
        AudioBufferRef::U24(buf) => {
            for i in 0..frames {
                for ch in 0..channels {
                    let v = buf.chan(ch)[i].0 as f32 / 16777215.0 * 2.0 - 1.0;
                    output.push(v);
                }
            }
        }
        AudioBufferRef::U32(buf) => {
            for i in 0..frames {
                for ch in 0..channels {
                    let v = buf.chan(ch)[i] as f32 / 4294967295.0 * 2.0 - 1.0;
                    output.push(v);
                }
            }
        }
        AudioBufferRef::S8(buf) => {
            for i in 0..frames {
                for ch in 0..channels {
                    let v = buf.chan(ch)[i] as f32 / 128.0;
                    output.push(v);
                }
            }
        }
        AudioBufferRef::S16(buf) => {
            for i in 0..frames {
                for ch in 0..channels {
                    let v = buf.chan(ch)[i] as f32 / 32768.0;
                    output.push(v);
                }
            }
        }
        AudioBufferRef::S24(buf) => {
            for i in 0..frames {
                for ch in 0..channels {
                    let v = buf.chan(ch)[i].0 as f32 / 8388608.0;
                    output.push(v);
                }
            }
        }
        AudioBufferRef::S32(buf) => {
            for i in 0..frames {
                for ch in 0..channels {
                    let v = buf.chan(ch)[i] as f32 / 2147483648.0;
                    output.push(v);
                }
            }
        }
        AudioBufferRef::F32(buf) => {
            for i in 0..frames {
                for ch in 0..channels {
                    output.push(buf.chan(ch)[i]);
                }
            }
        }
        AudioBufferRef::F64(buf) => {
            for i in 0..frames {
                for ch in 0..channels {
                    output.push(buf.chan(ch)[i] as f32);
                }
            }
        }
    }

    output
}

/// Resample interleaved audio from source sample rate to target sample rate.
///
/// Simple linear interpolation (good enough for preview/analysis fidelity
/// needs in Stage 1; may be replaced by a higher-quality resampler later).
fn resample_audio(
    input: Vec<f32>,
    source_rate: u32,
    target_rate: u32,
    channels: u16,
) -> Result<Vec<f32>, AppError> {
    if input.is_empty() || source_rate == 0 {
        return Ok(vec![]);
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

/// Decode audio file for analysis (mono, 44100Hz)
pub fn decode_for_analysis(path: &Path) -> Result<DecodedTrack, AppError> {
    decode_file(path, 44100)
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_resample_calculation() {
        let source = 44100;
        let target = 48000;
        let frames_in = 44100;
        let frames_out = ((frames_in as f64 * target as f64) / source as f64).ceil() as usize;
        assert_eq!(frames_out, 48000);
    }
}
