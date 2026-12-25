use std::process::ExitCode;
use vozen_core::params::EngineParams;

/// Voice settings shared by `run` and `render`.
#[derive(Debug, Default, PartialEq)]
pub struct Sound {
    gain: Option<f32>,
    auto: Option<bool>,
    noise: Option<f32>,
    gate: Option<Option<f32>>,
}

impl Sound {
    /// Read one flag. `false` means it is not a voice setting or came twice.
    pub fn read(&mut self, flag: &str, value: &str) -> Result<bool, &'static str> {
        match flag {
            "--auto" if self.auto.is_none() => {
                self.auto = Some(match value {
                    "on" => true,
                    "off" => false,
                    _ => return Err("Use --auto on ou off"),
                })
            }
            "--gain" if self.gain.is_none() => self.gain = Some(gain(value)?),
            "--noise" if self.noise.is_none() => self.noise = Some(noise(value)?),
            "--gate" if self.gate.is_none() => self.gate = Some(gate(value)?),
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub fn params(&self) -> EngineParams {
        let params = EngineParams::new();
        params.set_gain_db(self.gain.unwrap_or_default());
        params.set_auto_level(self.auto.unwrap_or_default());
        params.set_noise(self.noise.unwrap_or_default());
        params.set_gate_db(self.gate.flatten());
        params
    }
}

fn number(value: &str, range: std::ops::RangeInclusive<f32>) -> Option<f32> {
    value.parse().ok().filter(|v| range.contains(v))
}
fn gain(value: &str) -> Result<f32, &'static str> {
    number(value, -20.0..=40.0).ok_or("Ganho entre -20 e 40 dB")
}
/// Suppression strength typed as a percentage, returned from 0 to 1.
fn noise(value: &str) -> Result<f32, &'static str> {
    number(value, 0.0..=100.0)
        .map(|v| v / 100.0)
        .ok_or("Redução de ruído entre 0 e 100")
}
/// Gate threshold in dBFS; `off` turns it off.
fn gate(value: &str) -> Result<Option<f32>, &'static str> {
    if value == "off" {
        return Ok(None);
    }
    number(value, -80.0..=-20.0)
        .map(Some)
        .ok_or("Gate entre -80 e -20 dBFS, ou off")
}

#[derive(Debug, PartialEq)]
struct Options {
    input: usize,
    output: usize,
    sound: Sound,
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Options, &'static str> {
    let mut sound = Sound::default();
    let (mut input, mut output) = (None, None);
    while let Some(flag) = args.next() {
        let value = args.next().ok_or("Falta valor")?;
        match flag.as_str() {
            "--input" if input.is_none() => {
                input = Some(value.parse().map_err(|_| "Entrada inválida")?)
            }
            "--output" if output.is_none() => {
                output = Some(value.parse().map_err(|_| "Saída inválida")?)
            }
            other => {
                if !sound.read(other, &value)? {
                    return Err("Opção inválida ou repetida");
                }
            }
        }
    }
    Ok(Options {
        sound,
        input: input.ok_or("Informe --input")?,
        output: output.ok_or("Informe --output")?,
    })
}

pub fn run() -> ExitCode {
    match parse(std::env::args().skip(2))
        .map_err(String::from)
        .and_then(start)
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
#[cfg(not(windows))]
fn start(_: Options) -> Result<(), String> {
    Err("Disponível apenas no Windows".into())
}

#[cfg(windows)]
fn start(opts: Options) -> Result<(), String> {
    let params = std::sync::Arc::new(opts.sound.params());
    let meters = std::sync::Arc::<vozen_engine::live::Meters>::default();
    let list = vozen_engine::devices::list()?;
    let session = vozen_engine::live::windows::open(
        (
            opts.input,
            list.inputs.get(opts.input).ok_or("Entrada inexistente")?,
        ),
        (
            opts.output,
            list.outputs.get(opts.output).ok_or("Saída inexistente")?,
        ),
        None,
        params.clone(),
        meters.clone(),
        None,
        || false,
    )?;
    eprintln!("g 6 altera ganho, n 80 reduz ruído, p -50 liga o gate (p off desliga), b alterna bypass, q encerra.");
    let (tx, rx) = std::sync::mpsc::sync_channel(8);
    std::thread::spawn(move || {
        for line in std::io::stdin().lines() {
            let Ok(line) = line else {
                break;
            };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    while !session.failed() {
        match rx.try_recv() {
            Ok(line) => match control(&line, &params) {
                Ok(true) => return Ok(()),
                Ok(false) => {}
                Err(msg) => eprintln!("\n{msg}"),
            },
            Err(std::sync::mpsc::TryRecvError::Disconnected) => return Ok(()),
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
        eprint!(
            "\rIN [{}] OUT [{}] {} xruns {:8}",
            bar(meters.input.take().peak_db),
            bar(meters.output.take().peak_db),
            if meters.take_voice() >= 0.5 {
                "VOZ"
            } else {
                "   "
            },
            meters.xruns()
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Err("Fluxo de áudio interrompido".into())
}

#[cfg(any(windows, test))]
fn bar(db: f32) -> String {
    let n = ((db + 60.0) / 3.0).round().clamp(0.0, 20.0) as usize;
    format!("{:<20} {:>6.1} dBFS", "#".repeat(n), db)
}
#[cfg(any(windows, test))]
fn control(line: &str, p: &EngineParams) -> Result<bool, &'static str> {
    let mut words = line.split_whitespace();
    match (words.next(), words.next(), words.next()) {
        (Some("g"), Some(value), None) => p.set_gain_db(gain(value)?),
        (Some("n"), Some(value), None) => p.set_noise(noise(value)?),
        (Some("p"), Some(value), None) => p.set_gate_db(gate(value)?),
        (Some("b"), None, None) => p.set_bypass(!p.bypass()),
        (Some("q"), None, None) => return Ok(true),
        _ => return Err("Use g <dB>, n <0 a 100>, p <dBFS ou off>, b ou q"),
    }
    Ok(false)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commands() {
        let p = EngineParams::new();
        assert_eq!(control("g 6", &p), Ok(false));
        assert_eq!(control("n 80", &p), Ok(false));
        assert_eq!(p.noise(), 0.8);
        assert_eq!(control("p -50", &p), Ok(false));
        assert_eq!(p.gate_db(), Some(-50.0));
        assert_eq!(control("p off", &p), Ok(false));
        assert_eq!(p.gate_db(), None);
        for line in [
            "n 101", "p", "p -90", "n", "n NaN", "g NaN", "g 42", "g", "q 1", "b b",
        ] {
            assert!(control(line, &p).is_err());
        }
        assert_eq!(p.gain_db(), 6.0);
        assert_eq!(control("b", &p), Ok(false));
        assert!(p.bypass());
        assert_eq!(control("q", &p), Ok(true));
    }
    #[test]
    fn meter_range() {
        assert!(bar(0.0).starts_with(&"#".repeat(20)));
        assert!(!bar(-90.0).contains('#'));
    }
    #[test]
    fn indices_required() {
        assert!(parse(
            ["--input", "0", "--output", "1", "--gain", "NaN"]
                .into_iter()
                .map(String::from)
        )
        .is_err());
        assert!(parse(
            ["--output", "0", "--input", "1"]
                .into_iter()
                .map(String::from)
        )
        .is_ok());
        assert!(parse(["--input", "0"].into_iter().map(String::from)).is_err());
    }
}
