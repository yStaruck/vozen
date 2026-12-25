//! The VB-CABLE package that travels with the installer, untouched. The user starts VB-Audio's own
//! installer from the window; Windows asks for permission and shows who signed it.
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tauri::Manager;

/// One "hash  name" per line, for every file of the official package.
const FILES: &str = include_str!("../vb-cable.sha256");
#[cfg(windows)]
const SETUP: &str = "VBCABLE_Setup_x64.exe";

fn folder(app: &tauri::AppHandle) -> Option<PathBuf> {
    let dir = app.path().resource_dir().ok()?.join("vb-cable");
    dir.is_dir().then_some(dir)
}

/// The folder belongs to the user, so any program could change it. Nothing in it runs as
/// administrator unless every file is the original and there is no extra one (such as a DLL).
fn check(dir: &Path, files: &str) -> Result<(), String> {
    let changed = || "O pacote do VB-CABLE foi alterado. Baixe em vb-cable.com.".to_string();
    let mut expected = 0;
    for line in files.lines().filter(|l| !l.is_empty()) {
        let (hash, name) = line.split_once("  ").ok_or_else(changed)?;
        let bytes = std::fs::read(dir.join(name)).map_err(|_| changed())?;
        let found: String = Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if found != hash {
            return Err(changed());
        }
        expected += 1;
    }
    match std::fs::read_dir(dir).map_err(|_| changed())?.count() {
        n if n == expected => Ok(()),
        _ => Err(changed()),
    }
}

/// Whether this copy of Vozen carries the package. A build from source does not.
#[tauri::command]
pub fn cable_bundled(app: tauri::AppHandle) -> bool {
    cfg!(all(windows, target_arch = "x86_64")) && folder(&app).is_some()
}

#[cfg(windows)]
#[tauri::command(async)]
pub fn install_cable(app: tauri::AppHandle) -> Result<(), String> {
    use windows::{
        core::{w, HSTRING},
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    let dir = folder(&app).ok_or("Esta cópia do Vozen não traz o VB-CABLE.")?;
    check(&dir, FILES)?;
    let (setup, dir) = (
        HSTRING::from(dir.join(SETUP).as_path()),
        HSTRING::from(dir.as_path()),
    );
    let code = unsafe { ShellExecuteW(None, w!("runas"), &setup, None, &dir, SW_SHOWNORMAL) };
    // Up to 32 is an error; 5 is the user saying no to the Windows prompt.
    match code.0 as usize {
        n if n > 32 => Ok(()),
        5 => Err("O Windows não recebeu a sua permissão.".into()),
        n => Err(format!(
            "O Windows não abriu o instalador do VB-CABLE (código {n})."
        )),
    }
}

#[cfg(not(windows))]
#[tauri::command]
pub fn install_cable() -> Result<(), String> {
    Err("O VB-CABLE deste pacote é só para Windows.".into())
}

/// VB-CABLE is donationware: the way to its site is part of the deal. Fixed address.
#[tauri::command]
pub fn cable_site() -> Result<(), String> {
    std::process::Command::new("explorer")
        .arg("https://vb-audio.com/Cable/")
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[test]
fn only_the_untouched_package_runs() {
    let dir = std::env::temp_dir().join(format!("vozen-vb-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let hash = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
    let list = format!("{hash}  a.exe\n");
    assert!(check(&dir, &list).is_err(), "missing");
    std::fs::write(dir.join("a.exe"), "hello").unwrap();
    assert!(check(&dir, &list).is_ok());
    std::fs::write(dir.join("version.dll"), "x").unwrap();
    assert!(check(&dir, &list).is_err(), "extra file");
    std::fs::remove_file(dir.join("version.dll")).unwrap();
    std::fs::write(dir.join("a.exe"), "hellO").unwrap();
    assert!(check(&dir, &list).is_err(), "changed");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn list_covers_the_installer() {
    assert_eq!(FILES.lines().count(), 31);
    assert!(FILES.contains("  VBCABLE_Setup_x64.exe"));
}
