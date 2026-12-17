//! In-place iterative radix-2 FFT over f32, with a Hann window helper.
//!
//! Public-domain Cooley-Tukey algorithm — no external source used.
//! Sizes must be powers of two; analysis uses 2048.

/// Compute a Hann window of `n` samples: 0.5 * (1 - cos(2*pi*i/(n-1)))
pub fn hann_window(n: usize) -> Vec<f32> {
    let denom = (n.saturating_sub(1)) as f32;
    (0..n)
        .map(|i| {
            if denom <= 0.0 {
                0.5
            } else {
                let x = i as f32 / denom;
                0.5 - 0.5 * (std::f32::consts::TAU * x).cos()
            }
        })
        .collect()
}

/// In-place iterative radix-2 FFT.
///
/// `data` holds N complex points packed interleaved as
/// `[re0, im0, re1, im1, ...]` with data.len() == 2 * N. On exit it holds the
/// forward transform in the same packing. N must be a power of two.
pub fn fft(data: &mut [f32]) {
    let n = data.len() / 2;
    debug_assert!(
        n.is_power_of_two(),
        "FFT size must be a power of two (complex points)"
    );
    if n < 2 {
        return;
    }

    // Bit-reversal permutation
    let log_n = n.trailing_zeros();
    for i in 1..n {
        let rev = i.reverse_bits() >> (usize::BITS - log_n);
        if i < rev {
            data.swap(2 * i, 2 * rev);
            data.swap(2 * i + 1, 2 * rev + 1);
        }
    }

    // Butterfly passes of size 2, 4, 8, ..., n
    let mut len = 2usize;
    while len <= n {
        let half = len / 2;
        let angle_step = -std::f32::consts::TAU / len as f32;
        let c = angle_step.cos();
        let s = angle_step.sin();
        let mut w_re = 1.0f32;
        let mut w_im = 0.0f32;
        // Precompute twiddle factors for this pass
        let mut twiddles = Vec::with_capacity(half);
        for _ in 0..half {
            twiddles.push((w_re, w_im));
            let new_re = w_re * c - w_im * s;
            w_im = w_re * s + w_im * c;
            w_re = new_re;
        }

        for start in (0..n).step_by(len) {
            for (k, &(wr, wi)) in twiddles.iter().enumerate() {
                let idx = start + k;
                let idx2 = start + k + half;
                let re = data[2 * idx2] * wr - data[2 * idx2 + 1] * wi;
                let im = data[2 * idx2] * wi + data[2 * idx2 + 1] * wr;
                data[2 * idx2] = data[2 * idx] - re;
                data[2 * idx2 + 1] = data[2 * idx + 1] - im;
                data[2 * idx] += re;
                data[2 * idx + 1] += im;
            }
        }
        len *= 2;
    }
}

/// Inverse FFT: conjugate, forward FFT, conjugate, divide by N.
///
/// Packing is the same as [`fft`] (interleaved real/imag, N = data.len() / 2
/// complex points).
pub fn fft_inverse(data: &mut [f32]) {
    let n = data.len() / 2;
    if n < 2 {
        return;
    }
    // Conjugate imaginary part
    for i in 0..n {
        data[2 * i + 1] = -data[2 * i + 1];
    }
    fft(data);
    let scale = 1.0 / n as f32;
    for i in 0..n {
        data[2 * i] *= scale;
        data[2 * i + 1] *= scale;
    }
    for i in 0..n {
        data[2 * i + 1] = -data[2 * i + 1];
    }
}

/// FFT of a real signal of length N into N interleaved real/imag bins.
///
/// Packs N real samples (padded/truncated to N) into complex slots
/// (imaginary part zero) and runs [`fft`]. Returns the 2 * N length output.
pub fn fft_real(signal: &[f32], n: usize) -> Vec<f32> {
    let mut data = vec![0.0f32; n * 2];
    let take = n.min(signal.len());
    for i in 0..take {
        data[2 * i] = signal[i];
    }
    fft(&mut data);
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sine wave of frequency k cycles over the window must produce
    /// a single peak at bin k with amplitude n/2.
    #[test]
    fn sine_peak_at_expected_bin() {
        let n = 2048usize;
        let cycles = 7usize;
        let signal: Vec<f32> = (0..n)
            .map(|i| (std::f32::consts::TAU * cycles as f32 * i as f32 / n as f32).sin())
            .collect();

        let out = fft_real(&signal, n);
        let mag: Vec<f32> = (0..n)
            .map(|k| (out[2 * k] * out[2 * k] + out[2 * k + 1] * out[2 * k + 1]).sqrt())
            .collect();

        let peak = (0..n)
            .reduce(|a, b| if mag[b] > mag[a] { b } else { a })
            .unwrap();
        assert_eq!(peak, cycles, "peak at bin {peak}");
        assert!(
            (mag[peak] - n as f32 / 2.0).abs() < 1.0,
            "amplitude {}",
            mag[peak]
        );
        // All other bins should be tiny relative to the peak. A real sinusoid
        // also produces a conjugate bin at n - cycles with equal magnitude, so
        // exclude both the positive and negative-frequency bins.
        let others: Vec<f32> = (0..n)
            .filter(|&k| k != cycles && k != n - cycles)
            .map(|k| mag[k])
            .collect();
        let max_other = others.iter().fold(0.0f32, |m, &v| v.max(m));
        assert!(max_other < 1e-3 * mag[peak], "max_other {max_other}");
    }

    #[test]
    fn round_trip() {
        let n = 64usize;
        let signal: Vec<f32> = (0..n).map(|i| (i as f32) * 0.01).collect();
        let mut spec = fft_real(&signal, n);
        fft_inverse(&mut spec);
        for (i, (a, b)) in signal.iter().zip(spec.chunks(2)).enumerate() {
            let _ = i;
            assert!((a - b[0]).abs() < 1e-3, "sample {i}");
        }
    }

    #[test]
    fn hann_window_edges_and_peak() {
        let w = hann_window(1024);
        assert!((w[0] - 0.0).abs() < 1e-6);
        assert!((w[512] - 1.0).abs() < 1e-4);
        assert!((w[1023] - 0.0).abs() < 1e-6);
    }
}
