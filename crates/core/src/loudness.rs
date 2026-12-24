//! Integrated loudness of a mono sound at 48 kHz, after ITU-R BS.1770 (K weighting, 400 ms
//! blocks and the two gates). Offline only: it allocates and reads the sound twice.

/// Direct form with the coefficients the recommendation gives for 48 kHz.
struct Section {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}
impl Section {
    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// 100 ms: blocks of 400 ms overlap by 75%.
const STEP: usize = 4800;

fn lufs(power: f64) -> f64 {
    -0.691 + 10.0 * power.max(1e-12).log10()
}

/// LUFS, or `None` for silence. Sounds shorter than 400 ms count as one block.
pub fn integrated(samples: impl Iterator<Item = f32>) -> Option<f32> {
    let mut shelf = Section {
        b: [1.53512485958697, -2.69169618940638, 1.19839281085285],
        a: [-1.69065929318241, 0.73248077421585],
        z: [0.0; 2],
    };
    let mut cut = Section {
        b: [1.0, -2.0, 1.0],
        a: [-1.99004745483398, 0.99007225036621],
        z: [0.0; 2],
    };
    let (mut steps, mut sum, mut count) = (Vec::new(), 0.0, 0);
    for x in samples {
        let y = cut.run(shelf.run(f64::from(x)));
        sum += y * y;
        count += 1;
        if count == STEP {
            steps.push(sum / STEP as f64);
            (sum, count) = (0.0, 0);
        }
    }
    let blocks: Vec<f64> = if steps.len() < 4 {
        let total = steps.len() * STEP + count;
        vec![(steps.iter().sum::<f64>() * STEP as f64 + sum) / total.max(1) as f64]
    } else {
        steps
            .windows(4)
            .map(|w| w.iter().sum::<f64>() / 4.0)
            .collect()
    };
    let mean = |floor: f64| {
        let loud = blocks.iter().filter(|p| lufs(**p) > floor);
        let (n, sum) = loud.fold((0, 0.0), |(n, s), p| (n + 1, s + p));
        (n > 0).then(|| lufs(sum / f64::from(n)))
    };
    let first = mean(-70.0)?;
    mean(first - 10.0).map(|v| v as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testsig::{noise, sine};

    #[test]
    fn reference_tone_reads_what_the_recommendation_says() {
        // A full-scale 997 Hz sine in one channel measures -3.01 LUFS.
        let tone = sine(997.0, 1.0, 48000.0, 96000);
        let got = integrated(tone.into_iter()).unwrap();
        assert!((got + 3.01).abs() < 0.05, "{got}");
        let half = sine(997.0, 0.1, 48000.0, 96000);
        let got = integrated(half.into_iter()).unwrap();
        assert!((got + 23.01).abs() < 0.05, "{got}");
    }

    #[test]
    fn pauses_do_not_make_a_sound_look_quiet() {
        let mut x = noise(0.2, 96000, 9);
        let dense = integrated(x.iter().copied()).unwrap();
        x.extend(vec![0.0; 480_000]);
        let sparse = integrated(x.into_iter()).unwrap();
        assert!((dense - sparse).abs() < 1.0, "{dense} {sparse}");
    }

    #[test]
    fn short_and_silent_sounds() {
        assert!(integrated(sine(997.0, 0.5, 48000.0, 4000).into_iter()).is_some());
        assert_eq!(integrated(vec![0.0; 96000].into_iter()), None);
        assert_eq!(integrated(std::iter::empty()), None);
    }
}
