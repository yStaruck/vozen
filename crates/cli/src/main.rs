mod run;
mod wav;
use std::process::ExitCode;
use vozen_engine::devices;

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("render") => wav::run(),
        Some("run") => run::run(),
        Some("devices") => match devices::list() {
            Ok(list) => {
                if list.inputs.is_empty() && list.outputs.is_empty() {
                    println!("Nenhum dispositivo encontrado.");
                }
                if let Some(index) = vozen_engine::cable::find_virtual_cable(&list.outputs) {
                    println!("VB-Cable detectado na saída {index}.");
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
            eprintln!("Uso: vozen devices | run --input N --output N [--gain DB] [--noise 0-100] [--gate DBFS] | render in.wav out.wav [--gain DB] [--noise 0-100] [--gate DBFS]");
            ExitCode::FAILURE
        }
    }
}
