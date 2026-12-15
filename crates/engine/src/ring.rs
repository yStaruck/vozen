//! Single producer / single consumer with a fill-level servo.
use rtrb::{Consumer, Producer, RingBuffer};

pub struct Capture(Producer<f32>);
pub struct Playback {
    rx: Consumer<f32>,
    target: usize,
    pair: Option<(f32, f32)>,
    phase: f64,
    step: f64,
}

pub fn pair(capacity: usize) -> (Capture, Playback) {
    let size = capacity.max(8);
    let (tx, rx) = RingBuffer::new(size);
    (
        Capture(tx),
        Playback {
            rx,
            target: size / 2,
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
        if level >= 2 * self.target {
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
        let error = level as f64 / self.target as f64 - 1.0;
        self.step = 1.0 + (0.005 * error).clamp(-0.001, 0.001);
    }

    /// None means silence until prefill completes again.
    pub fn sample(&mut self) -> Option<f32> {
        let (mut a, mut b) = self.pair?;
        let result = a + (b - a) * self.phase as f32;
        self.phase += self.step;
        while self.phase >= 1.0 {
            self.phase -= 1.0;
            let Ok(x) = self.rx.pop() else {
                self.pair = None;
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
