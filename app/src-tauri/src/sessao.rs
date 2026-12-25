//! Records what the others hear, voice and sounds together, to a WAV in Music\\Vozen.
use crate::pads::Pads;
use std::{
    fs::File,
    io::{Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Mutex, PoisonError,
    },
    thread::JoinHandle,
    time::Duration,
};
use tauri::{AppHandle, Manager, State};

const RATE: u32 = 48_000;
/// A WAV cannot pass 4 GB; this is about 11 hours.
const MAX_BYTES: u32 = 3_800_000_000;

type Tap = rtrb::Consumer<f32>;

struct Take {
    done: Arc<AtomicBool>,
    thread: JoinHandle<(std::io::Result<u32>, Tap)>,
    path: PathBuf,
    engine: usize,
}

#[derive(Default)]
pub struct Session(Mutex<Option<Take>>);

fn header(bytes: u32) -> [u8; 44] {
    let mut h =
        *b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\0\0\0\0\0\0\0\0\x02\0\x10\0data\0\0\0\0";
    h[4..8].copy_from_slice(&(36 + bytes).to_le_bytes());
    h[24..28].copy_from_slice(&RATE.to_le_bytes());
    h[28..32].copy_from_slice(&(RATE * 2).to_le_bytes());
    h[40..44].copy_from_slice(&bytes.to_le_bytes());
    h
}

/// Writes until told to stop or the engine goes away. The header is refreshed every second,
/// so a crash or a power cut still leaves a file that plays.
fn write(mut file: File, rx: &mut Tap, done: &AtomicBool) -> std::io::Result<u32> {
    file.write_all(&header(0))?;
    let (mut bytes, mut shown) = (0u32, 0u32);
    let mut chunk = Vec::with_capacity(RATE as usize);
    loop {
        let last = done.load(Relaxed) || rx.is_abandoned() || bytes > MAX_BYTES;
        chunk.clear();
        while let Ok(x) = rx.pop() {
            chunk.extend(((x.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
        }
        file.write_all(&chunk)?;
        bytes += chunk.len() as u32;
        if last || bytes - shown >= RATE * 2 {
            file.seek(SeekFrom::Start(0))?;
            file.write_all(&header(bytes))?;
            file.seek(SeekFrom::End(0))?;
            shown = bytes;
        }
        if last {
            file.sync_all()?;
            return Ok(bytes);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = match std::env::var_os("VOZEN_DIR") {
        Some(dir) => PathBuf::from(dir).join("gravacoes"),
        None => {
            let music = app.path().audio_dir().map_err(|e| e.to_string())?;
            music.join("Vozen")
        }
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("Não consegui criar a pasta: {e}"))?;
    Ok(dir)
}

/// The page only sends the date and time for the name.
fn name(stamp: &str) -> Result<String, String> {
    let ok = (1..=32).contains(&stamp.len())
        && stamp
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'-' || b == b' ');
    if ok {
        Ok(format!("Vozen {stamp}.wav"))
    } else {
        Err("Nome de gravação inválido.".into())
    }
}

fn begin(session: &Session, pads: &Pads, path: &Path) -> Result<(), String> {
    let mut slot = session.0.lock().unwrap_or_else(PoisonError::into_inner);
    // One that ended with the engine left its file closed: it does not block the next.
    if slot.as_ref().is_some_and(|t| !t.thread.is_finished()) {
        return Err("Já está gravando.".into());
    }
    let (engine, mut rx) = pads.begin_mix().ok_or("Ligue o Vozen para gravar.")?;
    let file = match File::create_new(path) {
        Ok(file) => file,
        Err(e) => {
            pads.end_mix(engine, rx);
            return Err(format!("Não consegui criar o arquivo: {e}"));
        }
    };
    let done = Arc::new(AtomicBool::new(false));
    let stop = done.clone();
    let thread = std::thread::spawn(move || (write(file, &mut rx, &stop), rx));
    *slot = Some(Take {
        done,
        thread,
        path: path.into(),
        engine,
    });
    Ok(())
}

/// Closes the file. `None` when nothing was being recorded.
pub fn finish(session: &Session, pads: &Pads) -> Result<Option<PathBuf>, String> {
    let take = session
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    let Some(take) = take else { return Ok(None) };
    take.done.store(true, Relaxed);
    let (result, rx) = take
        .thread
        .join()
        .map_err(|_| "A gravação falhou.".to_owned())?;
    pads.end_mix(take.engine, rx);
    match result {
        Ok(0) => {
            let _ = std::fs::remove_file(&take.path);
            Err("Nada foi gravado.".into())
        }
        Ok(_) => Ok(Some(take.path)),
        Err(e) => Err(format!("A gravação parou: {e}")),
    }
}

#[tauri::command(async)]
pub fn session_start(
    app: AppHandle,
    session: State<Session>,
    pads: State<Pads>,
    stamp: &str,
) -> Result<(), String> {
    begin(&session, &pads, &folder(&app)?.join(name(stamp)?))
}

/// The file name, for the page to show.
#[tauri::command(async)]
pub fn session_end(session: State<Session>, pads: State<Pads>) -> Result<Option<String>, String> {
    let path = finish(&session, &pads)?;
    Ok(path.and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned())))
}

#[derive(serde::Serialize)]
pub struct Recorded {
    name: String,
    seconds: f64,
    /// Milliseconds since 1970.
    when: u64,
}

fn list(dir: &Path) -> std::io::Result<Vec<Recorded>> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(dir)?.flatten() {
        let path = entry.path();
        let (Some(name), Ok(meta)) = (wav_name(&path), entry.metadata()) else {
            continue;
        };
        // The header says how fast the bytes play; a damaged file still shows, without length.
        let mut head = [0; 44];
        let rate = File::open(&path)
            .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head))
            .map_or(0, |()| {
                u32::from_le_bytes([head[28], head[29], head[30], head[31]])
            });
        let bytes = meta.len().saturating_sub(44) as f64;
        all.push(Recorded {
            name,
            seconds: if rate > 0 {
                bytes / f64::from(rate)
            } else {
                0.0
            },
            when: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis() as u64),
        });
    }
    all.sort_by_key(|r| std::cmp::Reverse(r.when));
    Ok(all)
}

