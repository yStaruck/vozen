// A janela nunca nasce maior que a tela, em qualquer resolução e escala do Windows.
use tauri::{App, LogicalSize, WebviewWindow, WindowEvent};

type Size = (f64, f64);

/// Folga em volta da janela, em pixels lógicos. A barra de título fica dentro dela.
const FRAME: Size = (24.0, 24.0);

/// Tamanho e mínimo que cabem na área livre da tela (tudo em pixels lógicos).
fn fit(wanted: Size, min: Size, area: Size) -> (Size, Size) {
    let room = ((area.0 - FRAME.0).max(1.0), (area.1 - FRAME.1).max(1.0));
    let min = (min.0.min(room.0), min.1.min(room.1));
    (
        (wanted.0.clamp(min.0, room.0), wanted.1.clamp(min.1, room.1)),
        min,
    )
}

fn screen(window: &WebviewWindow) -> Option<(tauri::PhysicalRect<i32, u32>, f64)> {
    let monitor = window.current_monitor().ok()??;
    Some((*monitor.work_area(), monitor.scale_factor()))
}

fn inside(pos: i32, start: i32, available: u32, outer: u32) -> i32 {
    pos.clamp(start, start + available.saturating_sub(outer) as i32)
}

pub fn setup(app: &App, wanted: Size, min: Size) -> tauri::Result<()> {
    use tauri::Manager;
    let window = app
        .get_webview_window("main")
        .expect("a janela principal existe");
    let initial = screen(&window);
    if let Some((rect, scale)) = initial {
        let logical = rect.size.to_logical::<f64>(scale);
        let area = (logical.width, logical.height);
        let (size, min) = fit(wanted, min, area);
        window.set_min_size(Some(LogicalSize::new(min.0, min.1)))?;
        window.set_size(LogicalSize::new(size.0, size.1))?;
        window.center()?;
    }
    #[cfg(windows)]
    moldura::borda(&window);
    let watched = window.clone();
    let last = std::sync::Mutex::new(initial);
    window.on_window_event(move |event| {
        match event {
            WindowEvent::Resized(_) => {
                let cheia = watched.is_maximized().unwrap_or(false);
                avisar(&watched, if cheia { "cheia" } else { "normal" });
            }
            WindowEvent::Focused(true) => avisar(&watched, "ativa"),
            WindowEvent::Focused(false) => avisar(&watched, "inativa"),
            _ => {}
        }
        if !matches!(
            event,
            WindowEvent::Moved(_) | WindowEvent::ScaleFactorChanged { .. }
        ) {
            return;
        }
        let Some((rect, scale)) = screen(&watched) else {
            return;
        };
        {
            let Ok(mut prev) = last.lock() else { return };
            if prev.is_some_and(|(old, dpi)| {
                old.position == rect.position && old.size == rect.size && dpi == scale
            }) {
                return;
            }
            *prev = Some((rect, scale));
        }
        let area = rect.size.to_logical::<f64>(scale);
        let Ok(inner) = watched.inner_size() else {
            return;
        };
        let current = inner.to_logical::<f64>(scale);
        let (size, min) = fit(
            (current.width, current.height),
            min,
            (area.width, area.height),
        );
        let _ = watched.set_min_size(Some(LogicalSize::new(min.0, min.1)));
        if watched.is_maximized().unwrap_or(false) || watched.is_minimized().unwrap_or(false) {
            return;
        }
        let _ = watched.set_size(LogicalSize::new(size.0, size.1));
        if let (Ok(pos), Ok(outer)) = (watched.outer_position(), watched.outer_size()) {
            let x = inside(pos.x, rect.position.x, rect.size.width, outer.width);
            let y = inside(pos.y, rect.position.y, rect.size.height, outer.height);
            if (x, y) != (pos.x, pos.y) {
                let _ = watched.set_position(tauri::PhysicalPosition::new(x, y));
            }
        }
    });
    window.show()
}

