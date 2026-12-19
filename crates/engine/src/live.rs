use crate::{
    convert::{mono, Sample},
    ring::{Capture, Playback},
};
use std::sync::Arc;
use vozen_core::{chain::VoiceChain, framer::Framer, params::EngineParams};

use std::sync::atomic::{AtomicUsize, Ordering as Order};
use vozen_core::meter_bus::MeterBus;

#[derive(Default)]
pub struct Meters {
    pub input: MeterBus,
    pub output: MeterBus,
    xruns: AtomicUsize,
}
impl Meters {
    pub fn xruns(&self) -> usize {
        self.xruns.load(Order::Relaxed)
    }
}
pub struct Input {
    meters: Arc<Meters>,
    tx: Capture,
    framer: Framer,
    chain: VoiceChain,
    params: Arc<EngineParams>,
    scratch: [f32; 512],
}

impl Input {
    pub fn new(tx: Capture, params: Arc<EngineParams>, meters: Arc<Meters>) -> Self {
        Self {
            meters,
            tx,
            framer: Framer::default(),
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
            self.meters.input.publish(block);
            self.framer.process(block, |_| {});
            self.chain.process(block, &self.params);
            self.meters.output.publish(block);
            let mut over = false;
            for &x in block.iter() {
                over |= !self.tx.push(x);
            }
            if over {
                self.meters.xruns.fetch_add(1, Order::Relaxed);
            }
        }
    }
}

pub fn render<T: Sample>(rx: &mut Playback, data: &mut [T], channels: usize) -> bool {
    if channels == 0 {
        return false;
    }
    let mut ready = true;
    rx.begin_block();
    for frame in data.chunks_mut(channels) {
        let x = rx.sample();
        ready &= x.is_some();
        frame.fill(T::from_float(x.unwrap_or_default()));
    }
    ready
}

#[cfg(any(windows, test))]
#[derive(Default)]
struct Prefill(bool);
#[cfg(any(windows, test))]
impl Prefill {
    fn observe(&mut self, ready: bool, meters: &Meters) {
        if ready {
            self.0 = true;
        } else if self.0 {
            meters.xruns.fetch_add(1, Order::Relaxed);
        }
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
        meters: Arc<Meters>,
        failed: Arc<AtomicBool>,
    ) -> Result<Stream, String> {
        let channels = cfg.channels as usize;
        let mut prefill = Prefill::default();
        dev.build_output_stream(
            cfg,
            move |data: &mut [T], _| {
                prefill.observe(render(&mut rx, data, channels), &meters);
            },
            move |_| failed.store(true, Ordering::Relaxed),
            None,
        )
        .map_err(|e| format!("Saída: {e}"))
    }

