#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Window for the engine. Every command here runs outside the audio threads.
mod bandeja;
mod janela;
mod pads;
mod sessao;
mod vbcable;

use serde::{Deserialize, Serialize};
use std::sync::{
    mpsc::{channel, sync_channel, Sender},
    Arc, Mutex, PoisonError,
};
use std::time::Duration;
use tauri::State;
use vozen_core::{effects::Effect, params::EngineParams};
use vozen_engine::{
    cable,
    devices::{self, CableState},
    live::{windows::open, Meters},
};

const PROCESSING_MS: f32 = vozen_core::pipeline::LATENCY as f32 / 48.0;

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
    /// Installed, but turned off in Windows.
    cable_off: bool,
    /// The cable installer makes itself the default output: the PC goes silent.
    cable_is_default: bool,
    /// The microphone Windows uses, by name.
    default_input: Option<String>,
    /// Where the user hears the PC: the first guess for the phones.
    default_output: Option<usize>,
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
    auto_level: bool,
    noise: f32,
    gate: Option<f32>,
    bypass: bool,
    focus: f32,
    voice_ref: Option<f32>,
    low_cut: bool,
    tone: [f32; 3],
    deess: f32,
    compressor: f32,
    effect: String,
    intensity: f32,
    monitor: bool,
}

#[derive(Serialize)]
struct Levels {
    input: f32,
    output: f32,
    voice: f32,
    gaps: usize,
    /// Devices, queue and processing. The virtual cable adds its own on top.
    delay_ms: f32,
    /// Sounds playing now, with their progress from 0 to 1.
    playing: Vec<(u32, f32)>,
    paused: bool,
    muted: bool,
    alive: bool,
    monitor_failed: bool,
    focus_db: f32,
    effect_ms: f32,
    calibration_left: u32,
    calibration_ok: bool,
    voice_ref: Option<f32>,
}

#[tauri::command(async)]
fn list_devices() -> Result<Devices, String> {
    let list = devices::list()?;
    let cable = match list.cable {
        CableState::Ready(i) => Some(i),
        _ => None,
    };
    Ok(Devices {
        cable_off: list.cable == CableState::Disabled,
        cable_is_default: cable.is_some()
            && list.default_output.as_ref() == cable.map(|i| &list.outputs[i]),
        default_output: list
            .default_output
            .as_ref()
            .and_then(|name| list.outputs.iter().position(|o| o == name)),
        cable,
        default_input: list.default_input,
        inputs: list.inputs,
        outputs: list.outputs,
    })
}

#[tauri::command]
fn apply(app: State<App>, settings: Settings) {
    app.params.set_gain_db(settings.gain);
    app.params.set_auto_level(settings.auto_level);
    app.params.set_noise(settings.noise);
    app.params.set_gate_db(settings.gate);
    app.params.set_bypass(settings.bypass);
    app.params.set_focus(settings.focus);
    app.params.set_voice_ref(settings.voice_ref);
    app.params.set_low_cut(settings.low_cut);
    app.params.set_tone(settings.tone);
    app.params.set_deess(settings.deess);
    app.params.set_compressor(settings.compressor);
    let effect = Effect::from_name(&settings.effect).unwrap_or_default();
    app.params.set_effect(effect, settings.intensity);
    app.params.set_monitor(settings.monitor);
}

/// Learn the near voice during the next 5 seconds of audio.
#[tauri::command]
fn calibrate(app: State<App>) {
    app.params.calibrate();
}

