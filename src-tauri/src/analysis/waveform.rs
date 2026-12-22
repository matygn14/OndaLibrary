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
    /// Waveform density in buckets per second at the finest (zoomable) level.
    ///
    /// The Rekordbox-style reference stores a fixed *rate* of columns at its
    /// finest level rather than a fixed count, so detail scales with track
    /// length: a short clip and a 7-minute track get the same detail per
    /// second. 150/s is dense enough that the zoom window shows real
    /// structure (≈3000 samples across a 20-second window) while the actual
    /// bucket count is still derived from the track's duration.
    pub buckets_per_sec: f32,
}

impl Default for WaveformConfig {
    fn default() -> Self {
        Self {
            buckets_per_sec: 150.0,
        }
    }
}

impl WaveformConfig {
    /// Bucket count for a track of the given duration, derived from the
    /// density. Clamped so tiny clips don't under-produce and hour-long
    /// recordings don't over-produce.
    pub fn buckets_for(&self, duration_secs: f64) -> usize {
        if !(duration_secs.is_finite()) || duration_secs <= 0.0 {
            return 0;
        }
        let n = (duration_secs * self.buckets_per_sec as f64).round() as usize;
        n.clamp(8, 40_000)
    }

    /// Create with custom buckets-per-second density
    pub fn with_buckets_per_sec(buckets_per_sec: f32) -> Self {
        Self { buckets_per_sec }
    }
}

/// Per-bucket band energies for colored waveforms (Rekordbox-style).
///
/// Each bucket holds normalized RMS energy (0.0..=1.0, relative to the
/// loudest bucket across ALL three bands) for three frequency bands,
/// interleaved as `[low0, mid0, high0, low1, mid1, high1, ...]`:
/// - **low**: 0..~250 Hz (kick/bass)
/// - **mid**: ~250..4000 Hz (vocals/synths)
/// - **high**: ~4000 Hz..Nyquist (hi-hats/cymbals)
///
/// Normalizing against a single global scale (instead of each band's own
/// peak) preserves the relative intensity between bands, which is what
/// the Blue / RGB / 3-Band color modes use to drive their colors.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BandEnergies {
    /// Number of buckets
    pub buckets: usize,
    /// Sample rate used for analysis
    pub sample_rate: u32,
    /// Total duration in seconds
    pub duration_secs: f64,
    /// Interleaved low/mid/high normalized RMS values per bucket
    pub data: Vec<f32>,
}

impl BandEnergies {
    /// Get the low-band energy for a bucket
    pub fn low(&self, bucket: usize) -> f32 {
        band_value(&self.data, bucket, 0)
    }

    /// Get the mid-band energy for a bucket
    pub fn mid(&self, bucket: usize) -> f32 {
        band_value(&self.data, bucket, 1)
    }

    /// Get the high-band energy for a bucket
    pub fn high(&self, bucket: usize) -> f32 {
        band_value(&self.data, bucket, 2)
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
        if json.is_empty() {
            return Ok(Self {
                buckets: 0,
                sample_rate: 0,
                duration_secs: 0.0,
                data: Vec::new(),
            });
        }
        serde_json::from_str(json)
            .map_err(|e| AppError::Analysis(AnalysisError::WorkerError(e.to_string())))
    }
}

fn band_value(data: &[f32], bucket: usize, band: usize) -> f32 {
    let i = bucket * 3 + band;
    if i < data.len() { data[i] } else { 0.0 }
}

/// 4th-order Butterworth lowpass: two cascaded 2nd-order biquad sections
/// (Q = 0.7071, flat passband, steep transition ≈ −80 dB/decade combined).
///
/// Coefficients are the standard RBJ 2nd-order lowpass design (Audio EQ
/// Cookbook) with Q = 0.7071 (Butterworth): from ω₀ = 2π·fc/fs and
/// α = sin(ω₀)/(2Q),
///
/// ```text
/// A  = 1 + α
/// b0 = 0.5(1 − cos ω₀)/A,  b1 = (1 − cos ω₀)/A,  b2 = b0
/// a1 = −2·cos ω₀/A (stored with the minus, since DF-II subtracts it),
/// a2 = (1 − α)/A
/// ```
///
/// Two identical sections in cascade give a 4th-order response, so the band
/// splits stay far cleaner than the previous two one-pole stages
/// (−12 dB/oct): an 8 kHz hi-hat barely bleeds into "mid", and a slow
/// volume swell doesn't register as "bass". This mirrors the reference
/// (adamsardo/recordbox), which cascades two `Biquad::new("lp", f, 0.707,
/// fs)` sections per band split.
///
/// Each section is a Direct-Form-II biquad:
/// `y[n] = b0·x + b1·x[n-1] + b2·x[n-2] − a1·y[n-1] − a2·y[n-2]`
struct ButterworthLowpass4 {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    // Section 1 state (Direct-Form-II delays)
    z1x1: f32,
    z1x2: f32,
    z1y1: f32,
    z1y2: f32,
    // Section 2 state
    z2x1: f32,
    z2x2: f32,
    z2y1: f32,
    z2y2: f32,
}