    pub fn open(
        input: usize,
        output: usize,
        params: Arc<EngineParams>,
        meters: Arc<Meters>,
    ) -> Result<Session, String> {
        let host = cpal::default_host();
        let listed = crate::devices::list()?;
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
        crate::devices::verify(listed.inputs.get(input), mic.name().ok())?;
        crate::devices::verify(listed.outputs.get(output), sink.name().ok())?;
        let a = mic.default_input_config().map_err(|e| e.to_string())?;
        let b = sink.default_output_config().map_err(|e| e.to_string())?;
        crate::rate::check(a.sample_rate().0, b.sample_rate().0)?;
        let (tx, rx) = crate::ring::pair(4096);
        let source = Input::new(tx, params, meters.clone());
        let failed = Arc::new(AtomicBool::new(false));
        let input_stream = match a.sample_format() {
            SampleFormat::F32 => capture::<f32>(&mic, &a.config(), source, failed.clone()),
            SampleFormat::I16 => capture::<i16>(&mic, &a.config(), source, failed.clone()),
            SampleFormat::U16 => capture::<u16>(&mic, &a.config(), source, failed.clone()),
            _ => return Err("Formato de entrada incompatível".into()),
        }?;
        let output_stream = match b.sample_format() {
            SampleFormat::F32 => playback::<f32>(&sink, &b.config(), rx, meters, failed.clone()),
            SampleFormat::I16 => playback::<i16>(&sink, &b.config(), rx, meters, failed.clone()),
            SampleFormat::U16 => playback::<u16>(&sink, &b.config(), rx, meters, failed.clone()),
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
    use vozen_core::framer::FRAME;

    #[test]
    fn gain_across_large_callback() {
        let (tx, mut rx) = crate::ring::pair(2048);
        let p = Arc::new(EngineParams::new());
        p.set_gain_db(6.0);
        let mut input = Input::new(tx, p, Arc::default());
        input.feed(&[0.25; 1024], 1);
        let mut out = [0.0f32; 1023];
        render(&mut rx, &mut out, 1);
        assert!(out[..FRAME].iter().all(|&s| s == 0.0));
        assert!(out[FRAME..]
            .iter()
            .all(|s| (*s - 0.4988156).abs() < 0.00001));
    }

    #[test]
    fn impulse_delay_is_exact_across_irregular_blocks() {
        let mut signal = vec![0.0f32; 2441];
        signal[0] = 0.5;
        // Choose capacity = 2 * signal.len() so target equals the fed count (servo step == 1.0).
        let (tx, mut rx) = crate::ring::pair(signal.len() * 2);
        let p = Arc::new(EngineParams::new());
        let mut input = Input::new(tx, p, Arc::default());
        input.feed::<f32>(&[], 1);
        input.feed(&[1.0f32], 0);
        let mut offset = 0;
        for size in [1, 479, 480, 481, 1000] {
            input.feed(&signal[offset..offset + size], 1);
            offset += size;
        }
        assert_eq!(offset, signal.len());
        let mut out = vec![0.0f32; signal.len() - 1];
        render(&mut rx, &mut out, 1);
        assert_eq!(out[FRAME - 1], 0.0);
        assert!((out[FRAME] - 0.5).abs() < 1e-6);
        assert_eq!(out[FRAME + 1], 0.0);
    }

    #[test]
    fn bypass_preserves_delay_and_new_stream_has_no_residual_state() {
        let p = Arc::new(EngineParams::new());
        let len = FRAME + 16;
        let (tx_a, mut rx_a) = crate::ring::pair(len * 2);
        let mut a = Input::new(tx_a, p.clone(), Arc::default());
        let mut pulse = vec![0.0f32; len];
        pulse[0] = 0.5;
        p.set_bypass(true);
        a.feed(&pulse, 1);
        let mut out_a = vec![0.0f32; len - 1];
        render(&mut rx_a, &mut out_a, 1);
        assert!(out_a[..FRAME].iter().all(|&s| s == 0.0));
        assert!((out_a[FRAME] - 0.5).abs() < 1e-6);

        // Second stream instance must start clean with zero residual samples.
        let (tx_b, mut rx_b) = crate::ring::pair(len * 2);
        let mut b = Input::new(tx_b, p, Arc::default());
        b.feed(&vec![0.0f32; len], 1);
        let mut out_b = vec![0.0f32; len - 1];
        render(&mut rx_b, &mut out_b, 1);
        assert!(out_b.iter().all(|&s| s == 0.0));
    }

    #[test]
    fn count_only_after_first_ready_block() {
        let m = Meters::default();
        let mut start = Prefill::default();
        for ready in [false, false, true] {
            start.observe(ready, &m);
        }
        assert_eq!(m.xruns(), 0);
        start.observe(false, &m);
        assert_eq!(m.xruns(), 1);
    }
    #[test]
    fn fake_duplex() {
        let frames = FRAME + 8;
        let (tx, mut rx) = crate::ring::pair(frames * 2);
        let meters = Arc::<Meters>::default();
        let mut input = Input::new(tx, Arc::new(EngineParams::new()), meters.clone());
        let mut block = [1i16; 8];
        render(&mut rx, &mut block, 2);
        assert_eq!(block, [0; 8]);
        // Warm up the 480-sample framer delay with a constant stereo signal.
        input.feed(&[0.25f32; FRAME * 2], 2);
        assert!((meters.input.take().peak_db + 12.04).abs() < 0.1);
        assert!(meters.output.take().peak_db <= -90.0);

        input.feed(&[0.25f32; 16], 2);
        let mut drain = vec![0i16; FRAME * 2];
        render(&mut rx, &mut drain, 2);
        assert!(drain.iter().all(|&s| s == 0));
        assert!((meters.input.take().peak_db + 12.04).abs() < 0.1);
        assert!((meters.output.take().peak_db + 12.04).abs() < 0.1);

        render(&mut rx, &mut block, 2);
        assert_eq!(block, [8192; 8]);
        input.feed(&[0.0; 1024], 1);
        assert_eq!(meters.xruns(), 1);
    }
}
