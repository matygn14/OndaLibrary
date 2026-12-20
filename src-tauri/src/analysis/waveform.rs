//! Waveform generation: min/max amplitude buckets for visualization

use crate::utils::error::{AnalysisError, AppError, AppResult};

/// Waveform data: pairs of (min, max) amplitude per time bucket
/// Stored as interleaved: [min0, max0, min1, max1, ...]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WaveformData {
    /// Number of buckets (resolution)
    pub buckets: usize,
    /// Sample rate used for analysis
    pub sample_rate: u32,
    /// Total duration in seconds
    pub duration_secs: f64,
    /// Interleaved min/max values per bucket
    pub data: Vec<f32>,
}

impl WaveformData {
    /// Create empty waveform data
    pub fn empty() -> Self {
        Self {
            buckets: 0,
            sample_rate: 0,
            duration_secs: 0.0,
            data: Vec::new(),
        }
    }

    /// Get min value for a bucket
    pub fn min(&self, bucket: usize) -> f32 {
        if bucket * 2 < self.data.len() {
            self.data[bucket * 2]
        } else {
            0.0
        }
    }

    /// Get max value for a bucket
    pub fn max(&self, bucket: usize) -> f32 {
        if bucket * 2 + 1 < self.data.len() {
            self.data[bucket * 2 + 1]
        } else {
            0.0
        }
    }

    /// Get number of buckets
    pub fn len(&self) -> usize {
        self.buckets
    }

    /// Check if empty
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// Convert to JSON string for storage
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Parse from JSON string
    pub fn from_json(json: &str) -> AppResult<Self> {
        serde_json::from_str(json)
            .map_err(|e| AppError::Analysis(AnalysisError::WorkerError(e.to_string())))
    }
}

/// Generate waveform data from mono audio
///
/// Computes min/max amplitude per time bucket for visualization.
/// This is a lightweight operation suitable for offline analysis.
pub fn generate_waveform(
    mono_audio: &[f32],
    sample_rate: u32,
    buckets: usize,
) -> AppResult<WaveformData> {
    if mono_audio.is_empty() || buckets == 0 {
        return Ok(WaveformData::empty());
    }

    let total_frames = mono_audio.len();
    let frames_per_bucket = (total_frames as f64 / buckets as f64).ceil() as usize;
    let frames_per_bucket = frames_per_bucket.max(1);

    let mut data = Vec::with_capacity(buckets * 2);
    let mut bucket_min = f32::INFINITY;
    let mut bucket_max = f32::NEG_INFINITY;
    let mut frames_in_bucket = 0;

    for (i, &sample) in mono_audio.iter().enumerate() {
        let bucket = i / frames_per_bucket;
        if bucket >= buckets {
            break;
        }

        if sample < bucket_min {
            bucket_min = sample;
        }
        if sample > bucket_max {
            bucket_max = sample;
        }
        frames_in_bucket += 1;

        // Check if we've filled the current bucket
        if frames_in_bucket >= frames_per_bucket || i == total_frames - 1 {
            // Handle case where bucket has no frames (shouldn't happen with ceil)
            if frames_in_bucket == 0 {
                data.push(0.0);
                data.push(0.0);
            } else {
                data.push(bucket_min);
                data.push(bucket_max);
            }

            // Move to next bucket
            bucket_min = f32::INFINITY;
            bucket_max = f32::NEG_INFINITY;
            frames_in_bucket = 0;
        }
    }

    // Fill any remaining buckets with zeros
    while data.len() < buckets * 2 {
        data.push(0.0);
        data.push(0.0);
    }

    let duration_secs = total_frames as f64 / sample_rate as f64;

    Ok(WaveformData {
        buckets,
        sample_rate,
        duration_secs,
        data,
    })
}

/// Waveform generation configuration
#[derive(Debug, Clone, Copy)]
pub struct WaveformConfig {
    /// Number of buckets for the waveform (resolution)
    /// Typical values: 1000-4000 for good visualization
    pub buckets: usize,
}

impl Default for WaveformConfig {
    fn default() -> Self {
        Self { buckets: 2000 }
    }
}

impl WaveformConfig {
    /// Create with custom bucket count
    pub fn with_buckets(buckets: usize) -> Self {
        Self { buckets }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_waveform_generation() {
        // Create a simple sine wave
        let sample_rate = 48000;
        let duration = 1.0; // 1 second
        let frames = (sample_rate as f64 * duration) as usize;
        let mut audio = Vec::with_capacity(frames);
        for i in 0..frames {
            let t = i as f64 / sample_rate as f64;
            audio.push((2.0 * std::f64::consts::PI * 440.0 * t).sin() as f32 * 0.5);
        }

        let waveform = generate_waveform(&audio, sample_rate, 100).unwrap();
        assert_eq!(waveform.buckets, 100);
        assert!(waveform.data.len() == 200);
        assert!(waveform.duration_secs > 0.9 && waveform.duration_secs < 1.1);
    }

    #[test]
    fn test_waveform_empty() {
        let waveform = generate_waveform(&[], 48000, 100).unwrap();
        assert!(waveform.is_empty());
        assert_eq!(waveform.buckets, 0);
    }

    #[test]
    fn test_waveform_min_max() {
        let audio = vec![-1.0, -0.5, 0.0, 0.5, 1.0];
        let waveform = generate_waveform(&audio, 48000, 2).unwrap();
        assert_eq!(waveform.buckets, 2);
        assert_eq!(waveform.data.len(), 4);

        // With 5 frames and 2 buckets, frames_per_bucket = ceil(5/2) = 3
        // Bucket 0: indices 0,1,2 -> [-1.0, -0.5, 0.0] -> min=-1.0, max=0.0
        // Bucket 1: indices 3,4 -> [0.5, 1.0] -> min=0.5, max=1.0
        assert!((waveform.min(0) + 1.0).abs() < 0.01);
        assert!((waveform.max(0) - 0.0).abs() < 0.01);
        assert!((waveform.min(1) - 0.5).abs() < 0.01);
        assert!((waveform.max(1) - 1.0).abs() < 0.01);
    }
}
