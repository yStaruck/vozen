//! Soundpad library: sounds on disk, global shortcuts, recording and what the page may ask.
//! Every file is copied (already converted) into the app folder, so moving or deleting the
//! original changes nothing, and the page never handles a path.
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Mutex, MutexGuard, PoisonError,
    },
    thread::JoinHandle,
};
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut};
use vozen_core::{jingles, loudness};
use vozen_engine::{
    pad::{self, Clip, Mixer, PadParams, Remote, Samples},
    record, sound,
};

const RATE: f64 = 48_000.0;
/// Sounds are brought to about the level of a clear voice.
const TARGET_LUFS: f32 = -18.0;
/// Decoded sounds kept in memory, so a shortcut plays at once (150 MB).
const CACHE: usize = 75_000_000;
const MAX_SOUNDS: usize = 2000;
/// Stops every sound, with any program in front.
pub const STOP: &str = "ctrl+alt+p";

#[derive(Clone, Serialize, Deserialize)]
pub struct Sound {
    id: u32,
    name: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    favorite: bool,
    #[serde(default)]
    hotkey: Option<String>,
    /// In dB, on top of the automatic level.
    #[serde(default)]
    volume: f32,
    /// Seconds.
    start: f64,
    end: f64,
    #[serde(default)]
    fade_in: f64,
    #[serde(default)]
    fade_out: f64,
    #[serde(default)]
    repeat: bool,
    #[serde(default)]
    duration: f64,
    #[serde(default)]
    lufs: Option<f32>,
    #[serde(default)]
    peak: f32,
    /// Drawn on the card: the peak of each slice of the chosen part, from 0 to 255.
    #[serde(default)]
    outline: Vec<u8>,
}

fn outline(samples: &[i16], slices: usize) -> Vec<u8> {
    let slices = slices.min(samples.len());
    let edge = |i: usize| i * samples.len() / slices;
    let peak = |i| {
        samples[edge(i)..edge(i + 1)]
            .iter()
            .map(|s| s.unsigned_abs())
    };
    (0..slices)
        .map(|i| (peak(i).max().unwrap_or(0) / 129).min(255) as u8)
        .collect()
}

impl Sound {
    fn range(&self) -> [usize; 2] {
        [self.start, self.end].map(|t| (t * RATE).round() as usize)
    }

    /// Linear gain: the automatic level (never pushing peaks over full scale) and the slider.
    fn gain(&self, level: bool) -> f32 {
        let auto = match self.lufs {
            Some(lufs) if level => {
                let room = -20.0 * self.peak.max(1e-3).log10();
                (TARGET_LUFS - lufs).min(room)
            }
            _ => 0.0,
        };
        10f32.powf((auto + self.volume) / 20.0)
    }

    /// The page is not trusted with ranges: everything is brought back inside the sound.
    fn tidy(&mut self) {
        let number = |v: f64, max: f64| {
            if v.is_finite() {
                v.clamp(0.0, max)
            } else {
                0.0
            }
        };
        self.name = clean(&self.name, 60);
        if self.name.is_empty() {
            self.name = "Sem nome".into();
        }
        self.category = clean(&self.category, 30);
        self.volume = if self.volume.is_finite() {
            self.volume.clamp(-30.0, 12.0)
        } else {
            0.0
        };
        self.start = number(self.start, (self.duration - 0.02).max(0.0));
        self.end = number(self.end, self.duration).max((self.start + 0.02).min(self.duration));
        let length = self.end - self.start;
        self.fade_in = number(self.fade_in, length.min(10.0));
        self.fade_out = number(self.fade_out, length.min(10.0));
    }

    fn measure(&mut self, samples: &[i16]) {
        let [start, end] = self.range();
        let part = &samples[start.min(samples.len())..end.min(samples.len())];
        let float = |x: &i16| f32::from(*x) / 32768.0;
        self.lufs = loudness::integrated(part.iter().map(float));
        self.peak = part.iter().map(float).fold(0.0, |m, x| m.max(x.abs()));
        self.outline = outline(part, 48);
    }
}

