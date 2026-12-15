//! Fixed 10 ms delay at 48 kHz, regardless of host block boundaries.
pub const FRAME: usize = 480;

pub struct Framer {
    samples: [f32; FRAME],
    cursor: usize,
}

impl Default for Framer {
    fn default() -> Self {
        Self {
            samples: [0.0; FRAME],
            cursor: 0,
        }
    }
}

impl Framer {
    /// Return the previous processed frame while collecting the next input.
    /// Feed FRAME zeros to drain the tail. The caller supplies a real-time safe transform.
    pub fn process(&mut self, block: &mut [f32], mut transform: impl FnMut(&mut [f32; FRAME])) {
        for sample in block {
            std::mem::swap(sample, &mut self.samples[self.cursor]);
            self.cursor += 1;
            if self.cursor == FRAME {
                self.cursor = 0;
                transform(&mut self.samples);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_delay_including_tail() {
        for size in [1, 100, 480, 1000] {
            let mut framer = Framer::default();
            let mut data: Vec<_> = (1..=3017).map(|n| n as f32).collect();
            let original = data.clone();
            data.extend([0.; FRAME]);
            let mut calls = 0;
            for block in data.chunks_mut(size) {
                framer.process(block, |frame| {
                    calls += 1;
                    for x in frame {
                        *x *= -1.;
                    }
                });
            }
            assert_eq!(calls, data.len() / FRAME);
            assert_eq!(data[..FRAME], [0.; FRAME]);
            for (x, y) in original.iter().zip(&data[FRAME..]) {
                assert_eq!(-x, *y);
            }
        }
    }
}
