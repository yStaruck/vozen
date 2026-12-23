//! "Focus on my voice": a soft downward expander keyed on how loud a frame is compared with
//! the person at the microphone. Voices across the room arrive quieter; they are turned down.
//! It cannot separate voices that overlap, nor tell apart someone who is just as loud.
use crate::{framer::FRAME, params::EngineParams};

/// Frames of a calibration (5 s).
pub const CALIBRATION: u32 = 500;
/// Voiced frames a calibration needs to be trusted (0.8 s).
const ENOUGH: u32 = 80;
/// Frames the path stays open after the last loud one (350 ms): word endings survive.
const HOLD: u32 = 35;
/// Voiced frames heard before an uncalibrated filter dares to turn anything down.
const LEARN: u32 = 100;
const HYSTERESIS_DB: f32 = 4.0;
const VOICED: f32 = 0.6;
const BINS: usize = 80;

pub struct Focus {
    gain_db: f32,
    gain: f32,
    hold: u32,
    /// Level of the near voice, learned while it speaks.
    level: f32,
    heard: u32,
    request: u32,
    left: u32,
    bins: [u16; BINS],
}

impl Default for Focus {
    fn default() -> Self {
        Self {
            gain_db: 0.0,
            gain: 1.0,
            hold: 0,
            level: -90.0,
            heard: 0,
            request: 0,
            left: 0,
            bins: [0; BINS],
        }
    }
}

fn rms_db(x: &[f32]) -> f32 {
    let power = x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32;
    10.0 * power.max(1e-12).log10()
}

/// Margin below the near voice where turning down starts, and how far it goes (dB).
pub fn shape(strength: f32) -> (f32, f32) {
    (15.0 - 8.0 * strength, 8.0 + 24.0 * strength)
}

impl Focus {
    /// `next` is the following frame before noise suppression; it opens the path early.
    pub fn process(
        &mut self,
        frame: &mut [f32; FRAME],
        next: &[f32; FRAME],
        voice: f32,
        params: &EngineParams,
    ) {
        let now = rms_db(frame);
        self.calibrate(now, voice, params);
        let strength = if params.bypass() { 0.0 } else { params.focus() };
        let calibrated = params.voice_ref();
        let (margin, range) = shape(strength);

        if voice >= VOICED && now > -55.0 {
            self.heard = self.heard.saturating_add(1);
            if now > self.level {
                self.level += (now - self.level) * 0.08;
            } else if self.hold > 0 && now > self.level - margin {
                self.level -= 0.002;
            }
        }
        // A calibration anchors the level; learning only corrects it a little.
        if let Some(r) = calibrated {
            self.level = if self.heard == 0 {
                r
            } else {
                self.level.clamp(r - 4.0, r + 4.0)
            };
        }

        let ready = calibrated.is_some() || self.heard >= LEARN;
        let key = if voice >= VOICED {
            now.max(rms_db(next))
        } else {
            now
        };
        let open_at = self.level - margin;
        if key >= open_at {
            self.hold = HOLD;
        } else if key >= open_at - HYSTERESIS_DB && self.hold > 0 {
            self.hold = self.hold.max(HOLD / 3);
        } else {
            self.hold = self.hold.saturating_sub(1);
        }
        let target = if strength == 0.0 || !ready || self.hold > 0 {
            0.0
        } else {
            -((open_at - key) * 4.0).clamp(0.0, range)
        };
        // Opens within one frame, closes over about 150 ms.
        let db = target.max(self.gain_db - range.max(8.0) / 15.0);
        self.gain_db = db;
        params.publish_focus_db(db);
        let goal = 10f32.powf(db / 20.0);
        if goal == 1.0 && self.gain == 1.0 {
            return;
        }
        let step = (goal - self.gain) / FRAME as f32;
        for x in frame.iter_mut() {
            self.gain += step;
            *x *= self.gain;
        }
        self.gain = goal;
    }

    fn calibrate(&mut self, level: f32, voice: f32, params: &EngineParams) {
        let request = params.calibration_request();
        if request != self.request {
            self.request = request;
            self.left = CALIBRATION;
            self.bins = [0; BINS];
        }
        if self.left == 0 {
            return;
        }
        self.left -= 1;
        if voice >= VOICED && level > -60.0 {
            let bin = ((level + BINS as f32) as usize).min(BINS - 1);
            self.bins[bin] = self.bins[bin].saturating_add(1);
        }
        if self.left == 0 {
            let total: u32 = self.bins.iter().map(|&n| u32::from(n)).sum();
            if total >= ENOUGH {
                let mut seen = 0;
                for (bin, &n) in self.bins.iter().enumerate() {
                    seen += u32::from(n);
                    // The 80th percentile: a solid syllable, not the loudest shout.
                    if seen * 5 >= total * 4 {
                        let db = bin as f32 - BINS as f32 + 0.5;
                        params.set_voice_ref(Some(db));
                        self.level = db;
                        break;
                    }
                }
            }
            params.publish_calibration(0, total >= ENOUGH);
        } else {
            params.publish_calibration(self.left, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One second of frames at `db`, returning the level that came out.
    fn second(focus: &mut Focus, p: &EngineParams, db: f32) -> f32 {
        let amp = 10f32.powf(db / 20.0);
        let mut out = 0.0;
        for _ in 0..100 {
            let mut frame = [amp; FRAME];
            focus.process(&mut frame, &[amp; FRAME], 0.9, p);
            out = rms_db(&frame);
        }
        out
    }

    #[test]
    fn turns_down_a_distant_voice_and_returns_to_the_near_one() {
        let (mut focus, p) = (Focus::default(), EngineParams::new());
        p.set_focus(0.5);
        assert!((second(&mut focus, &p, -20.0) + 20.0).abs() < 0.1);
        assert!(second(&mut focus, &p, -36.0) < -50.0);
        assert!((second(&mut focus, &p, -20.0) + 20.0).abs() < 0.1);
    }

    #[test]
    fn does_not_cut_before_it_knows_the_voice() {
        let (mut focus, p) = (Focus::default(), EngineParams::new());
        p.set_focus(1.0);
        assert!((second(&mut focus, &p, -45.0) + 45.0).abs() < 0.1);
    }

    #[test]
    fn calibration_learns_the_level() {
        let (mut focus, p) = (Focus::default(), EngineParams::new());
        p.calibrate();
        for _ in 0..5 {
            second(&mut focus, &p, -22.0);
        }
        assert_eq!(p.calibration(), (0, true));
        assert!((p.voice_ref().unwrap() + 22.0).abs() <= 0.5);
        p.calibrate();
        for _ in 0..5 {
            second(&mut focus, &p, -90.0);
        }
        assert_eq!(p.calibration(), (0, false));
    }
}
