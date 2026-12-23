use std::process::ExitCode;

#[derive(Debug, PartialEq)]
struct Options {
    input: usize,
    output: usize,
    gain: f32,
    noise: f32,
}

/// Suppression strength typed as a percentage, returned from 0 to 1.
pub fn noise(value: &str) -> Result<f32, &'static str> {
    value
        .parse::<f32>()
        .ok()
        .filter(|v| (0.0..=100.0).contains(v))
        .map(|v| v / 100.0)
        .ok_or("Redução de ruído entre 0 e 100")
}

fn parse(args: impl Iterator<Item = String>) -> Result<Options, &'static str> {
    let mut args = args;
    let (mut gain, mut suppression) = (None, None);
    let (mut input, mut output) = (None, None);
    while let Some(flag) = args.next() {
        let value = args.next().ok_or("Falta valor")?;
        match flag.as_str() {
            "--gain" if gain.is_none() => {
                gain = Some(
                    value
                        .parse::<f32>()
                        .ok()
                        .filter(|v| (-20.0..=40.0).contains(v))
                        .ok_or("Ganho esperado entre -20 e 40 dB")?,
                )
            }
            "--noise" if suppression.is_none() => suppression = Some(noise(&value)?),
            "--input" if input.is_none() => {
                input = Some(value.parse().map_err(|_| "Entrada inválida")?)
            }
            "--output" if output.is_none() => {
                output = Some(value.parse().map_err(|_| "Saída inválida")?)
            }
            _ => return Err("Opção inválida ou repetida"),
        }
    }
    Ok(Options {
        gain: gain.unwrap_or_default(),
        noise: suppression.unwrap_or_default(),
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
    let params = std::sync::Arc::new(vozen_core::params::EngineParams::new());
    params.set_gain_db(opts.gain);
    params.set_noise(opts.noise);
    let meters = std::sync::Arc::<vozen_engine::live::Meters>::default();
    let session =
        vozen_engine::live::windows::open(opts.input, opts.output, params.clone(), meters.clone())?;
    eprintln!("g 6 altera ganho, n 80 reduz ruído, b alterna bypass, q encerra.");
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
            "\rIN [{}] OUT [{}] xruns {:8}",
            bar(meters.input.take().peak_db),
            bar(meters.output.take().peak_db),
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
fn control(line: &str, p: &vozen_core::params::EngineParams) -> Result<bool, &'static str> {
    let mut words = line.split_whitespace();
    match (words.next(), words.next(), words.next()) {
        (Some("g"), Some(value), None) => {
            let db = value
                .parse::<f32>()
                .ok()
                .filter(|v| (-20.0..=40.0).contains(v))
                .ok_or("Ganho entre -20 e 40 dB")?;
            p.set_gain_db(db);
        }
        (Some("n"), Some(value), None) => p.set_noise(noise(value)?),
        (Some("b"), None, None) => p.set_bypass(!p.bypass()),
        (Some("q"), None, None) => return Ok(true),
        _ => return Err("Use g <dB>, n <0 a 100>, b ou q"),
    }
    Ok(false)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commands() {
        let p = vozen_core::params::EngineParams::new();
        assert_eq!(control("g 6", &p), Ok(false));
        assert_eq!(control("n 80", &p), Ok(false));
        assert_eq!(p.noise(), 0.8);
        for line in ["n 101", "n", "n NaN", "g NaN", "g 42", "g", "q 1", "b b"] {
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
