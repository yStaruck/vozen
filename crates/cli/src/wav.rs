use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use std::{
    error::Error,
    fs::File,
    io::{BufWriter, Read, Seek, Write},
    process::ExitCode,
};
use vozen_core::{
    params::EngineParams,
    pipeline::{Pipeline, LATENCY},
};
use vozen_engine::convert::Sample;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
fn check(spec: WavSpec) -> Result<()> {
    if spec.sample_rate != 48000
        || spec.channels == 0
        || !matches!(
            (spec.sample_format, spec.bits_per_sample),
            (SampleFormat::Int, 16) | (SampleFormat::Float, 32)
        )
    {
        return Err("Use WAV PCM16 ou float32 em 48 kHz".into());
    }
    Ok(())
}

fn process<R: Read, W: Write + Seek>(
    mut reader: WavReader<R>,
    output: W,
    params: &EngineParams,
) -> Result<()> {
    let spec = reader.spec();
    check(spec)?;
    if reader.duration().checked_mul(u32::from(spec.channels)) != Some(reader.len()) {
        return Err("WAV com quadro incompleto: duração e total de amostras divergem".into());
    }
    let mut writer = WavWriter::new(
        output,
        WavSpec {
            channels: 1,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
            ..spec
        },
    )?;
    let mut voice = Pipeline::new(48000.0, params);
    let mut block = [0f32; 512];
    let mut to_skip = LATENCY;
    let mut left = reader.duration() as usize;
    while left > 0 {
        let size = left.min(block.len());
        for dest in &mut block[..size] {
            let mut sum = 0.0;
            for _ in 0..spec.channels {
                sum += match spec.sample_format {
                    SampleFormat::Int => reader
                        .samples::<i16>()
                        .next()
                        .ok_or("WAV incompleto")??
                        .to_float(),
                    SampleFormat::Float => reader
                        .samples::<f32>()
                        .next()
                        .ok_or("WAV incompleto")??
                        .to_float(),
                };
            }
            *dest = sum / spec.channels as f32;
        }
        voice.process(&mut block[..size], params);
        let skip = to_skip.min(size);
        to_skip -= skip;
        for x in &block[skip..size] {
            writer.write_sample(i16::from_float(*x))?;
        }
        left -= size;
    }
    // Drain the fixed delay so output preserves the exact input duration.
    let mut tail = [0f32; LATENCY];
    voice.process(&mut tail, params);
    for x in &tail[to_skip..] {
        writer.write_sample(i16::from_float(*x))?;
    }
    writer.finalize()?;
    Ok(())
}

fn render(args: Vec<String>) -> Result<()> {
    let [input, output, flags @ ..] = args.as_slice() else {
        return Err(
            "Uso: vozen render in.wav out.wav [--gain 6] [--auto on] [--noise 80] [--gate -50]"
                .into(),
        );
    };
    let mut sound = crate::run::Sound::default();
    for pair in flags.chunks(2) {
        match pair {
            [flag, value] if sound.read(flag, value)? => {}
            _ => return Err("Opção inválida, repetida ou sem valor".into()),
        }
    }
    let reader = WavReader::open(input)?;
    check(reader.spec())?;
    // Publish only a complete WAV. Never unlink the user-supplied destination.
    let dest = std::path::Path::new(output);
    if dest.try_exists()? {
        return Err("O destino já existe".into());
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let temp = dest.with_file_name(format!(".vozen-{}-{stamp}.part", std::process::id()));
    let file = File::create_new(&temp)?;
    let result = process(reader, BufWriter::new(file), &sound.params())
        .and_then(|()| Ok(std::fs::hard_link(&temp, dest)?));
    std::fs::remove_file(temp)?;
    result
}

pub fn run() -> ExitCode {
    match render(std::env::args().skip(2).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Falha ao renderizar: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    #[test]
    fn truncated_render_removes_output() {
        let dir = std::env::temp_dir().join(format!("wav-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let src = dir.join("in.wav");
        let dst = dir.join("out.wav");
        let mut writer = WavWriter::create(
            &src,
            WavSpec {
                channels: 1,
                sample_rate: 48000,
                bits_per_sample: 16,
                sample_format: SampleFormat::Int,
            },
        )
        .unwrap();
        writer.write_sample(1i16).unwrap();
        writer.finalize().unwrap();
        let run = || {
            render(vec![
                src.display().to_string(),
                dst.display().to_string(),
                "--gain".into(),
                "0".into(),
            ])
        };
        run().unwrap();
        assert_eq!(WavReader::open(&dst).unwrap().duration(), 1);
        assert!(run().is_err());
        assert_eq!(WavReader::open(&dst).unwrap().duration(), 1);
        std::fs::remove_file(&dst).unwrap();
        let f = File::options().write(true).open(&src).unwrap();
        f.set_len(44).unwrap();
        drop(f);
        assert!(run().is_err());
        let clean = !dst.exists();
        std::fs::write(&dst, b"old").unwrap();
        assert!(run().is_err());
        assert_eq!(std::fs::read(&dst).unwrap(), b"old");
        std::fs::remove_file(src).unwrap();
        std::fs::remove_file(dst).unwrap();
        std::fs::remove_dir(dir).unwrap();
        assert!(clean);
    }
    #[test]
    fn stereo_to_mono_with_tail() {
        let mut input = Cursor::new(Vec::new());
        let spec = WavSpec {
            channels: 2,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
        };
        let mut w = WavWriter::new(&mut input, spec).unwrap();
        for _ in 0..513 {
            w.write_sample(0i16).unwrap();
            w.write_sample(8192i16).unwrap();
        }
        w.finalize().unwrap();
        input.set_position(0);
        let mut output = Cursor::new(Vec::new());
        let params = EngineParams::new();
        params.set_gain_db(6.0);
        process(WavReader::new(input).unwrap(), &mut output, &params).unwrap();
        output.set_position(0);
        let reader = WavReader::new(output).unwrap();
        assert_eq!(reader.spec().channels, 1);
        assert_eq!(reader.duration(), 513);
        assert!(reader.into_samples::<i16>().all(|x| x.unwrap() == 8173));
    }
    #[test]
    fn offline_render_preserves_duration_and_impulse_alignment() {
        for len in [17usize, 1000] {
            let mut input = Cursor::new(Vec::new());
            let spec = WavSpec {
                channels: 1,
                sample_rate: 48000,
                bits_per_sample: 16,
                sample_format: SampleFormat::Int,
            };
            let mut w = WavWriter::new(&mut input, spec).unwrap();
            for i in 0..len {
                w.write_sample(if i == 0 { 16384i16 } else { 0i16 })
                    .unwrap();
            }
            w.finalize().unwrap();
            input.set_position(0);
            let mut output = Cursor::new(Vec::new());
            process(
                WavReader::new(input).unwrap(),
                &mut output,
                &EngineParams::new(),
            )
            .unwrap();
            output.set_position(0);
            let reader = WavReader::new(output).unwrap();
            assert_eq!(reader.duration() as usize, len);
            let samples: Vec<i16> = reader
                .into_samples()
                .map(std::result::Result::unwrap)
                .collect();
            assert_eq!(samples[0], 16384);
            assert!(samples[1..].iter().all(|&s| s == 0));
        }
    }
}
