//! Noise suppression with RNNoise (`nnnoiseless`), mixed with an aligned dry signal.
use crate::framer::FRAME;
use nnnoiseless::DenoiseState;

/// Samples of delay inside RNNoise itself. The dry path waits the same amount.
pub const DELAY: usize = FRAME;
/// RNNoise works in the 16-bit range, stored as `f32`.
const SCALE: f32 = 32768.0;

pub struct Denoiser {
    state: Box<DenoiseState<'static>>,
    dry: [f32; FRAME],
    wet: [f32; FRAME],
    strength: f32,
}

impl Default for Denoiser {
    fn default() -> Self {
        Self {
            state: DenoiseState::new(),
            dry: [0.0; FRAME],
            wet: [0.0; FRAME],
            strength: 0.0,
        }
    }
}

impl Denoiser {
    /// The input frame that comes out on the next call.
    pub fn pending(&self) -> &[f32; FRAME] {
        &self.dry
    }

    /// Clean one frame. `target` goes from 0 (only the delayed input) to 1 and is reached
    /// with a ramp across the frame, so changing it never clicks.
    ///
    /// Returns the probability (0 to 1) that the frame just received has speech, which is
    /// one frame ahead of what comes out. The network runs at any strength: the voice
    /// detection needs it, and its memory is ready when the suppression is turned on.
    pub fn process(&mut self, frame: &mut [f32; FRAME], target: f32) -> f32 {
        // One invalid sample would stay in the network memory forever.
        for x in frame.iter_mut().filter(|x| !x.is_finite()) {
            *x = 0.0;
        }
        std::mem::swap(frame, &mut self.dry);
        // From here on `frame` is the previous input and `self.dry` the current one.
        let mut input = [0.0; FRAME];
        for (y, x) in input.iter_mut().zip(&self.dry) {
            *y = x * SCALE;
        }
        let voice = self.state.process_frame(&mut self.wet, &input);
        let step = (target - self.strength) / FRAME as f32;
        for (x, wet) in frame.iter_mut().zip(&self.wet) {
            self.strength += step;
            *x += (wet / SCALE - *x) * self.strength;
        }
        self.strength = target;
        voice
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testsig;

    fn run(signal: &[f32], strength: f32) -> Vec<f32> {
        let mut d = Denoiser::default();
        let mut out = signal.to_vec();
        for f in out.as_chunks_mut::<FRAME>().0 {
            d.process(f, strength);
        }
        out
    }
    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn zero_strength_is_the_delayed_input() {
        let x: Vec<f32> = (0..FRAME * 5).map(|i| (i as f32 * 0.01).sin()).collect();
        let y = run(&x, 0.0);
        assert_eq!(y[..DELAY], [0.0; DELAY]);
        assert_eq!(y[DELAY..], x[..x.len() - DELAY]);
    }

    #[test]
    fn room_noise_drops_at_least_twenty_db() {
        // Fan-like noise: white noise through a 300 Hz low-pass. RNNoise is much weaker
        // against loud pure white noise (measured: about 3 dB at -25 dBFS, 11 dB at -34 dBFS).
        let mut low = 0.0;
        let x: Vec<f32> = testsig::noise(0.3, FRAME * 300, 7)
            .iter()
            .map(|v| {
                low += 0.0385 * (v - low);
                low
            })
            .collect();
        let y = run(&x, 1.0);
        let tail = FRAME * 200..;
        let drop = 20.0 * (rms(&x[tail.clone()]) / rms(&y[tail]).max(1e-9)).log10();
        assert!(drop >= 20.0, "só {drop:.1} dB");
    }

    #[test]
    fn network_delay_matches_the_dry_path() {
        // A voiced-like pulse train: find the lag with the best match between input and output.
        let x: Vec<f32> = (0..FRAME * 200)
            .map(|i| {
                let t = i as f32 / 48000.0;
                let voice: f32 = (1..12)
                    .map(|h| (std::f32::consts::TAU * 140.0 * h as f32 * t).sin() / h as f32)
                    .sum();
                0.15 * voice * (0.6 + 0.4 * (std::f32::consts::TAU * 3.0 * t).sin())
            })
            .collect();
        let y = run(&x, 1.0);
        let win = FRAME * 100..FRAME * 180;
        let score = |lag: usize| -> f32 { win.clone().map(|i| y[i] * x[i - lag]).sum::<f32>() };
        let best = (DELAY - 160..=DELAY + 160)
            .max_by(|a, b| score(*a).total_cmp(&score(*b)))
            .unwrap();
        // The high-pass inside RNNoise shifts the phase by a sample or two.
        assert!(best.abs_diff(DELAY) <= 2, "atraso medido: {best}");
    }

    #[test]
    fn invalid_samples_do_not_poison_the_state() {
        let mut d = Denoiser::default();
        d.process(&mut [f32::NAN; FRAME], 1.0);
        d.process(&mut [f32::INFINITY; FRAME], 1.0);
        for _ in 0..50 {
            let mut f = [0.1; FRAME];
            d.process(&mut f, 1.0);
            assert!(f.iter().all(|x| x.is_finite()));
        }
    }
}
