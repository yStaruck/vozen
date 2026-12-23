//! The whole voice path, the same for the live stream and for offline rendering:
//! noise suppression, gain and limiter, with one fixed delay.
use crate::{
    chain::VoiceChain,
    denoise::{Denoiser, DELAY},
    framer::{Framer, FRAME},
    params::EngineParams,
};

/// Fixed delay in samples (20 ms at 48 kHz). It does not change with bypass or settings.
pub const LATENCY: usize = FRAME + DELAY;

pub struct Pipeline {
    framer: Framer,
    denoiser: Denoiser,
    chain: VoiceChain,
}

impl Pipeline {
    pub fn new(sample_rate: f32, params: &EngineParams) -> Self {
        Self {
            framer: Framer::default(),
            denoiser: Denoiser::default(),
            chain: VoiceChain::new(sample_rate, params),
        }
    }

    pub fn process(&mut self, block: &mut [f32], params: &EngineParams) {
        let strength = if params.bypass() { 0.0 } else { params.noise() };
        let denoiser = &mut self.denoiser;
        self.framer
            .process(block, |frame| denoiser.process(frame, strength));
        self.chain.process(block, params);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_is_fixed_for_any_block_size() {
        for size in [1, 100, 480, 1000] {
            let p = EngineParams::new();
            let mut voice = Pipeline::new(48000.0, &p);
            let mut x = vec![0.0; 3000];
            x[0] = 0.5;
            for block in x.chunks_mut(size) {
                voice.process(block, &p);
            }
            assert_eq!(x.iter().position(|v| *v != 0.0), Some(960));
        }
    }

    #[test]
    fn toggling_noise_and_bypass_never_clicks() {
        let p = EngineParams::new();
        let mut voice = Pipeline::new(48000.0, &p);
        let mut x = crate::testsig::sine(200.0, 0.3, 48000.0, 48000);
        for (i, block) in x.chunks_mut(256).enumerate() {
            p.set_noise(if i / 20 % 2 == 0 { 1.0 } else { 0.0 });
            p.set_bypass(i / 50 % 2 == 1);
            voice.process(block, &p);
        }
        // A 200 Hz tone at 0.3 moves at most 0.008 per sample.
        let jump = x[2000..]
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max);
        assert!(jump < 0.02, "salto de {jump}");
    }
}