fn wav_name(path: &Path) -> Option<String> {
    let wav = path.extension()?.eq_ignore_ascii_case("wav");
    (wav && path.is_file()).then(|| path.file_stem()?.to_str().map(Into::into))?
}

/// A recording that exists in the folder. The page can never point outside it.
fn find(dir: &Path, name: &str) -> Result<PathBuf, String> {
    list(dir)
        .ok()
        .and_then(|all| all.into_iter().find(|r| r.name == name))
        .map(|r| dir.join(format!("{}.wav", r.name)))
        .ok_or_else(|| "Esta gravação não está mais na pasta.".into())
}

fn new_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    let bad = |c: char| c.is_control() || "<>:\"/\\|?*".contains(c);
    if name.is_empty() || name.chars().count() > 80 || name.contains(bad) || name.ends_with('.') {
        return Err("Use até 80 letras, sem < > : \" / \\ | ? *".into());
    }
    Ok(name)
}

fn rename(dir: &Path, from: &str, to: &str) -> Result<(), String> {
    let (old, to) = (find(dir, from)?, new_name(to)?);
    let new = dir.join(format!("{to}.wav"));
    // Changing only upper and lower case points at the same file.
    if new.exists() && !from.eq_ignore_ascii_case(to) {
        return Err("Já existe uma gravação com esse nome.".into());
    }
    std::fs::rename(old, new).map_err(|e| format!("Não consegui renomear: {e}"))
}