fn clean(text: &str, max: usize) -> String {
    let plain: String = text.chars().filter(|c| !c.is_control()).collect();
    plain.trim().chars().take(max).collect()
}

#[derive(Default, Serialize, Deserialize)]
struct Library {
    next: u32,
    /// The built-in sounds come once: deleting them is final.
    seeded: bool,
    sounds: Vec<Sound>,
}

#[derive(Clone, Copy, PartialEq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Audience {
    #[default]
    Both,
    Others,
    Me,
}

#[derive(Clone, Default, Deserialize)]
pub struct Options {
    audience: Audience,
    /// 0 to 1.
    others: f32,
    me: f32,
    duck_db: f32,
    alone: bool,
    level: bool,
}

/// What was heard, and the tap to give back when it was the voice.
type Take = (Result<Vec<f32>, String>, Option<rtrb::Consumer<f32>>);

struct Recording {
    done: Arc<AtomicBool>,
    thread: JoinHandle<Take>,
    session: usize,
}

#[derive(Default)]
pub struct Pads {
    dir: PathBuf,
    library: Mutex<Library>,
    cache: Mutex<HashMap<u32, Samples>>,
    /// Shortcut id to sound id.
    keys: Mutex<HashMap<u32, u32>>,
    options: Mutex<Options>,
    params: Arc<PadParams>,
    /// Only while the engine runs, with the number of the session.
    remote: Mutex<(usize, Option<Remote>)>,
    recording: Mutex<Option<Recording>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn write_wav(path: &Path, samples: &[i16]) -> std::io::Result<()> {
    let bytes = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + bytes as usize);
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend(48_000u32.to_le_bytes());
    out.extend(96_000u32.to_le_bytes());
    out.extend(b"\x02\0\x10\0data");
    out.extend(bytes.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    replace(path, &out)
}

/// Reads only what `write_wav` made.
fn read_wav(path: &Path) -> Option<Vec<i16>> {
    let bytes = std::fs::read(path).ok()?;
    let data = bytes.strip_prefix(b"RIFF").and(bytes.get(44..))?;
    let (pairs, _) = data.as_chunks::<2>();
    Some(pairs.iter().map(|b| i16::from_le_bytes(*b)).collect())
}

/// The old file stays whole until the new one is complete.
fn replace(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let part = path.with_extension("parte");
    std::fs::write(&part, bytes)?;
    std::fs::rename(part, path)
}

impl Pads {
    pub fn open(dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        let read = |name: &str| -> Option<Library> {
            serde_json::from_slice(&std::fs::read(dir.join(name)).ok()?).ok()
        };
        let mut library = read("sons.json")
            .or_else(|| read("sons.anterior.json"))
            .unwrap_or_default();
        library.sounds.iter_mut().for_each(Sound::tidy);
        let top = library.sounds.iter().map(|s| s.id).max().unwrap_or(0);
        library.next = library.next.max(top + 1);
        let pads = Self {
            dir,
            library: Mutex::new(library),
            ..Self::default()
        };
        if !std::mem::replace(&mut lock(&pads.library).seeded, true) {
            for (name, samples) in jingles::all() {
                let _ = pads.add(name, "Do Vozen", sound::pack(&samples), None);
            }
        }
        pads
    }

    fn file(&self, id: u32) -> PathBuf {
        self.dir.join(format!("{id}.wav"))
    }

    fn save(&self, library: &Library) -> Result<(), String> {
        let path = self.dir.join("sons.json");
        let text = serde_json::to_vec_pretty(library).map_err(|e| e.to_string())?;
        let _ = std::fs::copy(&path, self.dir.join("sons.anterior.json"));
        replace(&path, &text).map_err(|_| "Não consegui salvar a lista de sons.".into())
    }

