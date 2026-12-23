//! Turns down the steady noise left between words. RNNoise is weak against flat hiss (a real
//! USB microphone in a quiet room: about 2.5 dB), and that hiss is only noticed in pauses.
//!
//! It learns how loud the room gets when nobody speaks. A real fan swings by 30 dB, so it is
//! the top of the noise that counts, not its average. Speech and anything clearly above that
//! pass untouched. It looks 10 ms ahead, so it adds no delay and keeps word onsets.
use crate::framer::FRAME;

/// Deepest cut, at full strength.
const DEPTH_DB: f32 = 18.0;
/// How far above the top of the noise a frame has to be to count as sound.
const MARGIN_DB: f32 = 5.0;
/// With a voice this likely, reaching the top of the noise is enough.
const VOICE: f32 = 0.8;
/// Average voice probability over about 200 ms. Real hiss fools the detector for single
/// frames (20 to 35% of them), but not for that long; while somebody talks nothing is learned.
const TALKING: f32 = 0.6;
/// A level that wanders less than this for about a second is noise, whatever the detector
/// says about it: loud flat hiss reads as voice, and speech swings by 10 dB or more.
const STEADY_DB: f32 = 1.5;
/// Frames it stays open after the last sound (250 ms): word endings survive.
const HOLD: u32 = 25;
/// Closing ramp, 200 ms from open to the deepest cut.
const RELEASE: f32 = 1.0 / 9600.0;
/// Per frame of 10 ms: a louder room is learned slowly, so a whisper the voice detector
/// misses is not mistaken for noise.
const RISE_DB: f32 = 0.04;
const FALL_DB: f32 = 0.02;
/// Frames of quick learning after the start (1 s).
const LEARN: u32 = 100;

pub struct Hush {
    top_db: f32,
    heard: u32,
    talking: f32,
    level_db: f32,
    swing_db: f32,
    hold: u32,
    gain: f32,
}

impl Default for Hush {
    fn default() -> Self {
        Self {
            top_db: -90.0,
            heard: 0,
            talking: 0.0,
            level_db: -90.0,
            swing_db: 20.0,
            hold: HOLD,
            gain: 1.0,
        }
    }
}

