//! VoiceChain v1: gain ramp followed by peak limiting.
use crate::{dsp::GainSmoother, limiter::Limiter, params::EngineParams};

pub struct VoiceChain {
    gain: GainSmoother,
    target_db: f32,
    limiter: Limiter,
    ceiling_db: f32,
}

impl VoiceChain {
    pub fn new(sample_rate: f32, params: &EngineParams) -> Self {
        let target_db = params.gain_db();
        let ceiling_db = params.ceiling_db();
        Self {
            gain: GainSmoother::new(target_db, 10.0, sample_rate),
            target_db,
            limiter: Limiter::new(ceiling_db, 50.0, sample_rate),
            ceiling_db,
        }
    }

    pub fn process(&mut self, block: &mut [f32], params: &EngineParams) {
        self.process_with(block, params, |_| {});
    }

    /// `mix` runs between the gain and the limiter: what it adds is limited with the voice.
    pub fn process_with(
        &mut self,
        block: &mut [f32],
        params: &EngineParams,
        mix: impl FnOnce(&mut [f32]),
    ) {
        let bypass = params.bypass();
        let db = if bypass { 0.0 } else { params.gain_db() };
        if db != self.target_db {
            self.gain.set_target_db(db);
            self.target_db = db;
        }
        let ceiling = if bypass { -0.1 } else { params.ceiling_db() };
        if ceiling != self.ceiling_db {
            self.limiter.set_ceiling_db(ceiling);
            self.ceiling_db = ceiling;
        }
        self.gain.process(block);
        mix(block);
        self.limiter.process(block);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::db_to_linear;

    #[test]
    fn steady_target_does_not_restart_ramp() {
        let p = EngineParams::new();
        let mut chain = VoiceChain::new(48000.0, &p);
        p.set_gain_db(6.0);
        for _ in 0..10 {
            chain.process(&mut [0.1; 48], &p);
        }
        assert_eq!(chain.gain.current(), db_to_linear(6.0));
        p.set_ceiling_db(-6.0);
        let mut samples = [0.6, -0.6];
        chain.process(&mut samples, &p);
        assert!(samples.iter().all(|s| s.abs() <= db_to_linear(-6.0)));
        p.set_bypass(true);
        let mut loud = [2.0; 480];
        chain.process(&mut loud, &p);
        assert_eq!(chain.gain.current(), 1.0);
        assert!(loud.iter().all(|s| s.abs() <= db_to_linear(-0.1)));
    }
}