    fn add(
        &self,
        name: &str,
        category: &str,
        samples: Vec<i16>,
        range: Option<[f64; 2]>,
    ) -> Result<Sound, String> {
        let duration = samples.len() as f64 / RATE;
        let [start, end] = range.unwrap_or([0.0, duration]);
        let mut library = lock(&self.library);
        if library.sounds.len() >= MAX_SOUNDS {
            return Err(format!("O limite é de {MAX_SOUNDS} sons."));
        }
        let mut sound = Sound {
            id: library.next.max(1),
            name: name.into(),
            category: category.into(),
            favorite: false,
            hotkey: None,
            volume: 0.0,
            start,
            end,
            fade_in: 0.0,
            fade_out: 0.0,
            repeat: false,
            duration,
            lufs: None,
            peak: 0.0,
            outline: Vec::new(),
        };
        sound.tidy();
        sound.measure(&samples);
        write_wav(&self.file(sound.id), &samples)
            .map_err(|_| "Não consegui guardar o som no disco.")?;
        library.next = sound.id + 1;
        library.sounds.push(sound.clone());
        self.save(&library)?;
        self.remember(sound.id, samples.into());
        Ok(sound)
    }

    fn remember(&self, id: u32, samples: Samples) {
        let mut cache = lock(&self.cache);
        let used: usize = cache.values().map(|s| s.len()).sum();
        if used + samples.len() <= CACHE {
            cache.insert(id, samples);
        }
    }

    fn samples(&self, id: u32) -> Result<Samples, String> {
        if let Some(found) = lock(&self.cache).get(&id) {
            return Ok(found.clone());
        }
        let read =
            read_wav(&self.file(id)).ok_or("O arquivo deste som sumiu da pasta do Vozen.")?;
        let samples: Samples = read.into();
        self.remember(id, samples.clone());
        Ok(samples)
    }

    /// Reads the library ahead of time, shortest sounds first.
    pub fn warm_up(&self) {
        let mut all: Vec<_> = lock(&self.library)
            .sounds
            .iter()
            .map(|s| (s.id, s.duration))
            .collect();
        all.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (id, _) in all {
            if lock(&self.cache).values().map(|s| s.len()).sum::<usize>() >= CACHE * 9 / 10 {
                break;
            }
            let _ = self.samples(id);
        }
    }

    fn find(&self, id: u32) -> Result<Sound, String> {
        let library = lock(&self.library);
        let found = library.sounds.iter().find(|s| s.id == id).cloned();
        found.ok_or_else(|| "Este som não existe mais.".into())
    }

    /// Mixer for a session that is starting. The previous one ends here.
    pub fn connect(&self) -> Mixer {
        let (remote, mixer) = pad::pair(self.params.clone());
        self.params.set_paused(false);
        let mut slot = lock(&self.remote);
        *slot = (slot.0 + 1, Some(remote));
        mixer
    }

    pub fn disconnect(&self) {
        lock(&self.remote).1 = None;
    }

    /// Starts handing over what the others hear, with the number of the engine session.
    pub fn begin_mix(&self) -> Option<(usize, rtrb::Consumer<f32>)> {
        let mut slot = lock(&self.remote);
        let rx = slot.1.as_mut()?.begin_mix()?;
        Some((slot.0, rx))
    }

    pub fn end_mix(&self, engine: usize, rx: rtrb::Consumer<f32>) {
        let mut slot = lock(&self.remote);
        // A newer engine session has a queue of its own.
        if let (true, Some(remote)) = (slot.0 == engine, &mut slot.1) {
            remote.end_mix(rx);
        }
    }

    pub fn playing(&self) -> Vec<(u32, f32)> {
        let mut slot = lock(&self.remote);
        slot.1.as_mut().map_or_else(Vec::new, |r| {
            r.collect();
            r.playing()
        })
    }

    pub fn paused(&self) -> bool {
        self.params.paused()
    }

    pub fn play(&self, id: u32) -> Result<(), String> {
        let sound = self.find(id)?;
        let samples = self.samples(id)?;
        let options = lock(&self.options).clone();
        let mut slot = lock(&self.remote);
        let remote = slot.1.as_mut().ok_or("Ligue o Vozen para tocar os sons.")?;
        // A repeating sound has no end of its own: the same key turns it off.
        if sound.repeat && remote.playing().iter().any(|p| p.0 == id) {
            remote.stop(id);
            return Ok(());
        }
        let fades = [sound.fade_in, sound.fade_out].map(|t| (t * RATE) as usize);
        let gain = sound.gain(options.level);
        let clip = Clip::new(samples, sound.range(), fades, gain, sound.repeat)
            .ok_or("Este som está vazio.")?;
        self.params.set_paused(false);
        remote.play(id, clip, options.alone);
        Ok(())
    }

