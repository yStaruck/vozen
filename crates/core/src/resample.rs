//! Fixed-ratio sample rate conversion with a windowed-sinc polyphase filter.
//! Tables and history are allocated once in `new`; `push` never allocates.

/// Zero crossings of the sinc on each side.
const HALF: usize = 24;
/// Finest ratio accepted, so an odd device rate cannot ask for a huge table.
const MAX_PHASES: usize = 640;

pub struct Resampler {
    /// `up` filters of `taps` coefficients each.
    table: Vec<f32>,
    /// The last `taps` inputs, written twice so any window is contiguous.
    history: Vec<f32>,
    taps: usize,
    cursor: usize,
    up: usize,
    down: usize,
    phase: usize,
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

impl Resampler {
    /// `None` when the pair of rates is outside what the converter supports.
    pub fn new(from: u32, to: u32) -> Option<Self> {
        if !(8_000..=192_000).contains(&from) || !(8_000..=192_000).contains(&to) {
            return None;
        }
        let (from, to) = (from as usize, to as usize);
        let div = gcd(from, to);
        let (up, down) = (to / div, from / div);
        if up > MAX_PHASES {
            return None;
        }
        // Going down, the filter stretches to cut what the new rate cannot hold.
        let cutoff = (to as f64 / from as f64).min(1.0) * 0.95;
        let half = (HALF as f64 / cutoff).ceil();
        let taps = 2 * half as usize;
        let mut table = vec![0.0; up * taps];
        for (phase, row) in table.chunks_exact_mut(taps).enumerate() {
            let mut sum = 0.0;
            let mut values = vec![0.0f64; taps];
            for (i, v) in values.iter_mut().enumerate() {
                // Distance from this input (oldest first) to the output instant.
                let t = i as f64 - (half - 1.0) - phase as f64 / up as f64;
                let x = std::f64::consts::PI * t;
                let sinc = if t == 0.0 {
                    cutoff
                } else {
                    (x * cutoff).sin() / x
                };
                // Blackman window.
                let w = (x / half).clamp(-std::f64::consts::PI, std::f64::consts::PI);
                *v = sinc * (0.42 + 0.5 * w.cos() + 0.08 * (2.0 * w).cos());
                sum += *v;
            }
            for (c, v) in row.iter_mut().zip(&values) {
                *c = (v / sum) as f32;
            }
        }
        Some(Self {
            table,
            history: vec![0.0; 2 * taps],
            taps,
            cursor: 0,
            up,
            down,
            phase: 0,
        })
    }

    /// Add one input sample and hand over the outputs that became ready (zero or more).
    pub fn push(&mut self, x: f32, mut out: impl FnMut(f32)) {
        self.history[self.cursor] = x;
        self.history[self.cursor + self.taps] = x;
        self.cursor = (self.cursor + 1) % self.taps;
        while self.phase < self.up {
            let row = &self.table[self.phase * self.taps..][..self.taps];
            let window = &self.history[self.cursor..][..self.taps];
            out(row.iter().zip(window).map(|(c, x)| c * x).sum());
            self.phase += self.down;
        }
        self.phase -= self.up;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testsig;

    fn convert(from: u32, to: u32, x: &[f32]) -> Vec<f32> {
        let mut r = Resampler::new(from, to).unwrap();
        let mut y = vec![];
        for v in x {
            r.push(*v, |s| y.push(s));
        }
        y
    }
    fn db(x: &[f32]) -> f32 {
        10.0 * (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).log10()
    }
    /// Level left after removing the best-fitting tone of that frequency.
    fn residue_db(y: &[f32], hz: f64, rate: u32) -> f32 {
        let w = std::f64::consts::TAU * hz / rate as f64;
        let (mut s, mut c) = (0.0, 0.0);
        for (i, v) in y.iter().enumerate() {
            s += *v as f64 * (w * i as f64).sin();
            c += *v as f64 * (w * i as f64).cos();
        }
        let n = y.len() as f64 / 2.0;
        let rest: Vec<f32> = y
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let t = w * i as f64;
                (*v as f64 - s / n * t.sin() - c / n * t.cos()) as f32
            })
            .collect();
        db(&rest)
    }

    #[test]
    fn tones_keep_level_and_purity() {
        for (from, to) in [
            (44100, 48000),
            (48000, 44100),
            (96000, 48000),
            (16000, 48000),
        ] {
            for hz in [100.0, 1000.0, 6000.0] {
                let x = testsig::sine(hz, 0.5, from as f32, from as usize);
                let y = convert(from, to, &x);
                assert!(y.len().abs_diff(to as usize) <= 3, "{} amostras", y.len());
                // One tenth of a second holds whole cycles of every tone.
                let mid = &y[to as usize / 2..][..to as usize / 10];
                assert!(
                    (db(mid) + 9.03).abs() < 0.1,
                    "{from}->{to} {hz}: {}",
                    db(mid)
                );
                let dirt = residue_db(mid, hz as f64, to);
                assert!(dirt < -70.0, "{from}->{to} {hz}: resíduo {dirt}");
            }
        }
    }

    #[test]
    fn going_down_removes_what_would_alias() {
        let x = testsig::sine(30000.0, 0.5, 96000.0, 96000);
        let y = convert(96000, 48000, &x);
        assert!(db(&y[4800..43200]) < -70.0);
    }

    #[test]
    fn delay_is_under_one_millisecond() {
        let mut x = vec![0.0; 4410];
        x[1000] = 1.0;
        let y = convert(44100, 48000, &x);
        let top = (0..y.len()).max_by(|a, b| y[*a].total_cmp(&y[*b])).unwrap();
        let delay = top as f32 / 48.0 - 1000.0 / 44.1;
        assert!((0.0..1.0).contains(&delay), "{delay} ms");
    }

    #[test]
    fn unusual_rates_are_refused() {
        for (a, b) in [(0, 48000), (44101, 48000), (4000, 48000), (48000, 384000)] {
            assert!(Resampler::new(a, b).is_none());
        }
    }
}
