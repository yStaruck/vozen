//! Ícone na bandeja, igual no Vozen e no Cam-men. Fechar a janela só a esconde: o app segue
//! trabalhando e termina em "Fechar aplicativo", no botão direito do ícone.
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    App, AppHandle, Manager, WindowEvent,
};

const ID: &str = "bandeja";

/// Traz a janela de volta, escondida ou minimizada.
pub fn mostrar(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn setup(app: &App, nome: &str) -> tauri::Result<()> {
    let abrir = MenuItem::with_id(app, "abrir", format!("Abrir {nome}"), true, None::<&str>)?;
    let fechar = MenuItem::with_id(app, "fechar", "Fechar aplicativo", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[&abrir, &PredefinedMenuItem::separator(app)?, &fechar],
    )?;
    let mut icone = TrayIconBuilder::with_id(ID)
        .tooltip(nome)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "abrir" => mostrar(app),
            "fechar" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|icone, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                mostrar(icone.app_handle());
            }
        });
    if let Some(imagem) = app.default_window_icon() {
        icone = icone.icon(imagem.clone());
    }
    icone.build(app)?;
    // Só depois do ícone existir: sem ele, esconder a janela a perderia.
    if let Some(window) = app.get_webview_window("main") {
        let janela = window.clone();
        window.on_window_event(move |event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if janela.hide().is_ok() {
                    api.prevent_close();
                }
            }
        });
    }
    Ok(())
}

/// O que o ícone diz ao passar o mouse: com a janela escondida, é o que conta se está ligado.
#[tauri::command]
pub fn bandeja_estado(app: AppHandle, texto: &str) {
    if let Some(icone) = app.tray_by_id(ID) {
        let curto: String = texto.chars().filter(|c| !c.is_control()).take(60).collect();
        let _ = icone.set_tooltip(Some(curto));
    }
}
