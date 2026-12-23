//! Biquad filters (RBJ "Audio EQ Cookbook" formulas).
//! Real-time safe: no allocation, no locks.

use std::f32::consts::PI;

/// A second-order IIR filter (Direct Form I).
#[derive(Debug, Clone, Copy)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Biquad {
    /// Build from raw coefficients; `a0` is used to normalize.
    fn from_coefs(b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) -> Self {
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    /// High-pass filter: removes rumble, hum and DC below `freq` Hz.
    /// `q` of 0.707 gives a flat (Butterworth) response.
    pub fn high_pass(freq: f32, q: f32, sample_rate: f32) -> Self {
        let w0 = 2.0 * PI * freq / sample_rate;
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2.0 * q.max(0.01));
        Self::from_coefs(
            (1.0 + cos) / 2.0,
            -(1.0 + cos),
            (1.0 + cos) / 2.0,
            1.0 + alpha,
            -2.0 * cos,
            1.0 - alpha,
        )
    }

    /// Process one sample.
    pub fn low_pass(freq: f32, q: f32, sample_rate: f32) -> Self {
        let w0 = 2.0 * PI * freq / sample_rate;
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2.0 * q.max(0.01));
        Self::from_coefs(
            (1.0 - cos) / 2.0,
            1.0 - cos,
            (1.0 - cos) / 2.0,
            1.0 + alpha,
            -2.0 * cos,
            1.0 - alpha,
        )
    }

    /// Bell boost or cut of `db` around `freq` (Audio EQ Cookbook).
    pub fn peaking(freq: f32, q: f32, db: f32, sample_rate: f32) -> Self {
        let a = 10f32.powf(db / 40.0);
        let (sin, cos) = (2.0 * PI * freq / sample_rate).sin_cos();
        let alpha = sin / (2.0 * q.max(0.01));
        Self::from_coefs(
            1.0 + alpha * a,
            -2.0 * cos,
            1.0 - alpha * a,
            1.0 + alpha / a,
            -2.0 * cos,
            1.0 - alpha / a,
        )
    }

    pub fn low_shelf(freq: f32, db: f32, sample_rate: f32) -> Self {
        let a = 10f32.powf(db / 40.0);
        let (sin, cos) = (2.0 * PI * freq / sample_rate).sin_cos();
        let k = 2.0 * a.sqrt() * sin * std::f32::consts::FRAC_1_SQRT_2;
        Self::from_coefs(
            a * ((a + 1.0) - (a - 1.0) * cos + k),
            2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
            a * ((a + 1.0) - (a - 1.0) * cos - k),
            (a + 1.0) + (a - 1.0) * cos + k,
            -2.0 * ((a - 1.0) + (a + 1.0) * cos),
            (a + 1.0) + (a - 1.0) * cos - k,
        )
    }

    pub fn high_shelf(freq: f32, db: f32, sample_rate: f32) -> Self {
        let a = 10f32.powf(db / 40.0);
        let (sin, cos) = (2.0 * PI * freq / sample_rate).sin_cos();
        let k = 2.0 * a.sqrt() * sin * std::f32::consts::FRAC_1_SQRT_2;
        Self::from_coefs(
            a * ((a + 1.0) + (a - 1.0) * cos + k),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
            a * ((a + 1.0) + (a - 1.0) * cos - k),
            (a + 1.0) - (a - 1.0) * cos + k,
            2.0 * ((a - 1.0) - (a + 1.0) * cos),
            (a + 1.0) - (a - 1.0) * cos - k,
        )
    }

    /// Take the coefficients of `other` and keep the running state.
    pub fn retune(&mut self, other: Self) {
        (self.b0, self.b1, self.b2) = (other.b0, other.b1, other.b2);
        (self.a1, self.a2) = (other.a1, other.a2);
    }

    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }

    /// Process a block in place.
    pub fn process(&mut self, block: &mut [f32]) {
        for s in block.iter_mut() {
            *s = self.tick(*s);
        }
    }

    /// Clear the filter memory (use after a gap or device change).
    pub fn reset(&mut self) {
        self.x1 = 0.0;
        self.x2 = 0.0;
        self.y1 = 0.0;
        self.y2 = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// Peak amplitude of a sine after the filter settles.
    fn sine_peak_after(filter: &mut Biquad, freq: f32) -> f32 {
        let n = (SR as usize) / 2; // 0.5 s
        let mut peak = 0.0_f32;
        for i in 0..n {
            let x = (2.0 * PI * freq * i as f32 / SR).sin();
            let y = filter.tick(x);
            if i > n / 2 {
                peak = peak.max(y.abs());
            }
        }
        peak
    }

    #[test]
    fn high_pass_removes_dc() {
        let mut hp = Biquad::high_pass(80.0, 0.707, SR);
        let mut block = vec![1.0_f32; SR as usize];
        hp.process(&mut block);
        assert!(block.last().unwrap().abs() < 1e-3);
    }

    #[test]
    fn high_pass_keeps_voice_band() {
        let mut hp = Biquad::high_pass(80.0, 0.707, SR);
        let peak = sine_peak_after(&mut hp, 1_000.0);
        assert!(peak > 0.98, "1 kHz peak {peak}");
    }

    #[test]
    fn high_pass_cuts_hum() {
        let mut hp = Biquad::high_pass(120.0, 0.707, SR);
        let peak = sine_peak_after(&mut hp, 30.0);
        assert!(peak < 0.1, "30 Hz peak {peak}");
    }

    #[test]
    fn reset_clears_state() {
        let mut hp = Biquad::high_pass(80.0, 0.707, SR);
        hp.tick(1.0);
        hp.reset();
        assert_eq!(hp.tick(0.0), 0.0);
    }
}
