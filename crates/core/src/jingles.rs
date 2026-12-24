//! A few sounds made by formula, so the soundpad does not start empty. Mono, 48 kHz.
use crate::testsig::noise;
use std::f32::consts::TAU;

const RATE: f32 = 48000.0;

fn seconds(t: f32) -> usize {
    (t * RATE) as usize
}

/// Adds a note: `shape` turns the phase (0 to 1) into a sample, `level` gives the envelope.
fn note(
    out: &mut [f32],
    at: f32,
    length: f32,
    pitch: impl Fn(f32) -> f32,
    shape: impl Fn(f32) -> f32,
    level: impl Fn(f32) -> f32,
) {
    let mut phase = 0.0;
    let total = seconds(length);
    for (i, x) in out.iter_mut().skip(seconds(at)).take(total).enumerate() {
        let t = i as f32 / RATE;
        // 3 ms at each end, so nothing starts or stops with a click.
        let edge = (t / 0.003).min((length - t) / 0.003).clamp(0.0, 1.0);
        *x += shape(phase) * level(t) * edge;
        phase = (phase + pitch(t) / RATE).fract();
    }
}

fn pure(p: f32) -> f32 {
    (TAU * p).sin()
}
/// A sawtooth with its first harmonics only: no aliasing.
fn brass(p: f32) -> f32 {
    (1..=9).map(|k| (TAU * p * k as f32).sin() / k as f32).sum()
}

/// Name and samples of every built-in sound.
pub fn all() -> Vec<(&'static str, Vec<f32>)> {
    let decay = |speed: f32| move |t: f32| (-t * speed).exp();
    let blank = |t: f32| vec![0.0; seconds(t)];

    let mut bell = blank(1.6);
    for (ratio, level, speed) in [(1.0, 0.5, 3.0), (2.76, 0.25, 5.0), (5.4, 0.12, 8.0)] {
        note(
            &mut bell,
            0.0,
            1.6,
            |_| 1046.5 * ratio,
            pure,
            |t| level * decay(speed)(t),
        );
    }

    let mut win = blank(1.7);
    for (i, hz) in [523.25, 659.25, 783.99, 1046.5].into_iter().enumerate() {
        let last = i == 3;
        let length = if last { 1.1 } else { 0.16 };
        let fall = decay(if last { 2.5 } else { 6.0 });
        note(
            &mut win,
            i as f32 * 0.14,
            length,
            |_| hz,
            brass,
            |t| 0.28 * fall(t),
        );
    }

    let mut wrong = blank(0.95);
    for at in [0.0, 0.32] {
        let length = if at > 0.0 { 0.55 } else { 0.24 };
        for hz in [146.8, 155.6] {
            note(&mut wrong, at, length, |_| hz, brass, |_| 0.2);
        }
    }

    let mut horn = blank(1.5);
    for (at, length) in [(0.0, 0.14), (0.2, 0.14), (0.4, 1.05)] {
        for hz in [466.2, 470.0, 587.3] {
            let bend = move |t: f32| hz * (1.0 - 0.12 * (-t * 45.0).exp());
            note(&mut horn, at, length, bend, brass, |_| 0.17);
        }
    }

    // Two drums and a cymbal, for the bad joke.
    let mut drums = blank(1.7);
    for (at, hz) in [(0.0, 190.0), (0.17, 130.0)] {
        let drop = move |t: f32| hz * (1.0 + 0.8 * (-t * 30.0).exp());
        note(&mut drums, at, 0.3, drop, pure, |t| 0.8 * decay(14.0)(t));
    }
    let mut previous = 0.0;
    let hiss = noise(0.5, seconds(1.2), 21);
    for (i, (x, n)) in drums[seconds(0.46)..].iter_mut().zip(hiss).enumerate() {
        // The difference between neighbours keeps mostly the high end.
        *x += (n - previous) * 0.8 * (-(i as f32) / RATE * 4.5).exp();
        previous = n;
    }

    let mut crickets = blank(2.4);
    for chirp in 0..3 {
        for pulse in 0..4 {
            let at = chirp as f32 * 0.8 + pulse as f32 * 0.06;
            note(
                &mut crickets,
                at,
                0.045,
                |_| 4300.0,
                pure,
                |t| 0.3 * (t * 70.0).sin().abs(),
            );
        }
    }

    vec![
        ("Plim", bell),
        ("Vitória", win),
        ("Resposta errada", wrong),
        ("Buzina", horn),
        ("Ba dum tss", drums),
        ("Grilos", crickets),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_sounds_are_audible_and_never_clip() {
        for (name, x) in all() {
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!((0.1..=1.0).contains(&peak), "{name}: pico {peak}");
            assert!(
                crate::loudness::integrated(x.iter().copied()).unwrap() > -40.0,
                "{name}"
            );
            assert!(x[0].abs() < 0.01 && x[x.len() - 1].abs() < 0.05, "{name}");
            assert!(x.len() < seconds(3.0));
        }
    }
}
