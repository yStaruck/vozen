#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Window for the engine. Every command here runs outside the audio threads.
use serde::{Deserialize, Serialize};
use std::sync::{
    mpsc::{channel, sync_channel, Sender},
    Arc, Mutex, PoisonError,
};
use tauri::State;
use vozen_core::params::EngineParams;
use vozen_engine::{
    cable, devices,
    live::{windows::open, Meters},
};

#[derive(Default)]
struct App {
    params: Arc<EngineParams>,
    running: Mutex<Option<Running>>,
}

struct Running {
    meters: Arc<Meters>,
    /// Dropping this ends the thread that owns the streams.
    _stop: Sender<()>,
    alive: Arc<()>,
}

#[derive(Serialize)]
struct Devices {
    inputs: Vec<String>,
    outputs: Vec<String>,
    cable: Option<usize>,
}

/// A device as the window saw it: the name guards against a list that changed meanwhile.
#[derive(Deserialize)]
struct Choice {
    index: usize,
    name: String,
}

#[derive(Deserialize)]
struct Settings {
    gain: f32,
    noise: f32,
    gate: Option<f32>,
    bypass: bool,
}

#[derive(Serialize)]
struct Levels {
    input: f32,
    output: f32,
    voice: f32,
    gaps: usize,
    alive: bool,
}

#[tauri::command(async)]
fn list_devices() -> Result<Devices, String> {
    let list = devices::list()?;
    Ok(Devices {
        cable: cable::find_virtual_cable(&list.outputs),
        inputs: list.inputs,
        outputs: list.outputs,
    })
}

#[tauri::command]
fn apply(app: State<App>, settings: Settings) {
    app.params.set_gain_db(settings.gain);
    app.params.set_noise(settings.noise);
    app.params.set_gate_db(settings.gate);
    app.params.set_bypass(settings.bypass);
}

#[tauri::command(async)]
fn start(app: State<App>, input: Choice, output: Choice) -> Result<(), String> {
    let mut running = app.running.lock().unwrap_or_else(PoisonError::into_inner);
    *running = None;
    let list = devices::list()?;
    let same = |names: &[String], c: &Choice| names.get(c.index) == Some(&c.name);
    if !same(&list.inputs, &input) || !same(&list.outputs, &output) {
        return Err("A lista de dispositivos mudou. Escolha de novo.".into());
    }
    let meters = Arc::<Meters>::default();
    let alive = Arc::new(());
    let (stop, stopped) = channel::<()>();
    let (tell, opened) = sync_channel(1);
    let (params, seen, guard) = (app.params.clone(), meters.clone(), alive.clone());
    std::thread::spawn(move || {
        // The streams stay on this thread from opening to closing.
        match open(input.index, output.index, params, seen) {
            Ok(session) => {
                let _ = tell.send(Ok(()));
                let tick = std::time::Duration::from_millis(100);
                while !session.failed()
                    && stopped.recv_timeout(tick) == Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                {
                }
            }
            Err(e) => {
                let _ = tell.send(Err(e));
            }
        }
        drop(guard);
    });
    opened
        .recv()
        .map_err(|_| "O motor de áudio não respondeu.")??;
    *running = Some(Running {
        meters,
        _stop: stop,
        alive,
    });
    Ok(())
}

#[tauri::command]
fn stop(app: State<App>) {
    *app.running.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

/// Levels since the last call, or `null` when the engine is off.
#[tauri::command]
fn levels(app: State<App>) -> Option<Levels> {
    let running = app.running.lock().unwrap_or_else(PoisonError::into_inner);
    running.as_ref().map(|r| Levels {
        input: r.meters.input.take().peak_db,
        output: r.meters.output.take().peak_db,
        voice: r.meters.take_voice(),
        gaps: r.meters.xruns(),
        alive: Arc::strong_count(&r.alive) > 1,
    })
}

fn main() {
    tauri::Builder::default()
        .manage(App::default())
        .invoke_handler(tauri::generate_handler![
            list_devices,
            apply,
            start,
            stop,
            levels
        ])
        .run(tauri::generate_context!())
        .expect("a janela não abriu");
}
