//! Single producer / single consumer with a fill-level servo.
use rtrb::{Consumer, Producer, RingBuffer};

pub struct Capture(Producer<f32>);
pub struct Playback {
    rx: Consumer<f32>,
    /// Fill level the servo holds, measured before each render block.
    target: usize,
    /// The target grows up to here when the output runs dry.
    max_target: usize,
    growth: usize,
    /// Samples still to play before a gap makes the target grow.
    settling: usize,
    /// The target never shrinks below the value the stream started with.
    start: usize,
    /// Clean samples needed before giving back one growth step, and how many are left.
    patience: usize,
    calm: usize,
    shrunk: bool,
    /// At this level the backlog is dropped down to the target.
    limit: usize,
    skipped: bool,
    pair: Option<(f32, f32)>,
    phase: f64,
    step: f64,
}

/// Added to the target after each gap in the output (5 ms at 48 kHz).
const GROWTH: usize = 240;
const MAX_TARGET: usize = 2400;
/// Devices ask for uneven blocks while they start (0.5 s): a gap there says nothing.
const SETTLE: usize = 24000;
/// Time without gaps before the queue gets one step shorter (60 s). It doubles every time
/// a shorter queue fails, so a machine that needs the delay keeps it.
const PATIENCE: usize = 60 * 48000;
/// Room above the target for capture blocks that arrive together (30 ms at 48 kHz).
const BURST: usize = 1440;

/// Ring for a live stream: starts with a short queue and gives up some delay only on
/// machines where it runs dry, so the same gap does not keep coming back.
///
/// Sizes are in samples at 48 kHz and follow `rate`, the rate of the output device.
pub fn live(target: usize, rate: u32) -> (Capture, Playback) {
    let scale = |n: usize| (n as u64 * rate as u64).div_ceil(48000) as usize;
    let (tx, mut rx) = pair(2 * scale(MAX_TARGET + BURST));
    rx.target = scale(target.clamp(1, MAX_TARGET));
    rx.max_target = scale(MAX_TARGET);
    rx.growth = scale(GROWTH);
    rx.settling = scale(SETTLE);
    rx.start = rx.target;
    rx.patience = scale(PATIENCE);
    rx.calm = rx.patience;
    rx.limit = rx.target + scale(BURST);
    (tx, rx)
}

pub fn pair(capacity: usize) -> (Capture, Playback) {
    let size = capacity.max(8);
    let (tx, rx) = RingBuffer::new(size);
    (
        Capture(tx),
        Playback {
            rx,
            target: size / 2,
            max_target: size / 2,
            growth: 0,
            settling: 0,
            start: size / 2,
            patience: usize::MAX,
            calm: usize::MAX,
            shrunk: false,
            limit: size / 2 * 2,
            skipped: false,
            pair: None,
            phase: 0.0,
            step: 1.0,
        },
    )
}

impl Capture {
    /// On overflow discard the new sample without blocking capture.
    pub fn push(&mut self, x: f32) -> bool {
        self.0.push(x).is_ok()
    }
}

impl Playback {
    /// Call once per render block. Correct at most 1000 ppm in either direction.
    pub fn begin_block(&mut self) {
        let mut level = self.rx.slots();
        self.skipped = level >= self.limit;
        if self.skipped {
            for _ in self.target..level {
                let _ = self.rx.pop();
            }
            self.pair = None;
            level = self.target;
        }
        if self.pair.is_none() && level >= self.target {
            self.pair = self.rx.pop().ok().zip(self.rx.pop().ok());
            self.phase = 0.0;
        }
        if self.calm == 0 {
            self.calm = self.patience;
            let step = self.growth.min(self.target - self.start);
            self.target -= step;
            self.limit -= step;
            self.shrunk |= step > 0;
        }
        let error = level as f64 / self.target as f64 - 1.0;
        self.step = 1.0 + (0.005 * error).clamp(-0.001, 0.001);
    }

    /// Samples waiting plus the current fill target.
    pub fn level(&self) -> (usize, usize) {
        (self.rx.slots(), self.target)
    }

    /// True when the last `begin_block` had to drop a backlog.
    pub fn skipped(&self) -> bool {
        self.skipped
    }

