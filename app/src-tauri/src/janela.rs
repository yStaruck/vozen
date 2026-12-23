// A janela nunca nasce maior que a tela, em qualquer resolução e escala do Windows.
// O arquivo é igual no Vozen e no Cam-men.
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

fn area(window: &WebviewWindow) -> Option<Size> {
    let monitor = window.current_monitor().ok()??;
    let size = monitor
        .work_area()
        .size
        .to_logical::<f64>(monitor.scale_factor());
    Some((size.width, size.height))
}

pub fn setup(app: &App, wanted: Size, min: Size) -> tauri::Result<()> {
    use tauri::Manager;
    let window = app
        .get_webview_window("main")
        .expect("a janela principal existe");
    if let Some(area) = area(&window) {
        let (size, min) = fit(wanted, min, area);
        window.set_min_size(Some(LogicalSize::new(min.0, min.1)))?;
        window.set_size(LogicalSize::new(size.0, size.1))?;
        window.center()?;
    }
    let watched = window.clone();
    window.on_window_event(move |event| {
        // mudou de tela ou de escala: o mínimo antigo pode não caber mais
        if let WindowEvent::ScaleFactorChanged { .. } = event {
            if let Some(area) = area(&watched) {
                let (_, min) = fit(wanted, min, area);
                let _ = watched.set_min_size(Some(LogicalSize::new(min.0, min.1)));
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