impl ButterworthLowpass4 {
    fn new(cutoff_hz: f32, sample_rate: u32) -> Self {
        // 1/√2, Butterworth
        let q = std::f32::consts::FRAC_1_SQRT_2;
        let w0 = std::f32::consts::PI * 2.0 * cutoff_hz / sample_rate as f32;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);
        let a = 1.0 + alpha;
        Self {
            b0: 0.5 * (1.0 - cos_w0) / a,
            b1: (1.0 - cos_w0) / a,
            b2: 0.5 * (1.0 - cos_w0) / a,
            a1: -2.0 * cos_w0 / a,
            a2: (1.0 - alpha) / a,
            z1x1: 0.0,
            z1x2: 0.0,
            z1y1: 0.0,
            z1y2: 0.0,
            z2x1: 0.0,
            z2x2: 0.0,
            z2y1: 0.0,
            z2y2: 0.0,
        }
    }

    /// Push one sample through both sections; returns the 4th-order
    /// lowpass output.
    fn process(&mut self, x: f32) -> f32 {
        // Section 1 (Direct-Form-II)
        let y1 = self.b0 * x + self.b1 * self.z1x1 + self.b2 * self.z1x2
            - self.a1 * self.z1y1
            - self.a2 * self.z1y2;
        self.z1x2 = self.z1x1;
        self.z1x1 = x;
        self.z1y2 = self.z1y1;
        self.z1y1 = y1;
        // Section 2 (same coefficients, section 1 output as input)
        let y2 = self.b0 * y1 + self.b1 * self.z2x1 + self.b2 * self.z2x2
            - self.a1 * self.z2y1
            - self.a2 * self.z2y2;
        self.z2x2 = self.z2x1;
        self.z2x1 = y1;
        self.z2y2 = self.z2y1;
        self.z2y1 = y2;
        y2
    }
}

/// Band boundaries (Hz) for the 3-band colored waveform
const LOW_CUTOFF_HZ: f32 = 250.0;
const MID_CUTOFF_HZ: f32 = 4000.0;

