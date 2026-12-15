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
    fn irregular_blocks_keep_ten_milliseconds() {
        // Independent oracle: do not derive the expected delay from FRAME.
        let mut x: Vec<_> = (1..=1931).map(|i| i as f32).collect();
        let expected: Vec<_> = [0.; 480].into_iter().chain(x.iter().copied()).collect();
        x.extend([0.; 480]);
        let mut framer = Framer::default();
        framer.process(&mut [], |_| panic!("empty callback"));
        let mut offset = 0;
        for size in [479, 1, 481, 2, 960, 488] {
            framer.process(&mut x[offset..offset + size], |_| {});
            offset += size;
        }
        assert_eq!(offset, x.len());
        assert_eq!(x, expected);
    }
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
