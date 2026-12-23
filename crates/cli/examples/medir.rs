//! Measures the voice focus and the effects on files, without any audio device.
//! Usage: medir <near voice.wav> <far voice.wav> [output folder] (48 kHz mono, 16 bit)
use std::time::Instant;
use vozen_core::{
    effects::Effect,
    params::EngineParams,
    pipeline::{Pipeline, LATENCY},
    testsig::noise,
};

const SR: usize = 48_000;
const FRAME: usize = 480;

fn read(path: &str) -> Vec<f32> {
    let mut r = hound::WavReader::open(path).expect("arquivo WAV");
    assert_eq!(r.spec().sample_rate, SR as u32);
    r.samples::<i16>()
        .map(|s| f32::from(s.expect("amostra")) / 32768.0)
        .collect()
}

fn write(path: &std::path::Path, x: &[f32]) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: SR as u32,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(path, spec).expect("saida");
    for &v in x {
        w.write_sample((v.clamp(-1.0, 1.0) * 32767.0) as i16)
            .expect("amostra");
    }
}

fn db(power: f32) -> f32 {
    10.0 * power.max(1e-12).log10()
}

fn power(x: &[f32]) -> f32 {
    x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32
}

/// Scale so the frames where someone speaks average `target` dBFS.
fn level(x: &mut [f32], target: f32) {
    let loud: Vec<f32> = x.chunks(FRAME).map(power).filter(|&p| p > 1e-5).collect();
    let g = 10f32.powf((target - db(loud.iter().sum::<f32>() / loud.len() as f32)) / 20.0);
    x.iter_mut().for_each(|v| *v *= g);
}

/// A voice across the room: duller and with reflections.
fn far(x: &[f32]) -> Vec<f32> {
    let mut low = 0.0;
    let dull: Vec<f32> = x
        .iter()
        .map(|&v| {
            low += (v - low) * 0.45;
            low
        })
        .collect();
    let taps = [
        (0, 1.0),
        (617, 0.5),
        (1_361, 0.4),
        (2_287, 0.3),
        (3_791, 0.2),
    ];
    (0..dull.len())
        .map(|i| {
            taps.iter()
                .filter(|(d, _)| i >= *d)
                .map(|(d, g)| dull[i - d] * g)
                .sum()
        })
        .collect()
}

fn run(x: &[f32], p: &EngineParams) -> Vec<f32> {
    let mut chain = Pipeline::new(SR as f32, p);
    let mut out = x.to_vec();
    out.extend(std::iter::repeat_n(0.0, LATENCY));
    for block in out.chunks_mut(FRAME) {
        chain.process(block, p);
    }
    out.split_off(LATENCY)
}

/// Energy lost (dB) in the frames where `source` speaks, and the share of those frames that
/// lost more than `limit` dB.
fn lost(off: &[f32], on: &[f32], source: &[f32], limit: f32) -> (f32, f32) {
    let top = source.chunks(FRAME).map(power).fold(0.0, f32::max);
    let (mut a, mut b, mut frames, mut over) = (0.0, 0.0, 0, 0);
    for ((s, x), y) in source
        .as_chunks::<FRAME>()
        .0
        .iter()
        .zip(off.as_chunks::<FRAME>().0.iter())
        .zip(on.as_chunks::<FRAME>().0.iter())
    {
        if power(s) > top * 0.003 {
            a += power(x);
            b += power(y);
            frames += 1;
            over += usize::from(db(power(x)) - db(power(y)) > limit);
        }
    }
    (db(a) - db(b), 100.0 * over as f32 / frames.max(1) as f32)
}

fn params(focus: f32) -> EngineParams {
    let p = EngineParams::new();
    p.set_noise(0.8);
    p.set_focus(focus);
    p
}

/// Puts each source in its own track of the same length.
/// What the near and the far voice say at the same moment.
type Turn<'a> = (Option<&'a [f32]>, Option<&'a [f32]>);

fn timeline(parts: &[Turn]) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let (mut near, mut away) = (Vec::new(), Vec::new());
    for (a, b) in parts {
        let len = a.map_or(0, <[f32]>::len).max(b.map_or(0, <[f32]>::len)) + SR;
        for (track, part) in [(&mut near, a), (&mut away, b)] {
            let start = track.len();
            track.resize(start + len, 0.0);
            if let Some(part) = part {
                track[start..start + part.len()].copy_from_slice(part);
            }
        }
    }
    let mix = near
        .iter()
        .zip(&away)
        .zip(noise(0.001, near.len(), 7))
        .map(|((a, b), n)| a + b + n)
        .collect();
    (near, away, mix)
}