    pub fn stop_all(&self) {
        if let Some(remote) = &mut lock(&self.remote).1 {
            remote.stop_all();
        }
        self.params.set_paused(false);
    }

    /// The sound of a pressed shortcut.
    pub fn for_key(&self, shortcut: &Shortcut) -> Option<u32> {
        lock(&self.keys).get(&shortcut.id()).copied()
    }
}

/// A key alone would stop working in every other program, so only keys that nobody types
/// text with may go without Ctrl, Alt or Shift+something.
fn parse(text: &str) -> Result<Shortcut, String> {
    let shortcut: Shortcut = text.parse().map_err(|_| "Tecla não aceita como atalho.")?;
    let name = format!("{:?}", shortcut.key);
    let free = name.starts_with("Numpad")
        || name.starts_with("Media")
        || (name.starts_with('F') && name[1..].parse::<u8>().is_ok())
        || matches!(shortcut.key, Code::Pause | Code::ScrollLock | Code::Insert);
    let strong = Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER;
    if !free && !shortcut.mods.intersects(strong) {
        return Err("Use Ctrl ou Alt junto, ou uma tecla F1 a F24 ou do teclado numérico.".into());
    }
    let taken = [crate::MUTE, STOP]
        .iter()
        .filter_map(|k| k.parse::<Shortcut>().ok());
    if taken.into_iter().any(|k| k.id() == shortcut.id()) {
        return Err("Esse atalho já é do próprio Vozen.".into());
    }
    Ok(shortcut)
}

/// Turns on the shortcuts saved in the library. Those another program holds stay off.
pub fn register_all(app: &AppHandle) {
    let pads = app.state::<Pads>();
    let wanted: Vec<_> = lock(&pads.library)
        .sounds
        .iter()
        .filter_map(|s| Some((s.id, parse(s.hotkey.as_deref()?).ok()?)))
        .collect();
    for (id, shortcut) in wanted {
        if app.global_shortcut().register(shortcut).is_ok() {
            lock(&pads.keys).insert(shortcut.id(), id);
        }
    }
}

fn set_key(app: &AppHandle, pads: &Pads, id: u32, text: Option<&str>) -> Result<(), String> {
    let old = pads.find(id)?.hotkey.and_then(|k| parse(&k).ok());
    let new = text.map(parse).transpose()?;
    let on = |k: &Shortcut| lock(&pads.keys).get(&k.id()).copied();
    if new.map(|k| k.id()) == old.map(|k| k.id()) && new.as_ref().and_then(on).is_some() {
        return Ok(());
    }
    if let Some(k) = &new {
        if let Some(other) = on(k).filter(|other| *other != id) {
            let name = pads.find(other)?.name;
            return Err(format!("Esse atalho já toca “{name}”."));
        }
        app.global_shortcut()
            .register(*k)
            .map_err(|_| "Outro programa já usa esse atalho.")?;
        lock(&pads.keys).insert(k.id(), id);
    }
    if let Some(k) = old.filter(|k| on(k) == Some(id) && new.map(|n| n.id()) != Some(k.id())) {
        let _ = app.global_shortcut().unregister(k);
        lock(&pads.keys).remove(&k.id());
    }
    Ok(())
}

#[derive(Default, Serialize)]
pub struct Imported {
    added: Vec<Sound>,
    failed: Vec<(String, String)>,
}

/// Files, or folders one level deep: the folder name becomes the category.
pub fn import(pads: &Pads, paths: Vec<PathBuf>) -> Imported {
    let known = |p: &Path| {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or_default();
        sound::EXTENSIONS.contains(&ext.to_lowercase().as_str())
    };
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() {
            let category = path.file_name().map(|n| n.to_string_lossy().into_owned());
            let inside = std::fs::read_dir(&path).into_iter().flatten().flatten();
            let mut inside: Vec<_> = inside.map(|e| e.path()).filter(|p| known(p)).collect();
            inside.sort();
            files.extend(inside.into_iter().map(|p| (p, category.clone())));
        } else {
            files.push((path, None));
        }
    }
    let mut result = Imported::default();
    for (path, category) in files {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        // A broken file must not take the app down with it.
        let read = std::panic::catch_unwind(|| sound::decode(&path))
            .unwrap_or_else(|_| Err("O arquivo está danificado.".into()));
        let added = read.and_then(|s| pads.add(&name, &category.unwrap_or_default(), s, None));
        match added {
            Ok(sound) => result.added.push(sound),
            Err(why) => result.failed.push((name.into_owned(), why)),
        }
    }
    result
}