#[tauri::command(async)]
pub fn session_list(app: AppHandle) -> Result<Vec<Recorded>, String> {
    list(&folder(&app)?).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn session_rename(app: AppHandle, from: &str, to: &str) -> Result<(), String> {
    rename(&folder(&app)?, from, to)
}

/// Opens in the player Windows uses for WAV files.
#[tauri::command(async)]
pub fn session_play(app: AppHandle, name: &str) -> Result<(), String> {
    std::process::Command::new("explorer")
        .arg(find(&folder(&app)?, name)?)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Sends to the Recycle Bin, so a wrong click can be undone.
#[tauri::command(async)]
pub fn session_remove(app: AppHandle, name: &str) -> Result<(), String> {
    recycle(&find(&folder(&app)?, name)?)
}

#[cfg(windows)]
fn recycle(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        core::PCWSTR,
        Win32::UI::Shell::{
            SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
            FO_DELETE, SHFILEOPSTRUCTW,
        },
    };
    // The list of files ends with two zeros.
    let from: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut order = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16,
        ..Default::default()
    };
    // SAFETY: `from` is double-zero terminated and outlives the call.
    let result = unsafe { SHFileOperationW(&mut order) };
    if result == 0 && !order.fAnyOperationsAborted.as_bool() {
        Ok(())
    } else {
        Err("Não consegui mandar para a Lixeira. O arquivo está aberto em outro programa?".into())
    }
}

#[cfg(not(windows))]
fn recycle(_: &Path) -> Result<(), String> {
    Err("Só no Windows.".into())
}

#[tauri::command]
pub fn session_folder(app: AppHandle) -> Result<(), String> {
    std::process::Command::new("explorer")
        .arg(folder(&app)?)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_the_mix_and_survives_the_engine_stopping() {
        let dir = std::env::temp_dir().join(format!("vozen-sessao-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (session, pads) = (Session::default(), Pads::default());
        let path = dir.join(name("2026-12-25 16-00-00").unwrap());
        assert!(begin(&session, &pads, &path).is_err(), "motor desligado");
        assert!(!path.exists());

        let mut mixer = pads.connect();
        begin(&session, &pads, &path).unwrap();
        assert!(begin(&session, &pads, &dir.join("b.wav")).is_err());
        for _ in 0..10 {
            mixer.record_mix(&[0.5; 480]);
        }
        drop(mixer);
        pads.disconnect();
        assert_eq!(finish(&session, &pads).unwrap(), Some(path.clone()));
        let wav = std::fs::read(&path).unwrap();
        assert_eq!(wav.len(), 44 + 9600);
        assert_eq!(&wav[..44], &header(9600));
        assert_eq!(&wav[44..46], &16383i16.to_le_bytes());
        assert!(finish(&session, &pads).unwrap().is_none());

        // An existing file is never replaced, and the next take still works.
        let mut mixer = pads.connect();
        assert!(begin(&session, &pads, &path).is_err());
        begin(&session, &pads, &dir.join("c.wav")).unwrap();
        mixer.record_mix(&[0.1; 480]);
        assert!(finish(&session, &pads).unwrap().is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn lists_and_renames_without_leaving_the_folder() {
        let dir = std::env::temp_dir().join(format!("vozen-lista-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut wav = header(96_000).to_vec();
        wav.resize(44 + 96_000, 0);
        std::fs::write(dir.join("um.wav"), &wav).unwrap();
        std::fs::write(dir.join("dois.WAV"), b"quebrado").unwrap();
        std::fs::write(dir.join("notas.txt"), b"x").unwrap();
        let all = list(&dir).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all.iter().find(|r| r.name == "um").unwrap().seconds, 1.0);
        assert_eq!(all.iter().find(|r| r.name == "dois").unwrap().seconds, 0.0);

        rename(&dir, "um", " Karaokê da mãe ").unwrap();
        assert!(dir.join("Karaokê da mãe.wav").exists());
        rename(&dir, "Karaokê da mãe", "karaokê da mãe").unwrap();
        assert!(
            rename(&dir, "karaokê da mãe", "dois").is_err(),
            "não substitui"
        );
        assert!(rename(&dir, "karaokê da mãe", "..\\fora").is_err());
        for outside in ["..\\um", "C:\\Windows\\win", "notas", ""] {
            assert!(find(&dir, outside).is_err(), "{outside}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_dates_become_names() {
        for bad in ["", "..", "a", "1/2", "1\\2", "1:2"] {
            assert!(name(bad).is_err(), "{bad}");
        }
    }
}
