use std::process::ExitCode;

#[derive(Debug, PartialEq)]
struct Options {
    input: usize,
    output: usize,
    gain: f32,
}

fn parse(args: impl Iterator<Item = String>) -> Result<Options, &'static str> {
    let mut args = args;
    let mut gain = None;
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
    let meters = std::sync::Arc::<vozen_engine::live::Meters>::default();
    let session =
        vozen_engine::live::windows::open(opts.input, opts.output, params.clone(), meters.clone())?;
    eprintln!("Áudio ativo. Ctrl+C para parar.");
    while !session.failed() {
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
#[cfg(test)]
mod tests {
    use super::*;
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
