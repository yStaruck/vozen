//! The whole voice path, the same for the live stream and for offline rendering:
//! noise suppression, gate, gain and limiter, with one fixed delay.
use crate::{
    chain::VoiceChain,
    denoise::{Denoiser, DELAY},
    effects::{Effect, Effects},
    focus::Focus,
    framer::{Framer, FRAME},
    gate::Gate,
    hush::Hush,
    leveler::Leveler,
    params::EngineParams,
    studio::Studio,
};

/// Fixed delay in samples (20 ms at 48 kHz). It does not change with bypass or settings.
pub const LATENCY: usize = FRAME + DELAY;

pub struct Pipeline {
    framer: Framer,
    denoiser: Denoiser,
    gate: Gate,
    focus: Focus,
    hush: Hush,
    voice: f32,
    studio: Studio,
    effects: Effects,
    leveler: Leveler,
    chain: VoiceChain,
}

impl Pipeline {
    pub fn new(sample_rate: f32, params: &EngineParams) -> Self {
        Self {
            framer: Framer::default(),
            denoiser: Denoiser::default(),
            gate: Gate::default(),
            focus: Focus::default(),
            hush: Hush::default(),
            voice: 0.0,
            studio: Studio::default(),
            effects: Effects::default(),
            leveler: Leveler::new(sample_rate),
            chain: VoiceChain::new(sample_rate, params),
        }
    }

    pub fn process(&mut self, block: &mut [f32], params: &EngineParams) {
        self.process_with(block, params, |_| {});
    }

    /// `mix` receives the treated voice right before the limiter and may add to it.
    pub fn process_with(
        &mut self,
        block: &mut [f32],
        params: &EngineParams,
        mix: impl FnOnce(&mut [f32]),
    ) {
        // A broken WAV or virtual device can send NaN, infinity or huge values, which make
        // the FFT inside RNNoise hit undefined behavior. 8.0 is 18 dB above full scale.
        for x in block.iter_mut() {
            *x = if x.is_finite() {
                x.clamp(-8.0, 8.0)
            } else {
                0.0
            };
        }
        let (strength, threshold) = if params.bypass() {
            (0.0, None)
        } else {
            (params.noise(), params.gate_db())
        };
        let (denoiser, gate, focus) = (&mut self.denoiser, &mut self.gate, &mut self.focus);
        let hush = &mut self.hush;
        let mut voice: Option<f32> = None;
        self.framer.process(block, |frame| {
            let ahead = denoiser.process(frame, strength);
            // Focus listens before the gate, so calibration hears the voice untouched.
            focus.process(frame, denoiser.pending(), ahead, params);
            gate.process(frame, denoiser.pending(), ahead, threshold);
            hush.process(frame, denoiser.pending(), ahead, strength);
            voice = Some(voice.unwrap_or(0.0).max(ahead));
        });
        self.voice = voice.unwrap_or(self.voice);
        self.studio.process(block, params);
        let effect = if params.bypass() {
            Effect::None
        } else {
            params.effect()
        };
        self.effects.process(block, effect, params.intensity());
        params.publish_effect_delay(self.effects.delay());
        // Someone far away, already turned down by the focus, must not be brought back up.
        let mine = self.voice > 0.6 && params.focus_db() > -3.0;
        self.leveler
            .process(block, mine, params.auto_level() && !params.bypass());
        self.chain.process_with(block, params, mix);
    }

    /// Highest voice probability (0 to 1) among the frames that ended in the last block.
    pub fn voice(&self) -> f32 {
        self.voice
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_samples_do_not_reach_the_denoiser() {
        for bad in [f32::NAN, f32::INFINITY, -f32::INFINITY, 1e38, f32::MAX] {
            let p = EngineParams::new();
            let mut voice = Pipeline::new(48000.0, &p);
            let mut x = vec![bad; 4800];
            voice.process(&mut x, &p);
            assert!(x.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "{bad}");
        }
    }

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
    fn word_onset_survives_the_gate() {
        // Low room noise and a word that rises in 20 ms, at every position inside a frame.
        for noise in [0.0, 1.0] {
            for shift in (0..FRAME).step_by(60) {
                let at = 48000 + shift;
                let hiss = crate::testsig::noise(0.001, 72000, 3);
                let word: Vec<f32> = crate::testsig::vowel(72000, at, 960)
                    .iter()
                    .zip(&hiss)
                    .map(|(a, b)| a + b)
                    .collect();
                let run = |gate: Option<f32>| {
                    let p = EngineParams::new();
                    p.set_noise(noise);
                    p.set_gate_db(gate);
                    let mut y = word.clone();
                    let mut voice = Pipeline::new(48000.0, &p);
                    y.chunks_mut(256).for_each(|b| voice.process(b, &p));
                    y
                };
                let (free, gated) = (run(None), run(Some(-50.0)));
                let energy = |x: &[f32]| x.iter().map(|v| v * v).sum::<f32>();
                // The gate was closed before the word.
                let before = LATENCY + 40000..LATENCY + 47000;
                assert_eq!(energy(&gated[before]), 0.0);
                let first = LATENCY + at..LATENCY + at + 960;
                let loss = 10.0 * (energy(&free[first.clone()]) / energy(&gated[first])).log10();
                assert!(loss < 0.2, "noise {noise} shift {shift}: perdeu {loss} dB");
            }
        }
    }

    #[test]
    fn voice_meter_separates_speech_from_noise() {
        let p = EngineParams::new();
        let average = |x: &mut [f32]| {
            let mut pipe = Pipeline::new(48000.0, &p);
            let all: Vec<f32> = x
                .chunks_mut(480)
                .map(|b| {
                    pipe.process(b, &p);
                    pipe.voice()
                })
                .collect();
            all[50..].iter().sum::<f32>() / (all.len() - 50) as f32
        };
        let speech = average(&mut crate::testsig::vowel(96000, 0, 1));
        // Fan-like noise. Loud white noise is the weak spot: at -25 dBFS it averages 0.38.
        let mut low = 0.0;
        let mut fan = crate::testsig::noise(0.3, 96000, 5);
        for x in &mut fan {
            low += 0.0385 * (*x - low);
            *x = low;
        }
        let noise = average(&mut fan);
        assert!(speech > 0.7 && noise < 0.3, "fala {speech}, ruído {noise}");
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
