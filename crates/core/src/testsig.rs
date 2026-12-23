//! Synthetic test signals and a Goertzel level probe.
//!
//! Used by tests to check DSP blocks without audio devices: generate a known
//! signal, process it, then measure the level at one frequency in dBFS.

use std::f64::consts::TAU;

/// Sine wave of `freq` Hz with peak amplitude `amp`, `n` samples long.
pub fn sine(freq: f32, amp: f32, sample_rate: f32, n: usize) -> Vec<f32> {
    let w = TAU * f64::from(freq) / f64::from(sample_rate);
    (0..n)
        .map(|i| (f64::from(amp) * (w * i as f64).sin()) as f32)
        .collect()
}

/// Deterministic white noise in `[-amp, amp]` (xorshift32, same seed gives the same signal).
pub fn noise(amp: f32, n: usize, seed: u32) -> Vec<f32> {
    let mut state = seed.max(1); // xorshift must not start at zero
    (0..n)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let unit = state as f32 / u32::MAX as f32; // 0..=1
            amp * (unit * 2.0 - 1.0)
        })
        .collect()
}

/// Zeros, then `amp` from sample `at` onward.
/// Vowel-like tone: harmonics of 140 Hz with the strongest one near -20 dBFS and a slow
/// rise of `rise` samples, starting at sample `at`.
pub fn vowel(n: usize, at: usize, rise: usize) -> Vec<f32> {
    (0..n)
        .map(|i| {
            let k = i.saturating_sub(at) as f32;
            let t = k / 48000.0;
            let tone: f32 = (1..12)
                .map(|h| (std::f32::consts::TAU * 140.0 * h as f32 * t).sin() / h as f32)
                .sum();
            0.15 * tone * (k / rise.max(1) as f32).min(1.0)
        })
        .collect()
}

pub fn step(n: usize, at: usize, amp: f32) -> Vec<f32> {
    (0..n).map(|i| if i >= at { amp } else { 0.0 }).collect()
}

/// A single sample of `amp` at position `at`, zeros elsewhere.
pub fn impulse(n: usize, at: usize, amp: f32) -> Vec<f32> {
    let mut v = vec![0.0; n];
    if let Some(s) = v.get_mut(at) {
        *s = amp;
    }
    v
}

/// Level of the `freq` Hz component, in dBFS (a full-scale sine reads 0 dB).
///
/// Most accurate when the signal holds a whole number of cycles of `freq`.
pub fn goertzel_db(signal: &[f32], freq: f32, sample_rate: f32) -> f32 {
    if signal.is_empty() {
        return -180.0;
    }
    let coeff = 2.0 * (TAU * f64::from(freq) / f64::from(sample_rate)).cos();
    let (mut s1, mut s2) = (0.0_f64, 0.0_f64);
    for &x in signal {
        let s0 = f64::from(x) + coeff * s1 - s2;
        s2 = s1;
        s1 = s0;
    }
    let power = (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0);
    let amplitude = 2.0 * power.sqrt() / signal.len() as f64;
    (20.0 * amplitude.max(1e-9).log10()) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::biquad::Biquad;

    const SR: f32 = 48_000.0;
    const N: usize = 4_800; // 100 ms: whole cycles for 30 Hz, 1 kHz and 2 kHz

    #[test]
    fn goertzel_reads_sine_level() {
        let s = sine(1_000.0, 0.5, SR, N);
        let db = goertzel_db(&s, 1_000.0, SR);
        assert!((db + 6.02).abs() < 0.05, "got {db} dB");
    }

    #[test]
    fn goertzel_ignores_other_frequencies() {
        let s = sine(1_000.0, 1.0, SR, N);
        assert!(goertzel_db(&s, 2_000.0, SR) < -60.0);
    }

    #[test]
    fn noise_is_deterministic_and_bounded() {
        let a = noise(0.3, 10_000, 42);
        assert_eq!(a, noise(0.3, 10_000, 42));
        assert_ne!(a, noise(0.3, 10_000, 7));
        assert!(a.iter().all(|x| x.abs() <= 0.3));
        let mean = a.iter().sum::<f32>() / a.len() as f32;
        assert!(mean.abs() < 0.01, "mean {mean}");
    }

    #[test]
    fn step_and_impulse_shapes() {
        assert_eq!(step(5, 2, 0.5), [0.0, 0.0, 0.5, 0.5, 0.5]);
        assert_eq!(impulse(4, 1, 1.0), [0.0, 1.0, 0.0, 0.0]);
        assert_eq!(impulse(2, 9, 1.0), [0.0, 0.0]); // out of range: stays silent
    }

    #[test]
    fn high_pass_cuts_rumble_and_keeps_voice() {
        // 100 Hz high-pass: 30 Hz hum must drop, 1 kHz voice must pass.
        let mut hum = sine(30.0, 0.5, SR, N * 4);
        let mut voice = sine(1_000.0, 0.5, SR, N * 4);
        Biquad::high_pass(100.0, 0.707, SR).process(&mut hum);
        Biquad::high_pass(100.0, 0.707, SR).process(&mut voice);
        // Skip the first 100 ms so the filter has settled.
        let hum_db = goertzel_db(&hum[N..], 30.0, SR);
        let voice_db = goertzel_db(&voice[N..], 1_000.0, SR);
        assert!(hum_db < -6.02 - 18.0, "hum {hum_db} dB");
        assert!((voice_db + 6.02).abs() < 0.3, "voice {voice_db} dB");
    }
}
