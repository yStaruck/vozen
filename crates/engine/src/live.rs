use crate::{
    convert::{mono, Sample},
    ring::{Capture, Playback},
};
use std::sync::Arc;
use vozen_core::{chain::VoiceChain, params::EngineParams};

pub struct Input {
    tx: Capture,
    chain: VoiceChain,
    params: Arc<EngineParams>,
    scratch: [f32; 512],
}

impl Input {
    pub fn new(tx: Capture, params: Arc<EngineParams>) -> Self {
        Self {
            tx,
            chain: VoiceChain::new(48000.0, &params),
            params,
            scratch: [0.0; 512],
        }
    }
    pub fn feed<T: Sample>(&mut self, samples: &[T], channels: usize) {
        if channels == 0 {
            return;
        }
        let mut frames = samples.chunks_exact(channels);
        while frames.len() > 0 {
            let size = frames.len().min(self.scratch.len());
            let block = &mut self.scratch[..size];
            for (dest, frame) in block.iter_mut().zip(frames.by_ref()) {
                *dest = mono(frame);
            }
            self.chain.process(block, &self.params);
            for &x in block.iter() {
                self.tx.push(x);
            }
        }
    }
}

pub fn render<T: Sample>(rx: &mut Playback, data: &mut [T], channels: usize) {
    if channels == 0 {
        return;
    }
    rx.begin_block();
    for frame in data.chunks_mut(channels) {
        frame.fill(T::from_float(rx.sample().unwrap_or_default()));
    }
}

#[cfg(windows)]
pub mod windows {
    use super::*;
    use cpal::{
        traits::{DeviceTrait, HostTrait, StreamTrait},
        Device, SampleFormat, SizedSample, Stream, StreamConfig,
    };
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };

    pub struct Session {
        _streams: [Stream; 2],
        failed: Arc<AtomicBool>,
    }
    impl Session {
        pub fn failed(&self) -> bool {
            self.failed.load(Ordering::Relaxed)
        }
    }

    fn capture<T: Sample + SizedSample>(
        dev: &Device,
        cfg: &StreamConfig,
        mut input: Input,
        failed: Arc<AtomicBool>,
    ) -> Result<Stream, String> {
        let channels = cfg.channels as usize;
        dev.build_input_stream(
            cfg,
            move |data: &[T], _| input.feed(data, channels),
            move |_| failed.store(true, Ordering::Relaxed),
            None,
        )
        .map_err(|e| format!("Entrada: {e}"))
    }

    fn playback<T: Sample + SizedSample>(
        dev: &Device,
        cfg: &StreamConfig,
        mut rx: Playback,
        failed: Arc<AtomicBool>,
    ) -> Result<Stream, String> {
        let channels = cfg.channels as usize;
        dev.build_output_stream(
            cfg,
            move |data: &mut [T], _| render(&mut rx, data, channels),
            move |_| failed.store(true, Ordering::Relaxed),
            None,
        )
        .map_err(|e| format!("Saída: {e}"))
    }

    pub fn open(input: usize, output: usize, params: Arc<EngineParams>) -> Result<Session, String> {
        let host = cpal::default_host();
        let mic = host
            .input_devices()
            .map_err(|e| e.to_string())?
            .nth(input)
            .ok_or("Entrada inexistente")?;
        let sink = host
            .output_devices()
            .map_err(|e| e.to_string())?
            .nth(output)
            .ok_or("Saída inexistente")?;
        let a = mic.default_input_config().map_err(|e| e.to_string())?;
        let b = sink.default_output_config().map_err(|e| e.to_string())?;
        if a.sample_rate().0 != 48000 || b.sample_rate().0 != 48000 {
            return Err("Configure ambos em 48 kHz".into());
        }
        let (tx, rx) = crate::ring::pair(4096);
        let source = Input::new(tx, params);
        let failed = Arc::new(AtomicBool::new(false));
        let input_stream = match a.sample_format() {
            SampleFormat::F32 => capture::<f32>(&mic, &a.config(), source, failed.clone()),
            SampleFormat::I16 => capture::<i16>(&mic, &a.config(), source, failed.clone()),
            SampleFormat::U16 => capture::<u16>(&mic, &a.config(), source, failed.clone()),
            _ => return Err("Formato de entrada incompatível".into()),
        }?;
        let output_stream = match b.sample_format() {
            SampleFormat::F32 => playback::<f32>(&sink, &b.config(), rx, failed.clone()),
            SampleFormat::I16 => playback::<i16>(&sink, &b.config(), rx, failed.clone()),
            SampleFormat::U16 => playback::<u16>(&sink, &b.config(), rx, failed.clone()),
            _ => return Err("Formato de saída incompatível".into()),
        }?;
        input_stream.play().map_err(|e| e.to_string())?;
        output_stream.play().map_err(|e| e.to_string())?;
        Ok(Session {
            _streams: [input_stream, output_stream],
            failed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gain_across_large_callback() {
        let (tx, mut rx) = crate::ring::pair(2048);
        let p = Arc::new(EngineParams::new());
        p.set_gain_db(6.0);
        let mut input = Input::new(tx, p);
        input.feed(&[0.25; 1024], 1);
        let mut out = [0.0f32; 600];
        render(&mut rx, &mut out, 1);
        assert!(out.iter().all(|s| (*s - 0.4988156).abs() < 0.00001));
    }

    #[test]
    fn fake_duplex() {
        let (tx, mut rx) = crate::ring::pair(16);
        let mut input = Input::new(tx, Arc::new(EngineParams::new()));
        let mut block = [1i16; 8];
        render(&mut rx, &mut block, 2);
        assert_eq!(block, [0; 8]);
        input.feed(&[0.25; 16], 2);
        render(&mut rx, &mut block, 2);
        assert_eq!(block, [8192; 8]);
    }
}
