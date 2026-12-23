//! Live voice effects. Buffers are built once; switching fades the old effect out and the
//! new one in, so there is no click.
use crate::biquad::Biquad;
use std::f32::consts::TAU;

const SR: f32 = 48_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Effect {
    #[default]
    None,
    Deep,
    High,
    Robot,
    Radio,
    Cave,
    Monster,
    Whisper,
}

impl Effect {
    pub const ALL: [Effect; 8] = [
        Self::None,
        Self::Deep,
        Self::High,
        Self::Robot,
        Self::Radio,
        Self::Cave,
        Self::Monster,
        Self::Whisper,
    ];
    pub const NAMES: [&'static str; 8] = [
        "nenhum", "grave", "agudo", "robo", "radio", "caverna", "monstro", "sussurro",
    ];
    pub fn from_name(name: &str) -> Option<Self> {
        Self::NAMES
            .iter()
            .position(|&n| n == name)
            .map(|i| Self::ALL[i])
    }
}

const RING: usize = 4096;
const FADE: usize = 384;
/// Longest and shortest repeat looked for when the read point jumps (75 to 500 Hz).
const LAGS: std::ops::RangeInclusive<usize> = 96..=640;

/// Time-domain pitch shifter: reads a delay line at another speed and, when the delay drifts
/// out of range, jumps by the repeat of the voice that matches best, with a crossfade.
struct Pitch {
    ring: Box<[f32; RING]>,
    write: usize,
    delay: f32,
    old: f32,
    fade: usize,
}

impl Pitch {
    fn new() -> Self {
        Self {
            ring: Box::new([0.0; RING]),
            write: 0,
            delay: 480.0,
            old: 480.0,
            fade: 0,
        }
    }

    fn push(&mut self, x: f32) {
        self.write = (self.write + 1) % RING;
        self.ring[self.write] = x;
    }

    fn read(&self, delay: f32) -> f32 {
        let whole = delay as usize;
        let frac = delay - whole as f32;
        let a = self.ring[(self.write + RING - whole) % RING];
        let b = self.ring[(self.write + RING - whole - 1) % RING];
        a + (b - a) * frac
    }

    fn best_lag(&self, newer: bool) -> usize {
        let at = (self.write + RING - self.delay as usize) % RING;
        let mut best = (*LAGS.start(), f32::MIN);
        for lag in LAGS.step_by(2) {
            let other = if newer {
                (at + lag) % RING
            } else {
                (at + RING - lag) % RING
            };
            let (mut dot, mut power) = (0.0, 1e-9);
            for k in (0..FADE).step_by(3) {
                let a = self.ring[(at + RING - k) % RING];
                let b = self.ring[(other + RING - k) % RING];
                dot += a * b;
                power += b * b;
            }
            let score = dot / f32::sqrt(power);
            if score > best.1 {
                best = (lag, score);
            }
        }
        best.0
    }

    fn tick(&mut self, ratio: f32) -> f32 {
        let drift = 1.0 - ratio;
        let slack = (FADE as f32) * drift.abs() + 4.0;
        if self.fade == 0 {
            if ratio < 1.0 && self.delay > 720.0 {
                self.jump(-(self.best_lag(true) as f32));
            } else if ratio > 1.0 && self.delay < slack + 8.0 {
                self.jump(self.best_lag(false) as f32);
            }
        }
        self.delay = (self.delay + drift).clamp(1.0, (RING - 8) as f32);
        let mut y = self.read(self.delay);
        if self.fade > 0 {
            self.old = (self.old + drift).clamp(1.0, (RING - 8) as f32);
            let w = self.fade as f32 / FADE as f32;
            y += (self.read(self.old) - y) * w;
            self.fade -= 1;
        }
        y
    }

    fn jump(&mut self, by: f32) {
        self.old = self.delay;
        self.delay = (self.delay + by).max(2.0);
        self.fade = FADE;
    }
}

/// A delay with feedback, the block of the echo, the reverb and the metallic robot.
struct Comb {
    buf: Box<[f32]>,
    at: usize,
    damp: f32,
}

impl Comb {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len].into_boxed_slice(),
            at: 0,
            damp: 0.0,
        }
    }

    fn tick(&mut self, x: f32, feedback: f32) -> f32 {
        let y = self.buf[self.at];
        self.damp += (y - self.damp) * 0.6;
        self.buf[self.at] = x + self.damp * feedback;
        self.at = (self.at + 1) % self.buf.len();
        y
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.damp = 0.0;
    }
}

const ORDER: usize = 24;
const WINDOW: usize = 720;
const HOP: usize = 192;