#[derive(Serialize)]
pub struct Shown {
    sounds: Vec<Sound>,
    /// Sounds whose shortcut another program is holding.
    blocked: Vec<u32>,
}

#[tauri::command]
pub fn pads_list(pads: State<Pads>) -> Shown {
    let sounds = lock(&pads.library).sounds.clone();
    let on: Vec<u32> = lock(&pads.keys).values().copied().collect();
    Shown {
        blocked: sounds
            .iter()
            .filter(|s| s.hotkey.is_some() && !on.contains(&s.id))
            .map(|s| s.id)
            .collect(),
        sounds,
    }
}

#[tauri::command]
pub fn pads_options(pads: State<Pads>, options: Options) {
    let side = |on: bool, v: f32| if on { v } else { 0.0 };
    pads.params.set(
        side(options.audience != Audience::Me, options.others),
        side(options.audience != Audience::Others, options.me),
        options.duck_db,
    );
    *lock(&pads.options) = options;
}

#[tauri::command(async)]
pub fn pads_pick(window: WebviewWindow, pads: State<Pads>) -> Imported {
    let picked = rfd::FileDialog::new()
        .set_parent(&window)
        .set_title("Escolha os sons")
        .add_filter("Sons", &sound::EXTENSIONS)
        .pick_files();
    import(&pads, picked.unwrap_or_default())
}

#[tauri::command(async)]
pub fn pads_play(pads: State<Pads>, id: u32) -> Result<(), String> {
    pads.play(id)
}

#[tauri::command]
pub fn pads_stop(pads: State<Pads>, id: Option<u32>) {
    match id {
        None => pads.stop_all(),
        Some(id) => {
            if let Some(remote) = &mut lock(&pads.remote).1 {
                remote.stop(id);
            }
        }
    }
}

#[tauri::command]
pub fn pads_pause(pads: State<Pads>, on: bool) {
    pads.params.set_paused(on);
}

/// Saves the changes and gives back the sound as it was stored.
#[tauri::command(async)]
pub fn pads_update(app: AppHandle, pads: State<Pads>, sound: Sound) -> Result<Sound, String> {
    let old = pads.find(sound.id)?;
    let mut new = Sound {
        duration: old.duration,
        lufs: old.lufs,
        peak: old.peak,
        outline: old.outline.clone(),
        ..sound
    };
    new.tidy();
    set_key(&app, &pads, new.id, new.hotkey.as_deref())?;
    if new.range() != old.range() {
        new.measure(&pads.samples(new.id)?);
    }
    let mut library = lock(&pads.library);
    if let Some(slot) = library.sounds.iter_mut().find(|s| s.id == new.id) {
        *slot = new.clone();
    }
    pads.save(&library)?;
    Ok(new)
}

#[tauri::command(async)]
pub fn pads_remove(app: AppHandle, pads: State<Pads>, id: u32) -> Result<(), String> {
    set_key(&app, &pads, id, None)?;
    if let Some(remote) = &mut lock(&pads.remote).1 {
        remote.stop(id);
    }
    let mut library = lock(&pads.library);
    library.sounds.retain(|s| s.id != id);
    pads.save(&library)?;
    lock(&pads.cache).remove(&id);
    let _ = std::fs::remove_file(pads.file(id));
    Ok(())
}

