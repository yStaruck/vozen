//! Peak limiter for a mono stream. No lookahead or allocation.
use crate::dsp::db_to_linear;

pub struct Limiter {
    ceiling: f32,
    release: f32,
    gain: f32,
}

impl Limiter {
    /// Instant attack. Release time is the exponential time constant.
    /// The safety ceiling stays active even at a requested 0 dBFS.
    pub fn new(ceiling_db: f32, release_ms: f32, sample_rate: f32) -> Self {
        let ceiling_db = if ceiling_db.is_finite() {
            ceiling_db.clamp(-12.0, -0.1)
        } else {
            -1.0
        };
        let samples = release_ms * 0.001 * sample_rate;
        let samples = if samples.is_finite() && samples > 0.0 {
            samples.max(1.0)
        } else {
            1.0
        };
        Self {
            ceiling: db_to_linear(ceiling_db),
            release: -(-1.0 / samples).exp_m1(),
            gain: 1.0,
        }
    }

    pub fn set_ceiling_db(&mut self, db: f32) {
        if db.is_finite() {
            self.ceiling = db_to_linear(db.clamp(-12.0, -0.1));
        }
    }

    pub fn process(&mut self, block: &mut [f32]) {
        for sample in block {
            if !sample.is_finite() {
                *sample = 0.0;
            }
            let peak = sample.abs();
            self.gain += (1.0 - self.gain) * self.release;
            if peak * self.gain > self.ceiling {
                self.gain = self.ceiling / peak;
            }
            *sample = (*sample * self.gain).clamp(-self.ceiling, self.ceiling);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testsig::sine;

    #[test]
    fn boosted_sine_respects_both_polarities_across_blocks() {
        let mut signal = sine(1000.0, db_to_linear(12.0), 48000.0, 4800);
        let mut limiter = Limiter::new(-1.0, 50.0, 48000.0);
        for block in signal.chunks_mut(127) {
            limiter.process(block);
        }
        let ceiling = db_to_linear(-1.0);
        assert!(signal.iter().all(|x| x.abs() <= ceiling));
        assert!(signal[12] > ceiling - 1e-5 && signal[36] < -ceiling + 1e-5);
    }

    #[test]
    fn recovers_smoothly_after_peak() {
        let mut limiter = Limiter::new(0.0, 50.0, 48000.0);
        let mut signal = [0.25, 2.0, 0.25, f32::NAN, f32::INFINITY];
        limiter.process(&mut signal);
        assert_eq!(signal[0], 0.25);
        assert_eq!(signal[1], db_to_linear(-0.1));
        assert!(signal[2] > 0.12 && signal[2] < 0.13);
        assert_eq!(&signal[3..], &[0.0, 0.0]);
        let mut tail = [0.25; 2400];
        limiter.process(&mut tail);
        assert!(tail.windows(2).all(|pair| pair[0] <= pair[1]));
        assert!((tail[2399] - 0.204).abs() < 0.001);
    }
}
