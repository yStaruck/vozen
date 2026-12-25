//! Automatic volume: slowly brings the voice to a comfortable call level.
//! It only learns while someone speaks, so pauses never raise the room noise.
use crate::dsp::db_to_linear;

/// Average speech level that calls sound good at, in dBFS RMS.
const TARGET_DB: f32 = -20.0;
const MAX_BOOST_DB: f32 = 18.0;
const MAX_CUT_DB: f32 = -8.0;
/// Below this it is not a usable voice, whatever the detector says.
const FLOOR_DB: f32 = -60.0;
const UP_DB_PER_S: f32 = 6.0;
const DOWN_DB_PER_S: f32 = 18.0;
/// Memory of the speech level, in seconds of speech.
const MEMORY_S: f32 = 0.6;

pub struct Leveler {
    sample_rate: f32,
    /// Mean power of the recent speech; zero until the first word.
    power: f32,
    gain_db: f32,
    applied: f32,
}

impl Leveler {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            power: 0.0,
            gain_db: 0.0,
            applied: 1.0,
        }
    }

    pub fn gain_db(&self) -> f32 {
        self.gain_db
    }

    /// `speaking`: the block holds the user's own voice. When off, the gain glides back to 0 dB.
    pub fn process(&mut self, block: &mut [f32], speaking: bool, on: bool) {
        if block.is_empty() {
            return;
        }
        let seconds = block.len() as f32 / self.sample_rate;
        let goal = if on {
            if speaking {
                self.learn(block, seconds);
            }
            // Pauses hold the gain: nothing to learn from silence.
            if speaking && self.power > 0.0 {
                (TARGET_DB - 10.0 * self.power.log10()).clamp(MAX_CUT_DB, MAX_BOOST_DB)
            } else {
                self.gain_db
            }
        } else {
            self.power = 0.0;
            0.0
        };
        let up = if on { UP_DB_PER_S } else { DOWN_DB_PER_S };
        self.gain_db += (goal - self.gain_db).clamp(-DOWN_DB_PER_S * seconds, up * seconds);
        let next = db_to_linear(self.gain_db);
        let step = (next - self.applied) / block.len() as f32;
        for x in block.iter_mut() {
            self.applied += step;
            *x *= self.applied;
        }
        self.applied = next;
    }

    fn learn(&mut self, block: &[f32], seconds: f32) {
        let now = block.iter().map(|x| x * x).sum::<f32>() / block.len() as f32;
        if now < 10f32.powf(FLOOR_DB / 10.0) {
            return;
        }
        if self.power == 0.0 {
            self.power = now;
        } else {
            self.power += (now - self.power) * (1.0 - (-seconds / MEMORY_S).exp());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testsig::sine;

    /// RMS in dBFS of the last second after `secs` of a steady tone.
    fn settle(leveler: &mut Leveler, amp: f32, secs: usize, speaking: bool, on: bool) -> f32 {
        let mut x = sine(200.0, amp, 48000.0, 48000 * secs);
        for block in x.chunks_mut(480) {
            leveler.process(block, speaking, on);
        }
        let tail = &x[x.len() - 48000..];
        10.0 * (tail.iter().map(|v| v * v).sum::<f32>() / 48000.0).log10()
    }

    #[test]
    fn quiet_and_loud_voices_meet_at_the_same_level() {
        // -37 dBFS is what a real USB microphone delivered on 2026-12-25.
        for db in [-37.0, -28.0, -14.0] {
            let amp = db_to_linear(db) * std::f32::consts::SQRT_2;
            let got = settle(&mut Leveler::new(48000.0), amp, 8, true, true);
            assert!((got - TARGET_DB).abs() < 1.0, "{db} -> {got}");
        }
    }

    #[test]
    fn boost_has_a_limit_and_pauses_do_not_move_it() {
        let mut leveler = Leveler::new(48000.0);
        settle(&mut leveler, 0.003, 8, true, true);
        assert!((leveler.gain_db() - MAX_BOOST_DB).abs() < 0.1);
        let mut leveler = Leveler::new(48000.0);
        settle(&mut leveler, 0.02, 8, true, true);
        let before = leveler.gain_db();
        settle(&mut leveler, 0.001, 10, false, true);
        assert_eq!(leveler.gain_db(), before);
        // The detector may claim speech in silence: below the floor nothing is learned.
        let mut leveler = Leveler::new(48000.0);
        settle(&mut leveler, 0.0001, 5, true, true);
        assert_eq!(leveler.gain_db(), 0.0);
    }

    #[test]
    fn off_is_transparent_and_changes_have_no_steps() {
        let mut leveler = Leveler::new(48000.0);
        let mut x = [0.25; 480];
        leveler.process(&mut x, true, false);
        assert_eq!(x, [0.25; 480]);
        let mut last = 0.02;
        for _ in 0..300 {
            let mut x = [0.02; 480];
            leveler.process(&mut x, true, true);
            for v in x {
                assert!((v - last).abs() < 1e-4);
                last = v;
            }
        }
        settle(&mut leveler, 0.02, 2, true, false);
        assert_eq!(leveler.gain_db(), 0.0);
    }
}
