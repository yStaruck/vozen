use std::process::ExitCode;

#[derive(Debug, PartialEq)]
struct Options {
    input: usize,
    output: usize,
}

fn parse(args: impl Iterator<Item = String>) -> Result<Options, &'static str> {
    let mut args = args;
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
            _ => return Err("Opção inválida ou repetida"),
        }
    }
    Ok(Options {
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
    let session = vozen_engine::live::windows::open(opts.input, opts.output)?;
    eprintln!("Áudio ativo. Ctrl+C para parar.");
    while !session.failed() {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Err("Fluxo de áudio interrompido".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn indices_required() {
        assert!(parse(
            ["--output", "0", "--input", "1"]
                .into_iter()
                .map(String::from)
        )
        .is_ok());
        assert!(parse(["--input", "0"].into_iter().map(String::from)).is_err());
    }
}