/// Whisper: keeps the shape of the mouth (linear prediction) and swaps the vocal cords
/// for noise. Uses only past samples.
struct Whisper {
    past: Box<[f32; WINDOW]>,
    scratch: Box<[f32; WINDOW]>,
    at: usize,
    since: usize,
    k: [f32; ORDER],
    goal: [f32; ORDER],
    amp: f32,
    amp_goal: f32,
    state: [f32; ORDER + 1],
    seed: u32,
    air: Biquad,
}

impl Whisper {
    fn new() -> Self {
        Self {
            past: Box::new([0.0; WINDOW]),
            scratch: Box::new([0.0; WINDOW]),
            at: 0,
            since: 0,
            k: [0.0; ORDER],
            goal: [0.0; ORDER],
            amp: 0.0,
            amp_goal: 0.0,
            state: [0.0; ORDER + 1],
            seed: 0x2545_F491,
            air: Biquad::high_pass(350.0, 0.707, SR),
        }
    }

    fn analyse(&mut self) {
        let mut power = 0.0;
        for i in 0..WINDOW {
            let w = 0.5 - 0.5 * (TAU * i as f32 / WINDOW as f32).cos();
            self.scratch[i] = self.past[(self.at + i) % WINDOW] * w;
            power += w * w;
        }
        let mut r = [0.0f64; ORDER + 1];
        for (lag, r) in r.iter_mut().enumerate() {
            *r = (lag..WINDOW)
                .map(|i| f64::from(self.scratch[i]) * f64::from(self.scratch[i - lag]))
                .sum();
        }
        r[0] = r[0] * 1.0001 + 1e-9;
        // Levinson-Durbin: reflection coefficients stay below 1, so the filter is stable.
        let mut a = [0.0f64; ORDER + 1];
        let mut error = r[0];
        for i in 1..=ORDER {
            let mut acc = r[i];
            for j in 1..i {
                acc += a[j] * r[i - j];
            }
            let k = (-acc / error).clamp(-0.99, 0.99);
            let prev = a;
            for j in 1..i {
                a[j] = prev[j] + k * prev[i - j];
            }
            a[i] = k;
            self.goal[i - 1] = k as f32;
            error *= 1.0 - k * k;
        }
        self.amp_goal = ((error.max(0.0) as f32) / power).sqrt();
    }

    fn tick(&mut self, x: f32) -> f32 {
        self.past[self.at] = x;
        self.at = (self.at + 1) % WINDOW;
        self.since += 1;
        if self.since >= HOP {
            self.since = 0;
            self.analyse();
        }
        let ease = 1.0 / 60.0;
        self.amp += (self.amp_goal - self.amp) * ease;
        for (k, goal) in self.k.iter_mut().zip(&self.goal) {
            *k += (goal - *k) * ease;
        }
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        let noise = (self.seed as f32 / u32::MAX as f32) * 2.0 - 1.0;
        // All-pole lattice.
        let mut f = noise * self.amp * 3.0;
        for i in (0..ORDER).rev() {
            f -= self.k[i] * self.state[i];
            self.state[i + 1] = self.state[i] + self.k[i] * f;
        }
        self.state[0] = f;
        self.air.tick(f)
    }

    fn reset(&mut self) {
        self.state = [0.0; ORDER + 1];
        self.air.reset();
    }
}

pub struct Effects {
    current: Effect,
    mix: f32,
    amount: f32,
    pitch: Pitch,
    robot: Comb,
    echo: Comb,
    hall: [Comb; 4],
    band: [Biquad; 4],
    phase: f32,
    whisper: Whisper,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            current: Effect::None,
            mix: 0.0,
            amount: 0.5,
            pitch: Pitch::new(),
            robot: Comb::new(384),
            echo: Comb::new(8_640),
            hall: [1_694, 1_760, 1_623, 1_548].map(Comb::new),
            band: [
                Biquad::high_pass(350.0, 0.707, SR),
                Biquad::high_pass(350.0, 0.707, SR),
                Biquad::low_pass(3_100.0, 0.707, SR),
                Biquad::low_pass(3_100.0, 0.707, SR),
            ],
            phase: 0.0,
            whisper: Whisper::new(),
        }
    }
}

impl Effects {
    /// Delay the active effect adds on top of the fixed path, in samples.
    pub fn delay(&self) -> f32 {
        match self.current {
            Effect::Deep | Effect::High | Effect::Monster => self.pitch.delay,
            // The analysis looks backwards, so the shape of the word arrives a bit later.
            Effect::Whisper => (WINDOW / 2 + HOP) as f32,
            _ => 0.0,
        }
    }

