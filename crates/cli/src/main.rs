mod run;
mod wav;
use std::process::ExitCode;
use vozen_engine::devices::{self, CableState};

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("render") => wav::run(),
        Some("run") => run::run(),
        Some("devices") => match devices::list() {
            Ok(list) => {
                if list.inputs.is_empty() && list.outputs.is_empty() {
                    println!("Nenhum dispositivo encontrado.");
                }
                match list.cable {
                    CableState::Ready(index) => println!("VB-Cable pronto na saída {index}."),
                    CableState::Disabled => println!("VB-Cable instalado, mas desativado."),
                    CableState::Missing => println!("VB-Cable não instalado."),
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
            eprintln!("Uso: vozen devices | run --input N --output N [--gain DB] [--noise 0-100] [--gate DBFS] | render in.wav out.wav [--gain DB] [--auto on|off] [--noise 0-100] [--gate DBFS]");
            ExitCode::FAILURE
        }
    }
}
