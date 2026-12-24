//! Short recordings that become soundpad sounds: the treated voice or what the PC plays.
//! Runs on its own thread; nothing is written to disk here.
use crate::rate::RATE;
use rtrb::Consumer;
use std::time::Duration;

/// Longest recording, in seconds.
pub const MAX_SECONDS: usize = 120;

/// Collects samples until `done` says so or the limit is reached.
pub fn collect(rx: &mut Consumer<f32>, done: impl Fn() -> bool) -> Vec<f32> {
    let limit = MAX_SECONDS * RATE as usize;
    let mut out = Vec::with_capacity(RATE as usize * 10);
    while out.len() < limit {
        let last = done();
        while let Ok(x) = rx.pop() {
            out.push(x);
        }
        if last {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    out.truncate(limit);
    out
}

/// What an output device is playing, mixed to one channel at 48 kHz. `None` is the default
/// output. Windows sends nothing while nothing plays, so long silences are left out.
#[cfg(windows)]
pub fn computer(device: Option<&str>, done: impl Fn() -> bool) -> Result<Vec<f32>, String> {
    use crate::convert::{mono, Sample};
    use cpal::{
        traits::{DeviceTrait, HostTrait, StreamTrait},
        Device, SampleFormat, SizedSample, Stream, StreamConfig,
    };
    use rtrb::{Producer, RingBuffer};
    use std::sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc,
    };

    fn listen<T: Sample + SizedSample>(
        dev: &Device,
        cfg: &StreamConfig,
        mut tx: Producer<f32>,
        lost: Arc<AtomicBool>,
    ) -> Result<Stream, String> {
        let mut convert = crate::rate::converter(cfg.sample_rate.0, RATE)?;
        let channels = usize::from(cfg.channels.max(1));
        dev.build_input_stream(
            cfg,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                for frame in data.chunks_exact(channels) {
                    let x = mono(frame);
                    match &mut convert {
                        Some(r) => r.push(x, |y| {
                            let _ = tx.push(y);
                        }),
                        None => {
                            let _ = tx.push(x);
                        }
                    }
                }
            },
            move |_| lost.store(true, Relaxed),
            None,
        )
        .map_err(|_| "Não consegui ouvir o som do PC.".to_owned())
    }

    let host = cpal::default_host();
    let dev = match device {
        Some(name) => host
            .output_devices()
            .map_err(|e| e.to_string())?
            .find(|d| d.name().is_ok_and(|n| n == name)),
        None => host.default_output_device(),
    }
    .ok_or("O Windows não tem saída de som.")?;
    let c = dev.default_output_config().map_err(|e| e.to_string())?;
    let (tx, mut rx) = RingBuffer::new(RATE as usize);
    let lost = Arc::new(AtomicBool::new(false));
    // An input stream on an output device is how WASAPI hands over what it plays.
    let stream = match c.sample_format() {
        SampleFormat::F32 => listen::<f32>(&dev, &c.config(), tx, lost.clone()),
        SampleFormat::I16 => listen::<i16>(&dev, &c.config(), tx, lost.clone()),
        SampleFormat::U16 => listen::<u16>(&dev, &c.config(), tx, lost.clone()),
        _ => Err("Formato de som do PC incompatível.".into()),
    }?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(collect(&mut rx, || done() || lost.load(Relaxed)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_everything_until_told_to_stop() {
        let (mut tx, mut rx) = rtrb::RingBuffer::new(1000);
        for i in 0..700 {
            tx.push(i as f32).unwrap();
        }
        let got = collect(&mut rx, || true);
        assert_eq!(got.len(), 700);
        assert_eq!(got[699], 699.0);
    }
}