/// The outline of the whole sound: the peak of each slice, from 0 to 255.
#[tauri::command(async)]
pub fn pads_wave(pads: State<Pads>, id: u32, slices: usize) -> Result<Vec<u8>, String> {
    let samples = pads.samples(id)?;
    Ok(outline(&samples, slices.clamp(1, 4000)))
}

/// The chosen part as 16-bit samples, so the page can play it only for the user.
#[tauri::command(async)]
pub fn pads_audio(
    pads: State<Pads>,
    id: u32,
    start: f64,
    end: f64,
) -> Result<tauri::ipc::Response, String> {
    let samples = pads.samples(id)?;
    let at = |t: f64| ((t.max(0.0) * RATE) as usize).min(samples.len());
    let (start, end) = (at(start), at(end));
    let part = samples.get(start..end).unwrap_or_default();
    let bytes: Vec<u8> = part.iter().flat_map(|s| s.to_le_bytes()).collect();
    Ok(tauri::ipc::Response::new(bytes))
}

/// `voice` is the treated voice, `computer` what the PC is playing.
#[tauri::command]
pub fn pads_record(pads: State<Pads>, source: &str) -> Result<(), String> {
    let mut slot = lock(&pads.recording);
    if slot.is_some() {
        return Err("Já está gravando.".into());
    }
    let done = Arc::new(AtomicBool::new(false));
    let stop = done.clone();
    let mut remote = lock(&pads.remote);
    let session = remote.0;
    let thread = if source == "voice" {
        let mut rx = remote
            .1
            .as_mut()
            .and_then(Remote::begin_tap)
            .ok_or("Ligue o Vozen para gravar sua voz.")?;
        std::thread::spawn(move || {
            let got = record::collect(&mut rx, || stop.load(Relaxed));
            (Ok(got), Some(rx))
        })
    } else {
        std::thread::spawn(move || (record::computer(None, || stop.load(Relaxed)), None))
    };
    *slot = Some(Recording {
        done,
        thread,
        session,
    });
    Ok(())
}

