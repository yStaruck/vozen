use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use std::{
    error::Error,
    fs::File,
    io::{BufWriter, Read, Seek, Write},
    process::ExitCode,
};
use vozen_core::{chain::VoiceChain, params::EngineParams};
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

fn process<R: Read, W: Write + Seek>(mut reader: WavReader<R>, output: W, gain: f32) -> Result<()> {
    let spec = reader.spec();
    check(spec)?;
    let mut writer = WavWriter::new(
        output,
        WavSpec {
            channels: 1,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
            ..spec
        },
    )?;
    let params = EngineParams::new();
    params.set_gain_db(gain);
    let mut chain = VoiceChain::new(48000.0, &params);
    let mut block = [0f32; 512];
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
        chain.process(&mut block[..size], &params);
        for x in &block[..size] {
            writer.write_sample(i16::from_float(*x))?;
        }
        left -= size;
    }
    writer.finalize()?;
    Ok(())
}

fn render(args: Vec<String>) -> Result<()> {
    let [input, output, flag, value] = args.as_slice() else {
        return Err("Uso: vozen render in.wav out.wav --gain 6".into());
    };
    let gain = value.parse::<f32>()?;
    if flag != "--gain" || !(-20.0..=40.0).contains(&gain) {
        return Err("Use --gain entre -20 e 40 dB".into());
    }
    let reader = WavReader::open(input)?;
    check(reader.spec())?;
    let file = File::create_new(output)?;
    process(reader, BufWriter::new(file), gain)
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
        process(WavReader::new(input).unwrap(), &mut output, 6.0).unwrap();
        output.set_position(0);
        let reader = WavReader::new(output).unwrap();
        assert_eq!(reader.spec().channels, 1);
        assert_eq!(reader.duration(), 513);
        assert!(reader.into_samples::<i16>().all(|x| x.unwrap() == 8173));
    }
}