fn calibrate(p: &EngineParams, voice: &[f32]) -> Option<f32> {
    let mut chain = Pipeline::new(SR as f32, p);
    p.calibrate();
    let mut block = [0.0; FRAME];
    for (i, x) in voice
        .as_chunks::<FRAME>()
        .0
        .iter()
        .cycle()
        .take(520)
        .enumerate()
    {
        block.copy_from_slice(x);
        chain.process(&mut block, p);
        if p.calibration().0 == 0 && i > 0 {
            break;
        }
    }
    p.voice_ref().filter(|_| p.calibration().1)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut voice = read(&args[0]);
    level(&mut voice, -20.0);
    let other = read(&args[1]);
    let folder = args.get(2).map(std::path::PathBuf::from);

    println!("FOCO NA MINHA VOZ (fala sintetizada, sala simulada, reducao de ruido em 80%)");
    for (gap, strength, calibrated) in [
        (12.0, 0.5, true),
        (16.0, 0.5, true),
        (20.0, 0.5, true),
        (12.0, 0.8, true),
        (16.0, 0.8, true),
        (20.0, 0.8, true),
        (16.0, 0.5, false),
        (16.0, 0.8, false),
    ] {
        let mut away = far(&other);
        level(&mut away, -20.0 - gap);
        let (near, away_t, mix) = timeline(&[
            (Some(&voice), None),
            (None, Some(&away)),
            (Some(&voice), None),
            (None, Some(&away)),
        ]);
        let (off, on) = (params(0.0), params(strength));
        if calibrated {
            calibrate(&on, &voice).expect("calibracao");
        }
        let (a, b) = (run(&mix, &off), run(&mix, &on));
        let (quiet, most) = lost(&a, &b, &away_t, 10.0);
        let (loss, hurt) = lost(&a, &b, &near, 3.0);
        println!(
            "distante -{gap:.0} dB, forca {:.0}%, {}: distante baixa {quiet:.1} dB ({most:.0}% dos quadros >10 dB) | principal perde {loss:.2} dB ({hurt:.1}% dos quadros >3 dB)",
            strength * 100.0,
            if calibrated { "calibrado   " } else { "sem calibrar" },
        );
        if let (Some(dir), 16.0, 0.8, true) = (&folder, gap, strength, calibrated) {
            write(&dir.join("foco-entrada.wav"), &mix);
            write(&dir.join("foco-desligado.wav"), &a);
            write(&dir.join("foco-ligado.wav"), &b);
        }
    }

    for soft in [6.0, 10.0] {
        for strength in [0.5, 0.8] {
            let mut quiet = voice.clone();
            level(&mut quiet, -20.0 - soft);
            let (near, _, mix) = timeline(&[(Some(&quiet), None), (Some(&quiet), None)]);
            let (off, on) = (params(0.0), params(strength));
            calibrate(&on, &voice).expect("calibracao");
            let (loss, hurt) = lost(&run(&mix, &off), &run(&mix, &on), &near, 3.0);
            println!(
                "principal falando {soft:.0} dB mais baixo que na calibracao, forca {:.0}%: perde {loss:.2} dB ({hurt:.1}% dos quadros >3 dB)",
                strength * 100.0
            );
        }
    }

    let mut away = far(&other);
    level(&mut away, -36.0);
    let (near, away_t, mix) = timeline(&[(Some(&voice), Some(&away))]);
    let (off, on) = (params(0.0), params(0.8));
    calibrate(&on, &voice).expect("calibracao");
    let (a, b) = (run(&mix, &off), run(&mix, &on));
    let both: Vec<f32> = near
        .iter()
        .zip(&away_t)
        .map(|(n, f)| if f.abs() > 0.0 { *n } else { 0.0 })
        .collect();
    let (loss, _) = lost(&a, &b, &both, 3.0);
    println!("falando ao mesmo tempo (distante -16 dB): a mistura inteira baixa {loss:.2} dB, ou seja, a voz de tras continua junto");

    println!(
        "\nEFEITOS (atraso alem dos {} ms fixos, custo de processamento)",
        LATENCY / 48
    );
    let clip = &voice[..(8 * SR).min(voice.len())];
    let dry = run(clip, &EngineParams::new());
    for (effect, name) in Effect::ALL.iter().zip(Effect::NAMES) {
        let p = EngineParams::new();
        p.set_effect(*effect, 0.5);
        let start = Instant::now();
        let wet = run(clip, &p);
        let cost = 100.0 * start.elapsed().as_secs_f32() / (clip.len() as f32 / SR as f32);
        // Delay: where the loudness curve of the output best matches the dry one (1 ms steps).
        let curve = |x: &[f32]| -> Vec<f32> { x.chunks(48).map(|c| power(c).sqrt()).collect() };
        let (d, w) = (curve(&dry), curve(&wet));
        let mean = |x: &[f32]| x.iter().sum::<f32>() / x.len() as f32;
        let (md, mw) = (mean(&d), mean(&w));
        let lag = (0..60)
            .max_by(|&i, &j| {
                let score = |lag: usize| -> f32 {
                    d.iter()
                        .zip(&w[lag..])
                        .map(|(a, b)| (a - md) * (b - mw))
                        .sum()
                };
                score(i).total_cmp(&score(j))
            })
            .unwrap_or(0);
        println!(
            "{name:9} atraso +{lag:2} ms | nivel {:+.1} dB | {cost:.1}% de um nucleo",
            db(power(&wet)) - db(power(&dry)),
        );
        if let Some(dir) = &folder {
            write(&dir.join(format!("efeito-{name}.wav")), &wet);
        }
    }
    let p = params(0.8);
    p.set_low_cut(true);
    p.set_tone([2.0, 3.0, 2.0]);
    p.set_deess(0.5);
    p.set_compressor(0.6);
    let start = Instant::now();
    let studio = run(clip, &p);
    println!(
        "tudo ligado (ruido, foco, estudio): {:.1}% de um nucleo | pico {:.1} dBFS",
        100.0 * start.elapsed().as_secs_f32() / (clip.len() as f32 / SR as f32),
        20.0 * studio.iter().fold(0.0f32, |m, v| m.max(v.abs())).log10()
    );
    if let Some(dir) = &folder {
        write(&dir.join("estudio.wav"), &studio);
    }
}