impl Hush {
    /// `frame` is about to be played, `next` is the raw input that follows it and `voice` the
    /// probability that `next` has speech.
    pub fn process(
        &mut self,
        frame: &mut [f32; FRAME],
        next: &[f32; FRAME],
        voice: f32,
        strength: f32,
    ) {
        let power = next.iter().map(|v| v * v).sum::<f32>() / FRAME as f32;
        let now = 10.0 * power.max(1e-9).log10();
        self.swing_db += ((now - self.level_db).abs() - self.swing_db) * 0.02;
        self.level_db += (now - self.level_db) * 0.1;
        let steady = self.swing_db < STEADY_DB;
        let margin = if voice >= VOICE && !steady {
            0.0
        } else {
            MARGIN_DB
        };
        let sound = now > self.top_db + margin;
        self.talking += (voice - self.talking) * 0.05;
        if steady || self.talking < TALKING {
            let above = now - self.top_db;
            self.top_db += if above <= 0.0 {
                -FALL_DB
            } else if self.heard < LEARN {
                above * 0.3
            } else {
                (above * 0.1).min(RISE_DB)
            };
            self.heard = self.heard.saturating_add(1);
        }

        if sound {
            self.hold = HOLD;
        } else {
            self.hold = self.hold.saturating_sub(1);
        }
        let closed = crate::dsp::db_to_linear(-DEPTH_DB * strength);
        if self.hold > 0 {
            if self.gain == 1.0 {
                return;
            }
            // Fully open when the next frame starts.
            let step = (1.0 - self.gain) / FRAME as f32;
            for x in frame {
                self.gain += step;
                *x *= self.gain;
            }
            self.gain = 1.0;
        } else {
            let from = self.gain;
            for x in frame {
                self.gain = if from > closed {
                    (self.gain - RELEASE).max(closed)
                } else {
                    (self.gain + RELEASE).min(closed)
                };
                *x *= self.gain;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testsig;

    fn run(x: &[f32], voice: f32, strength: f32) -> Vec<f32> {
        let mut hush = Hush::default();
        let mut y = x.to_vec();
        let count = x.len() / FRAME;
        for i in 0..count {
            let next: [f32; FRAME] = if i + 1 < count {
                x[(i + 1) * FRAME..(i + 2) * FRAME].try_into().unwrap()
            } else {
                [0.0; FRAME]
            };
            let frame: &mut [f32; FRAME] = (&mut y[i * FRAME..(i + 1) * FRAME]).try_into().unwrap();
            hush.process(frame, &next, voice, strength);
        }
        y
    }
    fn db(x: &[f32]) -> f32 {
        10.0 * (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).log10()
    }

    #[test]
    fn steady_hiss_goes_down_at_any_level() {
        for amp in [0.001, 0.01, 0.1] {
            let x = testsig::noise(amp, 48000 * 3, 5);
            let y = run(&x, 0.0, 1.0);
            let drop = db(&x[96000..]) - db(&y[96000..]);
            assert!((drop - DEPTH_DB).abs() < 0.5, "{amp}: {drop} dB");
        }
    }

    #[test]
    fn a_sudden_sound_passes_from_its_first_sample() {
        for shift in (0..FRAME).step_by(60) {
            let at = 96000 + shift;
            let mut x = testsig::noise(0.002, 48000 * 3, 5);
            for (v, t) in x[at..]
                .iter_mut()
                .zip(testsig::sine(900.0, 0.1, 48000.0, 9600))
            {
                *v += t;
            }
            let y = run(&x, 0.0, 1.0);
            let loss = db(&x[at..at + 480]) - db(&y[at..at + 480]);
            assert!(loss < 0.3, "shift {shift}: {loss} dB");
        }
    }

    #[test]
    fn hiss_mistaken_for_voice_still_goes_down() {
        let x = testsig::noise(0.02, 48000 * 10, 5);
        let y = run(&x, 0.95, 1.0);
        let tail = 48000 * 9..;
        assert!(db(&x[tail.clone()]) - db(&y[tail]) > 15.0);
    }

    #[test]
    fn speech_and_zero_strength_are_untouched() {
        // Syllables, four a second, for longer than the quick learning.
        let x: Vec<f32> = testsig::vowel(48000 * 20, 0, 1)
            .iter()
            .enumerate()
            .map(|(i, v)| {
                v * (0.05
                    + (i as f32 / 48000.0 * 4.0 * std::f32::consts::PI)
                        .sin()
                        .abs())
            })
            .collect();
        assert_eq!(run(&x, 0.9, 1.0), x);
        let hiss = testsig::noise(0.01, 48000 * 2, 5);
        assert_eq!(run(&hiss, 0.0, 0.0), hiss);
    }

    #[test]
    fn gusts_of_a_fan_stay_down() {
        // Hiss whose level swings by 24 dB, two times a second.
        let x: Vec<f32> = testsig::noise(0.01, 48000 * 6, 5)
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let swing = (std::f32::consts::TAU * 2.0 * i as f32 / 48000.0).sin();
                v * crate::dsp::db_to_linear(12.0 * swing)
            })
            .collect();
        let y = run(&x, 0.0, 1.0);
        let drop = db(&x[144000..]) - db(&y[144000..]);
        assert!(drop > 15.0, "{drop} dB");
    }

    #[test]
    fn learns_a_room_that_got_louder() {
        let mut x = testsig::noise(0.002, 48000 * 12, 5);
        x[96000..].iter_mut().for_each(|v| *v *= 5.0); // +14 dB
        let y = run(&x, 0.0, 1.0);
        let tail = 48000 * 10..;
        assert!(db(&x[tail.clone()]) - db(&y[tail]) > 15.0);
    }
}