    pub fn process(&mut self, block: &mut [f32], wanted: Effect, intensity: f32) {
        for x in block.iter_mut() {
            let dry = *x;
            self.pitch.push(dry);
            if self.current != wanted && self.mix == 0.0 {
                self.switch(wanted);
                self.amount = intensity;
            }
            let goal = if self.current == wanted && wanted != Effect::None {
                1.0
            } else {
                0.0
            };
            // 20 ms each way.
            self.mix += (goal - self.mix).clamp(-1.0 / 960.0, 1.0 / 960.0);
            if self.current == Effect::None {
                self.mix = 0.0;
                continue;
            }
            self.amount += (intensity - self.amount) / 480.0;
            let wet = self.wet(dry);
            *x = dry + (wet - dry) * self.mix;
        }
    }

    fn switch(&mut self, to: Effect) {
        self.current = to;
        self.robot.reset();
        self.echo.reset();
        for c in &mut self.hall {
            c.reset();
        }
        for b in &mut self.band {
            b.reset();
        }
        self.whisper.reset();
        self.pitch.delay = 480.0;
        self.pitch.fade = 0;
        self.phase = 0.0;
    }

    fn reverb(&mut self, x: f32, feedback: f32) -> f32 {
        self.hall
            .iter_mut()
            .map(|c| c.tick(x, feedback))
            .sum::<f32>()
            * 0.25
    }

    fn wet(&mut self, x: f32) -> f32 {
        let a = self.amount;
        match self.current {
            Effect::None => x,
            // 2 to 7 semitones down, and 3 to 8 up.
            Effect::Deep => self.pitch.tick(2f32.powf(-(2.0 + 5.0 * a) / 12.0)),
            Effect::High => self.pitch.tick(2f32.powf((3.0 + 5.0 * a) / 12.0)),
            Effect::Robot => {
                let metal = self.robot.tick(x, 0.45 + 0.35 * a);
                self.phase = (self.phase + 62.0 / SR).fract();
                let carrier = (TAU * self.phase).sin();
                (x + metal * 0.8) * (1.0 - a * 0.85 + a * 1.2 * carrier)
            }
            Effect::Radio => {
                let y = self.band.iter_mut().fold(x, |v, b| b.tick(v));
                let drive = 2.0 + 10.0 * a;
                (y * drive).tanh() / drive.sqrt()
            }
            Effect::Cave => {
                let tail = self.reverb(x, 0.72 + 0.16 * a);
                let echo = self.echo.tick(x, 0.3 + 0.25 * a);
                x * 0.85 + tail * (0.25 + 0.35 * a) + echo * (0.2 + 0.3 * a)
            }
            Effect::Monster => {
                let low = self.pitch.tick(2f32.powf(-(7.0 + 4.0 * a) / 12.0));
                let growl = (low * 3.0).tanh() / 2.2;
                growl + self.reverb(growl, 0.6) * 0.25
            }
            Effect::Whisper => {
                let y = self.whisper.tick(x);
                x + (y - x) * (0.6 + 0.4 * a)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testsig::{goertzel_db, sine};

    fn run(effect: Effect, x: &mut [f32]) {
        let mut fx = Effects::default();
        fx.process(x, effect, 0.5);
    }

    #[test]
    fn pitch_effects_move_the_tone() {
        for (effect, semitones) in [(Effect::Deep, -4.5), (Effect::High, 5.5)] {
            let mut x = sine(220.0, 0.5, SR, 48_000);
            run(effect, &mut x);
            let wanted = 220.0 * 2f32.powf(semitones / 12.0);
            let tail = &x[24_000..];
            assert!(goertzel_db(tail, wanted, SR) > -12.0, "{effect:?}");
            assert!(goertzel_db(tail, 220.0, SR) < -20.0, "{effect:?}");
        }
    }

    #[test]
    fn switching_effects_makes_no_click() {
        let mut fx = Effects::default();
        let mut x = sine(200.0, 0.3, SR, 48_000 * 2);
        for (i, block) in x.chunks_mut(480).enumerate() {
            fx.process(block, Effect::ALL[(i / 25) % 7], 0.5);
        }
        // A 200 Hz tone at 0.3 moves 0.008 per sample; effects add harmonics, not jumps.
        let jump = x.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
        assert!(jump < 0.2, "{jump}");
        assert!(x.iter().all(|v| v.is_finite() && v.abs() < 3.0));
    }

    #[test]
    fn no_effect_leaves_samples_untouched() {
        let mut x = sine(300.0, 0.4, SR, 4_800);
        let before = x.clone();
        run(Effect::None, &mut x);
        assert_eq!(x, before);
    }

    #[test]
    fn whisper_has_no_pitch_and_follows_silence() {
        let mut x = sine(200.0, 0.4, SR, 48_000);
        x[24_000..].fill(0.0);
        run(Effect::Whisper, &mut x);
        assert!(x[12_000..24_000].iter().any(|v| v.abs() > 1e-4));
        assert!(x[36_000..].iter().all(|v| v.abs() < 1e-3));
    }
}