/// Tamanho da interface e janela na frente. Devolve a versão do app.
#[tauri::command]
pub fn window_prefs(
    window: WebviewWindow,
    zoom: f64,
    on_top: bool,
) -> Result<&'static str, String> {
    window
        .set_zoom(zoom.clamp(0.8, 1.5))
        .map_err(|e| e.to_string())?;
    window
        .set_always_on_top(on_top)
        .map_err(|e| e.to_string())?;
    Ok(env!("CARGO_PKG_VERSION"))
}

/// Conta à página o que mudou na moldura. Sempre uma das palavras fixas deste arquivo.
fn avisar(window: &WebviewWindow, o_que: &'static str) {
    let _ = window.eval(format!("window.familia?.moldura('{o_que}')"));
}

fn alternar(window: &WebviewWindow) {
    let _ = if window.is_maximized().unwrap_or(false) {
        window.unmaximize()
    } else {
        window.maximize()
    };
}

/// Botões da barra de título. A página não recebe nenhuma permissão do Tauri para isso.
#[tauri::command]
pub fn janela_acao(window: WebviewWindow, acao: &str) -> Result<(), String> {
    match acao {
        "minimizar" => window.minimize(),
        "alternar" => {
            alternar(&window);
            Ok(())
        }
        "fechar" => window.close(),
        _ => return Err("Ação desconhecida.".into()),
    }
    .map_err(|e| e.to_string())
}

/// Onde a página desenhou o botão de maximizar, em pixels da tela. O Windows 11 só abre
/// os modelos de encaixe (Snap Layouts) se a própria janela disser que ali é esse botão.
#[tauri::command]
pub fn janela_encaixe(window: WebviewWindow, x: i32, y: i32, largura: i32, altura: i32) {
    #[cfg(windows)]
    moldura::encaixe(&window, [x, y, largura, altura]);
    #[cfg(not(windows))]
    let _ = (window, x, y, largura, altura);
}

