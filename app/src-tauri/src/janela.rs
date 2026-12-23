// A janela nunca nasce maior que a tela, em qualquer resolução e escala do Windows.
use tauri::{App, LogicalSize, WebviewWindow, WindowEvent};

type Size = (f64, f64);

/// Barra de título e bordas, em pixels lógicos, com uma pequena folga.
const FRAME: Size = (24.0, 48.0);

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
    let watched = window.clone();
    let last = std::sync::Mutex::new(initial);
    window.on_window_event(move |event| {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smaller_screen_at_same_scale() {
        let (size, _) = fit((1600., 900.), (400., 520.), (1280., 720.));
        assert_eq!(size, (1256., 672.));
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