#[tauri::command(async)]
fn start(
    app: State<App>,
    pads: State<pads::Pads>,
    input: Choice,
    output: Choice,
    monitor: Option<Choice>,
) -> Result<(), String> {
    // Pressing Ligar means wanting to be heard.
    app.params.set_muted(false);
    let meters = Arc::<Meters>::default();
    let alive = Arc::new(());
    let (stop, stopped) = channel::<()>();
    let (tell, opened) = sync_channel(0);
    let (params, seen, guard) = (app.params.clone(), meters.clone(), alive.clone());
    // Publish the stop handle before waiting, so stop can cancel an opening.
    *app.running.lock().unwrap_or_else(PoisonError::into_inner) = Some(Running {
        meters,
        _stop: stop,
        alive: alive.clone(),
    });
    let mixer = pads.connect();
    std::thread::spawn(move || {
        // The streams stay on this thread from opening to closing.
        match open(
            (input.index, &input.name),
            (output.index, &output.name),
            monitor.as_ref().map(|m| (m.index, &m.name)),
            params,
            seen,
            Some(mixer),
            || stopped.try_recv() != Err(std::sync::mpsc::TryRecvError::Empty),
        ) {
            Ok(session) => {
                // A late session is dropped immediately if the caller timed out.
                if tell.send(Ok(())).is_err() {
                    return;
                }
                let tick = Duration::from_millis(100);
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
    finish_open(&app, &alive, opened, Duration::from_secs(10))
}

fn finish_open(
    app: &App,
    alive: &Arc<()>,
    opened: std::sync::mpsc::Receiver<Result<(), String>>,
    timeout: Duration,
) -> Result<(), String> {
    let result = opened
        .recv_timeout(timeout)
        .unwrap_or_else(|_| Err("O motor de áudio não respondeu. Tente de novo.".into()));
    let mut running = app.running.lock().unwrap_or_else(PoisonError::into_inner);
    if !running
        .as_ref()
        .is_some_and(|r| Arc::ptr_eq(&r.alive, alive))
    {
        return Err("Abertura cancelada.".into());
    }
    if result.is_err() {
        *running = None;
    }
    result
}

/// Turns the cable on without changing the default devices. An error means doing it by hand.
#[tauri::command(async)]
fn enable_cable() -> Result<bool, String> {
    cable::enable()
}

/// Opens the Windows sound page, or the classic panel on its playback tab. Fixed addresses.
#[tauri::command]
fn sound_settings(classic: bool) -> Result<(), String> {
    let (program, page) = if classic {
        ("control", "mmsys.cpl,,0")
    } else {
        ("explorer", "ms-settings:sound")
    };
    std::process::Command::new(program)
        .arg(page)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Works with any program in front. Discord already uses Ctrl+Shift+M.
pub const MUTE: &str = "ctrl+alt+m";

/// Turns a shortcut of the app itself on or off. Another program may already own it.
#[tauri::command]
fn app_shortcut(app: tauri::AppHandle, which: &str, on: bool) -> Result<(), String> {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    let (key, name) = match which {
        "mute" => (MUTE, "Ctrl+Alt+M"),
        _ => (pads::STOP, "Ctrl+Alt+P"),
    };
    let keys = app.global_shortcut();
    if keys.is_registered(key) == on {
        return Ok(());
    }
    if on {
        keys.register(key)
    } else {
        keys.unregister(key)
    }
    .map_err(|_| format!("Outro programa já usa {name}."))
}

#[tauri::command]
fn mute(app: State<App>, on: bool) {
    app.params.set_muted(on);
}

#[tauri::command]
fn stop(app: State<App>, pads: State<pads::Pads>) {
    pads.disconnect();
    *app.running.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

/// Levels since the last call, or `null` when the engine is off.
#[tauri::command]
fn levels(app: State<App>, pads: State<pads::Pads>) -> Option<Levels> {
    let running = app.running.lock().unwrap_or_else(PoisonError::into_inner);
    running.as_ref().map(|r| Levels {
        input: r.meters.input.take().peak_db,
        output: r.meters.output.take().peak_db,
        voice: r.meters.take_voice(),
        gaps: r.meters.xruns(),
        delay_ms: r.meters.delay_ms() + PROCESSING_MS,
        muted: app.params.muted(),
        playing: pads.playing(),
        paused: pads.paused(),
        monitor_failed: r
            .meters
            .monitor_failed
            .load(std::sync::atomic::Ordering::Relaxed),
        alive: Arc::strong_count(&r.alive) > 1,
        focus_db: app.params.focus_db(),
        effect_ms: app.params.effect_delay() / 48.0,
        calibration_left: app.params.calibration().0,
        calibration_ok: app.params.calibration().1,
        voice_ref: app.params.voice_ref(),
    })
}

#[test]
fn timeout_rejects_late_open_and_preserves_replacement() {
    let app = App::default();
    let alive = Arc::new(());
    let install = |id| {
        let (stop, stopped) = channel();
        *app.running.lock().unwrap() = Some(Running {
            meters: Arc::default(),
            _stop: stop,
            alive: id,
        });
        stopped
    };
    let stopped = install(alive.clone());
    let (tell, opened) = sync_channel(0);
    assert!(finish_open(&app, &alive, opened, Duration::ZERO).is_err());
    assert!(tell.send(Ok(())).is_err());
    assert_eq!(
        stopped.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    );
    let current = install(Arc::new(()));
    let (tell, opened) = channel();
    tell.send(Ok(())).unwrap();
    assert!(finish_open(&app, &alive, opened, Duration::ZERO).is_err());
    assert_eq!(
        current.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Empty)
    );
}

/// The sound library, its shortcuts and files dropped on the window.
fn open_pads(app: &tauri::App) -> tauri::Result<()> {
    use tauri::{DragDropEvent, Manager, WindowEvent};
    let dir = match std::env::var_os("VOZEN_DIR") {
        Some(dir) => dir.into(),
        None => app.path().app_data_dir()?.join("sons"),
    };
    app.manage(pads::Pads::open(dir));
    let handle = app.handle().clone();
    std::thread::spawn(move || {
        pads::register_all(&handle);
        handle.state::<pads::Pads>().warm_up();
    });
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    let page = window.clone();
    window.on_window_event(move |event| {
        let WindowEvent::DragDrop(drag) = event else {
            return;
        };
        let over = matches!(
            drag,
            DragDropEvent::Enter { .. } | DragDropEvent::Over { .. }
        );
        if !matches!(drag, DragDropEvent::Over { .. }) {
            let _ = page.eval(format!("window.vozen?.dragging({over})"));
        }
        if let DragDropEvent::Drop { paths, .. } = drag {
            let (page, paths) = (page.clone(), paths.clone());
            std::thread::spawn(move || {
                let result = pads::import(&page.state::<pads::Pads>(), paths);
                if let Ok(json) = serde_json::to_string(&result) {
                    let _ = page.eval(format!("window.vozen?.imported({json})"));
                }
            });
        }
    });
    Ok(())
}

/// Tells the page when a device comes, goes or changes, for as long as the app runs.
fn watch_devices(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let (tell, changed) = channel();
        let Ok(_watch) = cable::watch(move || {
            let _ = tell.send(());
        }) else {
            return;
        };
        while changed.recv().is_ok() {
            // One plug raises several notices: wait until they stop.
            while changed.recv_timeout(Duration::from_millis(400)).is_ok() {}
            if let Some(window) = tauri::Manager::get_webview_window(&app, "main") {
                let _ = window.eval("window.vozen?.devicesChanged()");
            }
        }
    });
}

fn main() {
    tauri::Builder::default()
        // First plugin: a second copy would send the voice to the same output twice.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            bandeja::mostrar(app);
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state != tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        return;
                    }
                    let pads = tauri::Manager::state::<pads::Pads>(app);
                    if let Some(id) = pads.for_key(shortcut) {
                        // Reading a long sound from disk must not hold the window.
                        let app = app.clone();
                        std::thread::spawn(move || {
                            let _ = tauri::Manager::state::<pads::Pads>(&app).play(id);
                        });
                        return;
                    }
                    if pads::STOP.parse().is_ok_and(|s| shortcut == &s) {
                        pads.stop_all();
                        return;
                    }
                    let state = tauri::Manager::state::<App>(app);
                    let running = state.running.lock().unwrap_or_else(PoisonError::into_inner);
                    if running.is_some() {
                        state.params.set_muted(!state.params.muted());
                    }
                })
                .build(),
        )
        .manage(App::default())
        .manage(sessao::Session::default())
        .setup(|app| {
            janela::setup(app, (1200.0, 780.0), (400.0, 520.0))?;
            // Sem bandeja, o X volta a fechar o app de verdade.
            let _ = bandeja::setup(app, "Vozen");
            watch_devices(app.handle().clone());
            open_pads(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_devices,
            apply,
            calibrate,
            start,
            stop,
            mute,
            app_shortcut,
            pads::pads_list,
            pads::pads_options,
            pads::pads_pick,
            pads::pads_play,
            pads::pads_stop,
            pads::pads_pause,
            pads::pads_update,
            pads::pads_remove,
            pads::pads_wave,
            pads::pads_audio,
            pads::pads_record,
            pads::pads_record_end,
            levels,
            sound_settings,
            enable_cable,
            vbcable::cable_bundled,
            vbcable::install_cable,
            vbcable::cable_site,
            janela::window_prefs,
            janela::janela_acao,
            janela::janela_encaixe,
            bandeja::bandeja_estado,
            sessao::session_start,
            sessao::session_end,
            sessao::session_folder,
            sessao::session_list,
            sessao::session_play,
            sessao::session_rename,
            sessao::session_remove
        ])
        .build(tauri::generate_context!())
        .expect("a janela não abriu")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                use tauri::Manager;
                let _ = sessao::finish(&app.state::<sessao::Session>(), &app.state::<pads::Pads>());
            }
        });
}
