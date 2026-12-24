//! Shows the state of the virtual cable. `--ativar` turns it on, `--observar` waits for changes.
#[cfg(windows)]
fn main() -> Result<(), String> {
    use vozen_engine::cable;
    let show = || -> Result<(), String> {
        let all = cable::endpoints()?;
        for e in all.iter().filter(|e| e.interface.contains("VB-Audio")) {
            println!("{:?} saída={} {} {}", e.state, e.playback, e.name, e.id);
        }
        let default = vozen_engine::devices::list()?.default_output;
        println!("{:?}, saída padrão: {default:?}", cable::classify(&all));
        Ok(())
    };
    show()?;
    match std::env::args().nth(1).as_deref() {
        Some("--ativar") => {
            println!("ativar: {:?}", cable::enable());
            show()
        }
        Some("--observar") => {
            let _watch = cable::watch(|| println!("mudou"))?;
            std::thread::sleep(std::time::Duration::from_secs(15));
            Ok(())
        }
        _ => Ok(()),
    }
}
#[cfg(not(windows))]
fn main() {}
