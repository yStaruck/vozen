//! Studio touch-up: low cut, three tone controls, "s" tamer and compressor.
//! Every part is skipped while neutral, so the default path does not touch the samples.
use crate::{biquad::Biquad, dsp::db_to_linear, params::EngineParams};

const SR: f32 = 48_000.0;
/// Samples between coefficient updates and the largest tone change in one of them.
const STEP: usize = 64;
const SLEW_DB: f32 = 0.25;

struct Band {
    db: f32,
    filter: Biquad,
    make: fn(f32) -> Biquad,
}

impl Band {
    fn new(make: fn(f32) -> Biquad) -> Self {
        Self {
            db: 0.0,
            filter: make(0.0),
            make,
        }
    }

    fn process(&mut self, block: &mut [f32], target: f32) {
        self.glide(block, target, SLEW_DB);
    }

    fn glide(&mut self, block: &mut [f32], target: f32, slew: f32) {
        if self.db == 0.0 && target == 0.0 {
            return;
        }
        for chunk in block.chunks_mut(STEP) {
            if self.db != target {
                self.db += (target - self.db).clamp(-slew, slew);
                self.filter.retune((self.make)(self.db));
            }
            self.filter.process(chunk);
        }
        if self.db == 0.0 {
            self.filter.reset();
        }
    }
}

pub struct Studio {
    low_cut: Biquad,
    cut_mix: f32,
    bands: [Band; 3],
    sibilance: Biquad,
    /// High shelf that only dips while an "s" sounds.
    shelf: Band,
    comp: f32,
    comp_env: f32,
}

impl Default for Studio {
    fn default() -> Self {
        Self {
            low_cut: Biquad::high_pass(90.0, 0.707, SR),
            cut_mix: 0.0,
            bands: [
                Band::new(|db| Biquad::low_shelf(180.0, db, SR)),
                Band::new(|db| Biquad::peaking(3_500.0, 0.9, db, SR)),
                Band::new(|db| Biquad::high_shelf(8_000.0, db, SR)),
            ],
            sibilance: Biquad::high_pass(5_500.0, 0.707, SR),
            shelf: Band::new(|db| Biquad::high_shelf(5_500.0, db, SR)),
            comp: 0.0,
            comp_env: 0.0,
        }
    }
}

fn follow(env: f32, x: f32, attack: f32, release: f32) -> f32 {
    let k = if x > env { attack } else { release };
    env + (x - env) * k
}

impl Studio {
    pub fn process(&mut self, block: &mut [f32], params: &EngineParams) {
        let on = !params.bypass();
        let pick = |v: f32| if on { v } else { 0.0 };

        let cut = if on && params.low_cut() { 1.0 } else { 0.0 };
        if cut > 0.0 || self.cut_mix > 0.0 {
            for x in block.iter_mut() {
                self.cut_mix += (cut - self.cut_mix).clamp(-1.0 / 960.0, 1.0 / 960.0);
                let y = self.low_cut.tick(*x);
                *x += (y - *x) * self.cut_mix;
            }
        }

        let tone = params.tone();
        for (band, db) in self.bands.iter_mut().zip(tone) {
            band.process(block, pick(db));
        }

        let deess = pick(params.deess());
        if deess > 0.0 || self.shelf.db != 0.0 {
            for chunk in block.chunks_mut(STEP) {
                let (mut high, mut full) = (0.0, 0.0);
                for &x in chunk.iter() {
                    high += self.sibilance.tick(x).powi(2);
                    full += x * x;
                }
                // Only when the highs dominate the sound: an "s", not a bright vowel.
                let share = (high / (full + 1e-12)).sqrt();
                let over = ((share - 0.4) * 2.5).clamp(0.0, 1.0);
                let target = -12.0 * over * deess;
                // Turns down fast and lets go slowly.
                let step = (target - self.shelf.db).clamp(-2.0, 0.25);
                self.shelf.glide(chunk, self.shelf.db + step, 2.0);
            }
        }

        let comp = pick(params.compressor());
        if comp > 0.0 || self.comp > 0.0 {
            // Follows the calibrated voice, so the same setting works on quiet microphones.
            let voice = params.voice_ref().unwrap_or(-24.0);
            for x in block.iter_mut() {
                self.comp += (comp - self.comp).clamp(-1.0 / 960.0, 1.0 / 960.0);
                self.comp_env = follow(self.comp_env, x.abs(), 0.004, 0.00014);
                let level = 20.0 * (self.comp_env + 1e-6).log10();
                let over = (level - (voice - 8.0 * self.comp)).max(0.0);
                let ratio = 1.0 + 3.0 * self.comp;
                let db = 6.0 * self.comp - over * (1.0 - 1.0 / ratio);
                *x *= db_to_linear(db);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testsig::{goertzel_db, sine};

    fn level(p: &EngineParams, freq: f32) -> f32 {
        let mut x = sine(freq, 0.25, SR, 48_000);
        Studio::default().process(&mut x, p);
        goertzel_db(&x[24_000..], freq, SR)
    }

    #[test]
    fn neutral_is_untouched() {
        let mut x = sine(440.0, 0.3, SR, 4_800);
        let before = x.clone();
        Studio::default().process(&mut x, &EngineParams::new());
        assert_eq!(x, before);
    }

    #[test]
    fn each_control_works_on_its_band() {
        let flat = -12.04;
        let p = EngineParams::new();
        p.set_tone([6.0, 0.0, 0.0]);
        assert!(level(&p, 60.0) > flat + 4.0);
        p.set_tone([0.0, 6.0, 0.0]);
        assert!((level(&p, 3_500.0) - flat - 6.0).abs() < 0.3);
        p.set_tone([0.0, 0.0, -6.0]);
        assert!(level(&p, 14_000.0) < flat - 4.0);
        p.set_tone([0.0; 3]);
        p.set_low_cut(true);
        assert!(level(&p, 40.0) < flat - 10.0);
        p.set_low_cut(false);
        p.set_deess(1.0);
        assert!(level(&p, 8_000.0) < flat - 4.0);
        assert!((level(&p, 500.0) - flat).abs() < 0.3);
    }

    #[test]
    fn compressor_narrows_the_range() {
        let p = EngineParams::new();
        p.set_compressor(1.0);
        let loud = |amp: f32| {
            let mut x = sine(300.0, amp, SR, 48_000);
            Studio::default().process(&mut x, &p);
            goertzel_db(&x[24_000..], 300.0, SR)
        };
        let spread = loud(0.5) - loud(0.05);
        assert!(spread < 12.0, "{spread} dB instead of 20 dB");
    }
}
