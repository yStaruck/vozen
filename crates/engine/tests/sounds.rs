//! Real files in each format, all the same synthetic tone: 1 kHz for one second.
use std::path::{Path, PathBuf};
use vozen_core::testsig::goertzel_db;
use vozen_engine::sound::decode;

fn file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/sons")
        .join(name)
}

fn wav(rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
    let bytes = samples.len() as u32 * 2;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(channels.to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend((rate * u32::from(channels) * 2).to_le_bytes());
    out.extend((channels * 2).to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    out
}

fn temp(name: &str, bytes: &[u8]) -> PathBuf {
    let path = std::env::temp_dir().join(format!("vozen-{}-{name}", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn every_format_gives_the_same_tone_at_48_khz() {
    for name in ["tom.mp3", "tom.ogg", "tom.flac"] {
        let x = decode(&file(name)).unwrap();
        // MP3 pads the ends of the file.
        assert!(
            x.len().abs_diff(48_000) < 3000,
            "{name}: {} amostras",
            x.len()
        );
        let mid: Vec<f32> = x[20_000..24_800]
            .iter()
            .map(|v| f32::from(*v) / 32768.0)
            .collect();
        let level = goertzel_db(&mid, 1000.0, 48000.0);
        // ffmpeg makes the tone at 1/8 of full scale, doubled here: -12 dB.
        assert!((level + 12.0).abs() < 0.6, "{name}: {level} dB");
    }
}

#[test]
fn stereo_wav_is_mixed_down() {
    let samples: Vec<i16> = (0..44_100).flat_map(|_| [8000, 4000]).collect();
    let path = temp("estereo.wav", &wav(44_100, 2, &samples));
    let x = decode(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(x.len().abs_diff(48_000) <= 3);
    assert!((x[24_000] - 6000).abs() <= 2, "{}", x[24_000]);
}

#[test]
fn bad_files_explain_themselves_and_never_panic() {
    assert!(decode(&file("nao-existe.mp3")).is_err());
    let error = decode(&file("opus.ogg")).unwrap_err();
    assert!(error.contains("Formato"), "{error}");
    let good = wav(48_000, 1, &[1000; 4800]);
    let path = temp("vazio.wav", &wav(48_000, 1, &[]));
    assert!(decode(&path).is_err());
    std::fs::remove_file(path).unwrap();
    let whole = std::fs::read(file("tom.mp3")).unwrap();
    let ogg = std::fs::read(file("tom.ogg")).unwrap();
    let flac = std::fs::read(file("tom.flac")).unwrap();
    for (i, source) in [good, whole, ogg, flac].iter().enumerate() {
        for seed in 1..40usize {
            // Cut and scrambled copies: any answer is fine, except a crash.
            let mut bytes = source[..source.len() * seed / 40].to_vec();
            for k in 0..seed {
                let at = (k * 7919 + seed * 104_729) % bytes.len().max(1);
                if let Some(b) = bytes.get_mut(at) {
                    *b ^= (seed * 37 + k) as u8;
                }
            }
            let path = temp(&format!("ruim-{i}-{seed}.bin"), &bytes);
            let _ = decode(&path);
            std::fs::remove_file(path).unwrap();
        }
    }
}