/// Ends the recording. `keep` false throws it away.
#[tauri::command(async)]
pub fn pads_record_end(pads: State<Pads>, keep: bool) -> Result<Option<Sound>, String> {
    let Some(recording) = lock(&pads.recording).take() else {
        return Ok(None);
    };
    recording.done.store(true, Relaxed);
    let (got, rx) = recording
        .thread
        .join()
        .map_err(|_| "A gravação falhou.".to_owned())?;
    if let Some(rx) = rx {
        let mut slot = lock(&pads.remote);
        // A newer session has a tap of its own.
        if let (true, Some(remote)) = (slot.0 == recording.session, &mut slot.1) {
            remote.end_tap(rx);
        }
    }
    let samples = got?;
    if !keep {
        return Ok(None);
    }
    let heard = |x: &f32| x.abs() > 0.01;
    let (Some(first), Some(last)) = (
        samples.iter().position(heard),
        samples.iter().rposition(heard),
    ) else {
        return Err("Não ouvi nada para gravar.".into());
    };
    // Marked, not cut: the whole recording stays available in the editor.
    let range = [
        (first as f64 / RATE - 0.05).max(0.0),
        last as f64 / RATE + 0.15,
    ];
    pads.add("Gravação", "Gravações", sound::pack(&samples), Some(range))
        .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vozen-pads-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }
    fn tone(seconds: f32, amp: f32) -> Vec<i16> {
        let n = (seconds * 48000.0) as usize;
        sound::pack(&vozen_core::testsig::sine(997.0, amp, 48000.0, n))
    }

    #[test]
    fn library_survives_reopening_and_a_damaged_file() {
        let dir = folder("abre");
        let pads = Pads::open(dir.clone());
        let built_in = lock(&pads.library).sounds.len();
        assert!(built_in >= 5);
        let id = pads
            .add("  Teste\n ", "Meme", tone(1.0, 0.1), None)
            .unwrap()
            .id;
        pads.add("Outro", "", tone(0.5, 0.1), None).unwrap();
        drop(pads);
        let pads = Pads::open(dir.clone());
        assert_eq!(lock(&pads.library).sounds.len(), built_in + 2);
        assert_eq!(pads.find(id).unwrap().name, "Teste");
        assert_eq!(pads.samples(id).unwrap().len(), 48_000);
        std::fs::write(dir.join("sons.json"), "{estragado").unwrap();
        let pads = Pads::open(dir.clone());
        assert!(pads.find(id).is_ok(), "volta à lista anterior");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn automatic_level_brings_sounds_together_without_clipping() {
        let dir = folder("nivel");
        let pads = Pads::open(dir.clone());
        let loudness_of = |amp: f32| {
            let s = pads.add("x", "", tone(1.0, amp), None).unwrap();
            assert!(s.peak * s.gain(true) <= 1.001);
            s.lufs.unwrap() + 20.0 * s.gain(true).log10()
        };
        for amp in [0.02, 0.1, 0.9] {
            assert!((loudness_of(amp) - TARGET_LUFS).abs() < 0.1);
        }
        let quiet = pads.add("x", "", tone(1.0, 0.02), None).unwrap();
        assert_eq!(quiet.gain(false), 1.0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn numbers_from_the_page_stay_inside_the_sound() {
        let dir = folder("faixa");
        let pads = Pads::open(dir.clone());
        let good = pads.add("x", "", tone(2.0, 0.5), None).unwrap();
        for (start, end) in [
            (5.0, 1.0),
            (-1.0, 99.0),
            (f64::NAN, f64::INFINITY),
            (2.0, 2.0),
        ] {
            let mut s = good.clone();
            (s.start, s.end, s.fade_in, s.fade_out) = (start, end, 50.0, -1.0);
            s.volume = f32::NAN;
            s.tidy();
            assert!(
                s.start >= 0.0 && s.start < s.end && s.end <= 2.0,
                "{start} {end}"
            );
            assert!(s.fade_in <= s.end - s.start && s.fade_out == 0.0 && s.volume == 0.0);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn shortcuts_that_would_break_typing_are_refused() {
        for bad in [
            "KeyA",
            "Shift+KeyA",
            "Digit1",
            "Enter",
            "",
            "ctrl+alt+m",
            "Ctrl+Alt+KeyP",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        for good in [
            "Ctrl+Alt+Digit1",
            "F5",
            "Numpad1",
            "Alt+KeyA",
            "Ctrl+Shift+F12",
        ] {
            assert!(parse(good).is_ok(), "{good}");
        }
    }

    #[test]
    fn folder_becomes_a_category_and_errors_name_the_file() {
        let dir = folder("importa");
        let pads = Pads::open(dir.join("app"));
        let memes = dir.join("Memes");
        std::fs::create_dir_all(&memes).unwrap();
        write_wav(&memes.join("bip.wav"), &tone(0.2, 0.5)).unwrap();
        std::fs::write(memes.join("leia.txt"), "x").unwrap();
        let broken = dir.join("ruim.mp3");
        std::fs::write(&broken, "nada").unwrap();
        let got = import(&pads, vec![memes, broken]);
        assert_eq!(got.added.len(), 1);
        assert_eq!(
            (&*got.added[0].name, &*got.added[0].category),
            ("bip", "Memes")
        );
        assert_eq!(got.failed[0].0, "ruim");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn playing_needs_the_engine_and_ends_with_it() {
        let dir = folder("toca");
        let pads = Pads::open(dir.clone());
        let id = pads.add("x", "", tone(1.0, 0.5), None).unwrap().id;
        assert!(pads.play(id).unwrap_err().contains("Ligue"));
        let mut mixer = pads.connect();
        pads.play(id).unwrap();
        mixer.mix(&mut [0.0; 480], &mut [0.0; 480]);
        assert_eq!(pads.playing()[0].0, id);
        pads.disconnect();
        assert!(pads.playing().is_empty());
        assert!(pads.play(9999).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