/// Parte que só existe no Windows: cor da borda e uma janelinha invisível, filha da
/// principal, sobre o botão de maximizar.
#[cfg(windows)]
mod moldura {
    use super::{alternar, avisar};
    use std::cell::{Cell, RefCell};
    use tauri::WebviewWindow;
    use windows::{
        core::w,
        Win32::{
            Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM},
            Graphics::Dwm::{
                DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE,
                DWMWCP_ROUND,
            },
            System::LibraryLoader::GetModuleHandleW,
            UI::{
                Input::KeyboardAndMouse::{
                    TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT,
                },
                WindowsAndMessaging::{
                    CreateWindowExW, DefWindowProcW, RegisterClassExW, SetWindowPos, HTMAXBUTTON,
                    HWND_TOP, SWP_NOACTIVATE, WINDOW_EX_STYLE, WM_NCHITTEST, WM_NCLBUTTONDBLCLK,
                    WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WNDCLASSEXW,
                    WS_CHILD, WS_CLIPSIBLINGS, WS_VISIBLE,
                },
            },
        },
    };

    /// 0x00BBGGRR: o mesmo cinza das linhas da interface (--line-strong sobre --raised).
    const BORDA: COLORREF = COLORREF(0x004B_4643);

    thread_local! {
        // Tudo acontece no thread da janela.
        static BOTAO: RefCell<Option<(isize, WebviewWindow)>> = const { RefCell::new(None) };
        static SOBRE: Cell<bool> = const { Cell::new(false) };
        static APERTADO: Cell<bool> = const { Cell::new(false) };
    }

    /// Cantos e borda. No Windows 10 as duas chamadas falham e nada muda.
    pub fn borda(window: &WebviewWindow) {
        let Ok(hwnd) = window.hwnd() else { return };
        let cor = BORDA;
        let cantos = DWMWCP_ROUND;
        // SAFETY: the window is alive and each pointer matches the size given with it.
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&raw const cor).cast(),
                size_of::<COLORREF>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const cantos).cast(),
                size_of_val(&cantos) as u32,
            );
        }
    }

    pub fn encaixe(window: &WebviewWindow, [x, y, largura, altura]: [i32; 4]) {
        let feito = BOTAO.with_borrow(|b| b.as_ref().map(|(hwnd, _)| *hwnd));
        let hwnd = match feito {
            Some(hwnd) => HWND(hwnd as _),
            // Sem a janelinha, o botão da página continua funcionando pelo clique comum.
            None => match criar(window) {
                Some(hwnd) => hwnd,
                None => return,
            },
        };
        // SAFETY: the child lives as long as the main window, on this same thread.
        let _ = unsafe {
            SetWindowPos(
                hwnd,
                Some(HWND_TOP),
                x,
                y,
                largura.clamp(0, 400),
                altura.clamp(0, 400),
                SWP_NOACTIVATE,
            )
        };
    }

    fn criar(window: &WebviewWindow) -> Option<HWND> {
        let pai = window.hwnd().ok()?;
        let classe = w!("FAMILIA_ENCAIXE");
        // SAFETY: plain window creation; the class name is static and the procedure below
        // only touches thread-local state.
        let hwnd = unsafe {
            let modulo = GetModuleHandleW(None).ok()?;
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(mensagens),
                hInstance: modulo.into(),
                lpszClassName: classe,
                ..Default::default()
            });
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                classe,
                None,
                WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
                0,
                0,
                0,
                0,
                Some(pai),
                None,
                Some(modulo.into()),
                None,
            )
            .ok()?
        };
        BOTAO.set(Some((hwnd.0 as isize, window.clone())));
        Some(hwnd)
    }

    fn com_janela(f: impl FnOnce(&WebviewWindow)) {
        // Cloned first: the action can send messages back to this window.
        if let Some(window) = BOTAO.with_borrow(|b| b.as_ref().map(|(_, w)| w.clone())) {
            f(&window);
        }
    }

    unsafe extern "system" fn mensagens(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match msg {
            WM_NCHITTEST => return LRESULT(HTMAXBUTTON as isize),
            WM_NCMOUSEMOVE if !SOBRE.replace(true) => {
                let mut pedido = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE | TME_NONCLIENT,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                // SAFETY: valid structure, own window.
                let _ = unsafe { TrackMouseEvent(&mut pedido) };
                com_janela(|w| avisar(w, "sobre"));
            }
            WM_NCMOUSELEAVE => {
                SOBRE.set(false);
                APERTADO.set(false);
                com_janela(|w| avisar(w, "fora"));
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => {
                APERTADO.set(true);
                com_janela(|w| avisar(w, "apertado"));
                return LRESULT(0);
            }
            WM_NCLBUTTONUP => {
                // O botão muda de lugar: o próximo movimento do mouse acende de novo.
                SOBRE.set(false);
                com_janela(|w| avisar(w, "fora"));
                if APERTADO.replace(false) {
                    com_janela(alternar);
                }
                return LRESULT(0);
            }
            _ => {}
        }
        // SAFETY: forwards the message exactly as received.
        unsafe { DefWindowProcW(hwnd, msg, w, l) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smaller_screen_at_same_scale() {
        let (size, _) = fit((1600., 900.), (400., 520.), (1280., 720.));
        assert_eq!(size, (1256., 696.));
        assert_eq!(inside(-600, -1280, 1280, 1280), -1280);
        assert_eq!(inside(-12, 40, 720, 680), 40);
        assert_eq!(inside(180, 0, 720, 420), 180);
    }

    #[test]
    fn fits_every_screen_and_scale() {
        for (w, h) in [(1366.0, 768.0), (1920.0, 1080.0), (2560.0, 1440.0)] {
            for scale in [1.0, 1.25, 1.5, 1.75] {
                let area = (w / scale, h / scale - 48.0);
                let (size, min) = fit((1200.0, 780.0), (400.0, 520.0), area);
                assert!(
                    size.0 + FRAME.0 <= area.0 && size.1 + FRAME.1 <= area.1,
                    "{w}x{h}@{scale}"
                );
                assert!(min.0 <= size.0 && min.1 <= size.1, "{w}x{h}@{scale}");
            }
        }
    }

    #[test]
    fn keeps_the_wanted_size_when_there_is_room() {
        assert_eq!(
            fit((1200.0, 780.0), (400.0, 520.0), (1920.0, 1032.0)),
            ((1200.0, 780.0), (400.0, 520.0))
        );
    }
}
