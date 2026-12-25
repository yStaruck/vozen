//! Proves "Ouvir minha voz" on real devices without a microphone: a quiet tone goes into the
//! cable, comes back as the "microphone", and is measured at what the phones play.
//! `cargo run -p vozen-engine --example retorno -- "Fones" "Steam Streaming Speakers"`
#[cfg(windows)]
fn main() -> Result<(), String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };
    use vozen_core::{params::EngineParams, testsig::goertzel_db};
    use vozen_engine::{devices, live, record};

    let mut args = std::env::args().skip(1);
    let list = devices::list()?;
    let find = |names: &[String], part: &str| {
        let i = names.iter().position(|n| n.contains(part));
        i.map(|i| (i, names[i].clone()))
            .ok_or(format!("Não achei {part}"))
    };
    let phones = find(&list.outputs, &args.next().unwrap_or("Fones".into()))?;
    let others = find(&list.outputs, &args.next().ok_or("Diga a segunda saída")?)?;
    let cable = find(&list.inputs, "CABLE Output")?;

    let host = cpal::default_host();
    let sink = host
        .output_devices()
        .map_err(|e| e.to_string())?
        .find(|d| d.name().is_ok_and(|n| n.contains("CABLE Input")))
        .ok_or("Não achei CABLE Input")?;
    let cfg = sink
        .default_output_config()
        .map_err(|e| e.to_string())?
        .config();
    let (rate, channels, mut n) = (cfg.sample_rate.0 as f32, cfg.channels as usize, 0u64);
    let tone = sink
        .build_output_stream(
            &cfg,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                for frame in data.chunks_mut(channels) {
                    let turn = n as f32 * 1000.0 / rate;
                    frame.fill(0.02 * (std::f32::consts::TAU * turn.fract()).sin());
                    n += 1;
                }
            },
            |_| {},
            None,
        )
        .map_err(|e| e.to_string())?;
    tone.play().map_err(|e| e.to_string())?;

    for on in [false, true] {
        let params = Arc::new(EngineParams::new());
        params.set_bypass(true);
        params.set_monitor(on);
        let meters = Arc::<live::Meters>::default();
        let session = live::windows::open(
            (cable.0, &cable.1),
            (others.0, &others.1),
            Some((phones.0, &phones.1)),
            params,
            meters.clone(),
            None,
            || false,
        )?;
        std::thread::sleep(Duration::from_millis(700));
        let start = Instant::now();
        let heard = record::computer(Some(&phones.1), || start.elapsed().as_secs() >= 2)?;
        let tail = &heard[heard.len().saturating_sub(48_000)..];
        println!(
            "ouvir={on}: entrada {:.1} dB, no fone {:.1} dB em 1 kHz, falhou={}, sessão caiu={}",
            meters.input.take().peak_db,
            goertzel_db(tail, 1000.0, 48000.0),
            meters
                .monitor_failed
                .load(std::sync::atomic::Ordering::Relaxed),
            session.failed()
        );
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
