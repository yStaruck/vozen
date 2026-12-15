use std::process::ExitCode;
use vozen_engine::devices;

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("devices") => match devices::list() {
            Ok(list) => {
                if list.inputs.is_empty() && list.outputs.is_empty() {
                    println!("Nenhum dispositivo encontrado.");
                }
                for line in list.lines() {
                    println!("{line}");
                }
                ExitCode::SUCCESS
            }
            Err(message) => {
                eprintln!("{message}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("Uso: vozen devices");
            ExitCode::FAILURE
        }
    }
}