/// Compute per-bucket low/mid/high band energies from mono audio.
///
/// Used for Rekordbox-style colored waveforms (Blue / RGB / 3-Band modes).
/// Runs two 4th-order Butterworth IIR lowpass filters over the audio:
/// - low band = lowpass(LOW_CUTOFF_HZ) — the steep 4th-order roll-off
///   keeps the band clean (a slow volume swell doesn't masquerade as
///   "bass energy")
/// - high band = x - lowpass(MID_CUTOFF_HZ)
/// - mid band = lowpass(MID_CUTOFF_HZ) - lowpass(LOW_CUTOFF_HZ)
///
/// Per bucket the RMS of each band signal is accumulated and finally
/// normalized against the single loudest bucket across all three bands
/// (0.0..=1.0), so relative band intensities are preserved.
/// O(n) time, negligible memory.
pub fn generate_band_energies(
    mono_audio: &[f32],
    sample_rate: u32,
    buckets: usize,
) -> AppResult<BandEnergies> {
    if mono_audio.is_empty() || buckets == 0 {
        return Ok(BandEnergies {
            buckets: 0,
            sample_rate,
            duration_secs: 0.0,
            data: Vec::new(),
        });
    }

    let total_frames = mono_audio.len();
    let frames_per_bucket = ((total_frames as f64 / buckets as f64).ceil() as usize).max(1);

    let mut lp_low = ButterworthLowpass4::new(LOW_CUTOFF_HZ, sample_rate);
    let mut lp_mid = ButterworthLowpass4::new(MID_CUTOFF_HZ, sample_rate);

    // Per-bucket sum-of-squares for each band
    let mut low_sq = 0.0f32;
    let mut mid_sq = 0.0f32;
    let mut high_sq = 0.0f32;
    let mut frames_in_bucket = 0usize;
    let mut data: Vec<f32> = Vec::with_capacity(buckets * 3);

    for &sample in mono_audio {
        let low = lp_low.process(sample);
        let mid_filtered = lp_mid.process(sample);
        let mid = mid_filtered - low;
        let high = sample - mid_filtered;

        low_sq += low * low;
        mid_sq += mid * mid;
        high_sq += high * high;
        frames_in_bucket += 1;

        if frames_in_bucket >= frames_per_bucket {
            let n = frames_in_bucket as f32;
            data.push(low_sq.sqrt() / n.sqrt());
            data.push(mid_sq.sqrt() / n.sqrt());
            data.push(high_sq.sqrt() / n.sqrt());
            low_sq = 0.0;
            mid_sq = 0.0;
            high_sq = 0.0;
            frames_in_bucket = 0;
        }
    }

    // Flush the last partial bucket
    if frames_in_bucket > 0 && data.len() < buckets * 3 {
        let n = frames_in_bucket as f32;
        data.push(low_sq.sqrt() / n.sqrt());
        data.push(mid_sq.sqrt() / n.sqrt());
        data.push(high_sq.sqrt() / n.sqrt());
    }

    // Zero-fill any remaining buckets
    while data.len() < buckets * 3 {
        data.push(0.0);
        data.push(0.0);
        data.push(0.0);
    }

    // Normalize all bands against the single loudest bucket (global scale),
    // preserving the relative intensity between bands (0.0..=1.0).
    let mut global_peak = 0.0f32;
    for b in 0..buckets {
        for band in 0..3 {
            let v = data.get(b * 3 + band).copied().unwrap_or(0.0);
            if v > global_peak {
                global_peak = v;
            }
        }
    }
    for b in 0..buckets {
        for band in 0..3 {
            let i = b * 3 + band;
            if global_peak > 0.0 {
                data[i] = (data[i] / global_peak).clamp(0.0, 1.0);
            } else {
                data[i] = 0.0;
            }
        }
    }

    let duration_secs = total_frames as f64 / sample_rate as f64;

    Ok(BandEnergies {
        buckets,
        sample_rate,
        duration_secs,
        data,
    })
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

    #[test]
    fn test_band_energies_empty() {
        let energies = generate_band_energies(&[], 48000, 100).unwrap();
        assert!(energies.is_empty());
        assert_eq!(energies.buckets, 0);
    }

    #[test]
    fn test_band_energies_shape_and_range() {
        // 5 seconds of a 50 Hz tone: nearly all energy in the low band.
        // The long duration keeps the band-split filter's startup transient
        // negligible compared to the steady-state buckets.
        let sample_rate: u32 = 48000;
        let frames = (sample_rate as usize) * 5;
        let mut audio = Vec::with_capacity(frames);
        for i in 0..frames {
            let t = i as f32 / sample_rate as f32;
            audio.push((2.0 * std::f32::consts::PI * 50.0 * t).sin() * 0.5);
        }

        let energies = generate_band_energies(&audio, sample_rate, 100).unwrap();
        assert_eq!(energies.buckets, 100);
        assert_eq!(energies.data.len(), 300);

        // All values must be in 0.0..=1.0
        for &v in &energies.data {
            assert!((0.0..=1.0).contains(&v), "out of range: {v}");
        }

        // A 50 Hz tone should be dominated by the low band
        let low_total: f32 = (0..100).map(|b| energies.low(b)).sum();
        let mid_total: f32 = (0..100).map(|b| energies.mid(b)).sum();
        let high_total: f32 = (0..100).map(|b| energies.high(b)).sum();
        assert!(
            low_total > mid_total,
            "low {low_total} should exceed mid {mid_total}"
        );
        assert!(
            low_total > high_total,
            "low {low_total} should exceed high {high_total}"
        );
        // Low band should be normalized to ~1.0 at peak buckets
        assert!(energies.low(50) > 0.8);
    }

    #[test]
    fn test_band_energies_high_tone() {
        // 8 kHz tone at 48 kHz: mostly in the high band
        let sample_rate: u32 = 48000;
        let frames = sample_rate as usize;
        let mut audio = Vec::with_capacity(frames);
        for i in 0..frames {
            let t = i as f32 / sample_rate as f32;
            audio.push((2.0 * std::f32::consts::PI * 8000.0 * t).sin() * 0.5);
        }

        let energies = generate_band_energies(&audio, sample_rate, 100).unwrap();
        let low_total: f32 = (0..100).map(|b| energies.low(b)).sum();
        let mid_total: f32 = (0..100).map(|b| energies.mid(b)).sum();
        let high_total: f32 = (0..100).map(|b| energies.high(b)).sum();
        assert!(
            high_total > low_total,
            "high {high_total} should exceed low {low_total}"
        );
        assert!(
            high_total > mid_total,
            "high {high_total} should exceed mid {mid_total}"
        );
    }

    #[test]
    fn test_waveform_config_buckets_for() {
        let cfg = WaveformConfig::default();
        assert_eq!(cfg.buckets_per_sec, 150.0);

        // 4-minute track → 4 * 60 * 150 = 36000 buckets
        let buckets = cfg.buckets_for(240.0);
        assert_eq!(buckets, 36000);

        // A 20-second preview → 3000 buckets
        assert_eq!(cfg.buckets_for(20.0), 3000);

        // Shorter than one bucket still gets the 8-bucket minimum
        assert_eq!(cfg.buckets_for(0.02), 8);

        // Garbage input clamps to zero rather than panicking
        assert_eq!(cfg.buckets_for(f64::NAN), 0);
        assert_eq!(cfg.buckets_for(-1.0), 0);

        // Very long recordings clamp so the JSON doesn't blow up
        assert_eq!(cfg.buckets_for(600.0), 40000);
    }

    #[test]
    fn test_band_energies_from_json_roundtrip() {
        let energies = BandEnergies {
            buckets: 2,
            sample_rate: 48000,
            duration_secs: 1.0,
            data: vec![0.5, 0.25, 0.75, 0.1, 0.2, 0.3],
        };
        let json = energies.to_json();
        let parsed = BandEnergies::from_json(&json).unwrap();
        assert_eq!(parsed.data, energies.data);

        // Empty string yields empty energies (legacy rows without the column data)
        let empty = BandEnergies::from_json("").unwrap();
        assert!(empty.is_empty());
    }
}
