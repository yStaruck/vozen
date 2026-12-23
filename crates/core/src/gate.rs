//! Noise gate that decides once per frame, with hysteresis, hold and a look at the next frame.
use crate::{dsp::db_to_linear, framer::FRAME};

/// The gate closes this much below the level that opened it.
const HYSTERESIS_DB: f32 = 4.0;
/// Frames of 10 ms the gate stays open after the last one above the closing level.
const HOLD: u32 = 15;
/// Opening ramp: 2 ms at 48 kHz.
const ATTACK: f32 = 1.0 / 96.0;
/// Closing ramp: 150 ms at 48 kHz.
const RELEASE: f32 = 1.0 / 7200.0;
/// Voice probability of the next frame that opens the gate early.
const VOICE: f32 = 0.5;

pub struct Gate {
    gain: f32,
    hold: u32,
}

impl Default for Gate {
    fn default() -> Self {
        Self { gain: 1.0, hold: 0 }
    }
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

impl Gate {
    /// `frame` is about to be played; `next` is the raw input that follows it, 10 ms ahead,
    /// and `voice` the probability that `next` has speech. `None` keeps the gate open.
    ///
    /// The whole frame is known before its first sample plays, so the ramp starts before
    /// the sound that opened the gate unless that sound sits in the first 2 ms.
    pub fn process(
        &mut self,
        frame: &mut [f32; FRAME],
        next: &[f32; FRAME],
        voice: f32,
        threshold_db: Option<f32>,
    ) {
        let open = match threshold_db {
            None => true,
            Some(db) => {
                let level = db_to_linear(if self.hold > 0 {
                    db - HYSTERESIS_DB
                } else {
                    db
                });
                peak(frame) > level || (voice >= VOICE && peak(next) > level)
            }
        };
        if open {
            self.hold = HOLD;
        } else {
            self.hold = self.hold.saturating_sub(1);
        }
        let step = if self.hold > 0 { ATTACK } else { -RELEASE };
        if self.gain == 1.0 && step > 0.0 {
            return;
        }
        for x in frame {
            self.gain = (self.gain + step).clamp(0.0, 1.0);
            *x *= self.gain;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testsig;

    /// Run the gate frame by frame without voice detection.
    fn run(x: &[f32], db: f32) -> Vec<f32> {
        let mut gate = Gate::default();
        let mut y = x.to_vec();
        for f in y.as_chunks_mut::<FRAME>().0 {
            gate.process(f, &[0.0; FRAME], 0.0, Some(db));
        }
        y
    }

    #[test]
    fn steady_hundred_hertz_is_not_modulated() {
        // -30 dBFS, with the threshold just below: the old gate chopped every cycle.
        let x = testsig::sine(100.0, 0.0316, 48000.0, 48000);
        assert_eq!(run(&x, -31.0), x);
        assert_eq!(run(&x, -50.0), x);
    }

    #[test]
    fn silence_closes_and_sound_opens_within_five_milliseconds() {
        let mut x = vec![0.0005; FRAME * 60];
        let start = FRAME * 50; // worst case: first sample of a frame
        x[start..].fill(0.1);
        let y = run(&x, -50.0);
        assert!(y[start - FRAME..start].iter().all(|v| *v == 0.0));
        assert!(y[start + 100..].iter().all(|v| *v == 0.1));
    }

    #[test]
    fn hold_bridges_short_pauses_and_release_is_smooth() {
        let mut x = vec![0.1; FRAME * 80];
        x[FRAME * 20..FRAME * 34].fill(0.001);
        x[FRAME * 50..].fill(0.001);
        let y = run(&x, -50.0);
        assert_eq!(y[..FRAME * 50], x[..FRAME * 50]);
        let tail = &y[FRAME * 65..];
        assert!(tail.windows(2).all(|w| w[1] <= w[0]));
        assert_eq!(tail.last(), Some(&0.0));
    }

    #[test]
    fn voice_ahead_opens_before_the_word() {
        let mut gate = Gate::default();
        let quiet = [0.0; FRAME];
        for _ in 0..60 {
            gate.process(&mut { quiet }, &quiet, 0.0, Some(-50.0));
        }
        let mut now = [0.001; FRAME];
        let ahead = [0.1; FRAME];
        gate.process(&mut { now }, &ahead, 0.2, Some(-50.0));
        assert_eq!(gate.gain, 0.0, "noise alone must not open it");
        gate.process(&mut now, &ahead, 0.9, Some(-50.0));
        assert_eq!(gate.gain, 1.0);
    }

    #[test]
    fn turning_it_off_reopens_without_a_jump() {
        let mut gate = Gate::default();
        for _ in 0..60 {
            gate.process(&mut [0.001; FRAME], &[0.0; FRAME], 0.0, Some(-20.0));
        }
        let mut f = [0.001; FRAME];
        gate.process(&mut f, &[0.0; FRAME], 0.0, None);
        assert!(f[0] < 0.00002 && f[FRAME - 1] == 0.001);
    }
}