    /// None means silence until prefill completes again.
    pub fn sample(&mut self) -> Option<f32> {
        let (mut a, mut b) = self.pair?;
        let result = a + (b - a) * self.phase as f32;
        self.settling = self.settling.saturating_sub(1);
        self.calm = self.calm.saturating_sub(1);
        self.phase += self.step;
        while self.phase >= 1.0 {
            self.phase -= 1.0;
            let Ok(x) = self.rx.pop() else {
                self.pair = None;
                if self.settling > 0 {
                    return Some(result);
                }
                let grown = (self.target + self.growth).min(self.max_target);
                self.limit += grown - self.target;
                self.target = grown;
                if std::mem::take(&mut self.shrunk) {
                    self.patience = self.patience.saturating_mul(2);
                }
                self.calm = self.patience;
                return Some(result);
            };
            a = b;
            b = x;
        }
        self.pair = Some((a, b));
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clock_drift_both_directions() {
        for (source, sink) in [(48000u64, 48010u64), (48010, 48000)] {
            let (mut tx, mut rx) = pair(1920);
            let mut started = false;
            for block in 0..12000 {
                for _ in block * source / 100..(block + 1) * source / 100 {
                    assert!(tx.push(0.5));
                }
                rx.begin_block();
                if rx.pair.is_some() {
                    started = true;
                }
                for _ in block * sink / 100..(block + 1) * sink / 100 {
                    if started {
                        assert_eq!(rx.sample(), Some(0.5));
                    }
                }
            }
            assert!(started);
            assert!((250..750).contains(&rx.rx.slots()));
        }
    }

    #[test]
    fn live_queue_grows_only_after_a_gap() {
        let (mut tx, mut rx) = live(480, 48000);
        let mut play = |tx: &mut Capture, fill: usize, take: usize| {
            for _ in 0..fill {
                assert!(tx.push(0.5));
            }
            rx.begin_block();
            let silent = (0..take).filter(|_| rx.sample().is_none()).count();
            (silent, rx.level().1, rx.skipped())
        };
        // A gap while the devices start does not cost delay.
        assert_eq!(play(&mut tx, 500, 1000).1, 480);
        assert_eq!(play(&mut tx, 960, 480), (0, 480, false));
        for _ in 0..200 {
            assert_eq!(play(&mut tx, 480, 480), (0, 480, false));
        }
        // Capture stops: the output runs dry once and the target goes up 5 ms.
        let (silent, target, _) = play(&mut tx, 0, 1000);
        assert!(silent > 0);
        assert_eq!(target, 720);
        // It starts again only with the new target in the queue.
        assert_eq!(play(&mut tx, 480, 480), (480, 720, false));
        assert_eq!(play(&mut tx, 480, 480), (0, 720, false));
        // A burst is absorbed; a long backlog is dropped and reported.
        assert!(!play(&mut tx, 1440, 480).2);
        assert!(play(&mut tx, 1920, 480).2);
        for _ in 0..50 {
            play(&mut tx, 0, 6000);
            play(&mut tx, 5000, 480);
        }
        assert_eq!(rx.level().1, MAX_TARGET);
    }

    #[test]
    fn calm_gives_the_delay_back_and_a_new_gap_makes_it_wait_longer() {
        let (mut tx, mut rx) = live(480, 48000);
        let mut target = |fill: usize, take: usize, turns: usize| {
            for _ in 0..turns {
                for _ in 0..fill {
                    tx.push(0.5);
                }
                rx.begin_block();
                for _ in 0..take {
                    rx.sample();
                }
            }
            rx.level().1
        };
        let minute = 6000;
        target(960, 480, 1);
        target(480, 480, 100);
        assert_eq!(target(0, 2000, 1), 720);
        assert_eq!(target(480, 480, minute - 100), 720);
        assert_eq!(target(480, 480, 200), 480);
        assert_eq!(target(480, 480, 2 * minute), 480, "never below the start");
        assert_eq!(target(0, 2000, 1), 720);
        assert_eq!(target(480, 480, minute + 200), 720);
        assert_eq!(target(480, 480, minute), 480);
    }

    #[test]
    fn drops_stale_samples() {
        let (mut tx, mut rx) = pair(16);
        for i in 0..16 {
            assert!(tx.push(i as f32));
        }
        assert!(!tx.push(42.));
        rx.begin_block();
        assert_eq!(rx.sample(), Some(8.));
    }
    #[test]
    fn bounded_and_reprime() {
        let (mut tx, mut rx) = pair(8);
        assert_eq!(rx.sample(), None);
        for _ in 0..8 {
            assert!(tx.push(1.0));
        }
        assert!(!tx.push(1.0));
        rx.begin_block();
        for _ in 0..10 {
            rx.sample();
        }
        assert_eq!(rx.sample(), None);
        for _ in 0..4 {
            assert!(tx.push(2.0));
        }
        rx.begin_block();
        assert_eq!(rx.sample(), Some(2.0));
    }
}
