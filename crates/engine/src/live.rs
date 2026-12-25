use crate::{
    convert::{mono, Sample},
    pad::Mixer,
    ring::{Capture, Playback},
};
use std::sync::Arc;
use vozen_core::{limiter::Limiter, params::EngineParams, pipeline::Pipeline, resample::Resampler};

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering as Order};
use vozen_core::meter_bus::MeterBus;

#[derive(Default)]
pub struct Meters {
    pub input: MeterBus,
    pub output: MeterBus,
    xruns: AtomicUsize,
    pub monitor_failed: Arc<AtomicBool>,
    /// Bits of a non-negative `f32`, which sort like the values.
    voice: AtomicU32,
    /// Microphone, queue and output device, in microseconds.
    delays: [AtomicU32; 3],
}
impl Meters {
    /// Delay added by the devices and the queue, as reported by Windows. The voice
    /// processing adds [`vozen_core::pipeline::LATENCY`] on top.
    pub fn delay_ms(&self) -> f32 {
        let total: u32 = self.delays.iter().map(|d| d.load(Order::Relaxed)).sum();
        total as f32 / 1000.0
    }
    /// Smoothed, so the number on screen stays readable.
    #[cfg(any(windows, test))]
    fn delay(&self, stage: usize, seconds: f64) {
        let now = (seconds.clamp(0.0, 2.0) * 1e6) as u32;
        let old = self.delays[stage].load(Order::Relaxed);
        let next = if old == 0 {
            now
        } else {
            old - old / 32 + now / 32
        };
        self.delays[stage].store(next, Order::Relaxed);
    }
    /// Highest voice probability (0 to 1) since the last call.
    pub fn take_voice(&self) -> f32 {
        f32::from_bits(self.voice.swap(0, Order::Relaxed))
    }
    pub fn xruns(&self) -> usize {
        self.xruns.load(Order::Relaxed)
    }
}
pub struct Input {
    meters: Arc<Meters>,
    tx: Capture,
    voice: Pipeline,
    params: Arc<EngineParams>,
    scratch: [f32; BLOCK],
    /// From the microphone rate to 48 kHz, and from 48 kHz to the output rate.
    convert: [Option<Resampler>; 2],
    monitor: Option<Monitor>,
    pad: Option<Mixer>,
    /// What the user hears: own voice (if switched on) and the sounds.
    me: [f32; BLOCK],
    /// 1 when the voice goes out, 0 when muted, with a short ramp between.
    open: f32,
}

/// Second output, to hear yourself. It gets silence while the switch is off.
struct Monitor {
    tx: Capture,
    convert: Option<Resampler>,
    level: f32,
    limiter: Limiter,
}

impl Monitor {
    fn new(tx: Capture, rate: u32) -> Result<Self, String> {
        Ok(Self {
            tx,
            convert: crate::rate::converter(crate::rate::RATE, rate)?,
            level: 0.0,
            limiter: Limiter::new(vozen_core::params::DEFAULT_CEILING_DB, 50.0, 48000.0),
        })
    }
}

const BLOCK: usize = 512;
/// Input frames per block when converting: 8 kHz, the lowest rate, gives six samples each.
const CONVERTED: usize = 80;

impl Input {
    pub fn new(tx: Capture, params: Arc<EngineParams>, meters: Arc<Meters>) -> Self {
        Self {
            meters,
            tx,
            voice: Pipeline::new(48000.0, &params),
            params,
            scratch: [0.0; BLOCK],
            convert: [None, None],
            monitor: None,
            pad: None,
            me: [0.0; BLOCK],
            open: 1.0,
        }
    }

    /// Set the device rates; both are 48 kHz until this is called.
    pub fn with_rates(mut self, input: u32, output: u32) -> Result<Self, String> {
        self.convert = [
            crate::rate::converter(input, crate::rate::RATE)?,
            crate::rate::converter(crate::rate::RATE, output)?,
        ];
        Ok(self)
    }

    /// Mix the soundpad into what the others and the user hear.
    pub fn with_pad(mut self, pad: Mixer) -> Self {
        self.pad = Some(pad);
        self
    }

    /// Also send the treated voice to a second device running at `rate`.
    pub fn with_monitor(mut self, tx: Capture, rate: u32) -> Result<Self, String> {
        self.monitor = Some(Monitor::new(tx, rate)?);
        Ok(self)
    }

    pub fn feed<T: Sample>(&mut self, samples: &[T], channels: usize) {
        if channels == 0 {
            return;
        }
        let mut frames = samples.chunks_exact(channels);
        let [source, sink] = &mut self.convert;
        let most = if source.is_some() { CONVERTED } else { BLOCK };
        let mut over = false;
        while frames.len() > 0 {
            let mut size = 0;
            for frame in frames.by_ref().take(most) {
                let mut store = |x| {
                    if let Some(dest) = self.scratch.get_mut(size) {
                        *dest = x;
                        size += 1;
                    }
                };
                match source {
                    Some(r) => r.push(mono(frame), store),
                    None => store(mono(frame)),
                }
            }
            let block = &mut self.scratch[..size];
            self.meters.input.publish(block);
            let mut monitor = self
                .monitor
                .as_mut()
                .filter(|_| !self.meters.monitor_failed.load(Order::Relaxed));
            let me = &mut self.me[..size];
            let (pad, open, params) = (&mut self.pad, &mut self.open, &self.params);
            self.voice.process_with(block, params, |voice| {
                if let Some(pad) = pad {
                    pad.record(voice);
                }
                // Mute is only for the voice: the sounds have their own stop and volume.
                let goal = if params.muted() { 0.0 } else { 1.0 };
                if *open != goal || goal == 0.0 {
                    for x in voice.iter_mut() {
                        *open += (goal - *open).clamp(-1.0 / 240.0, 1.0 / 240.0);
                        *x *= *open;
                    }
                }
                let goal = if params.monitor() { 1.0 } else { 0.0 };
                match &mut monitor {
                    Some(m) => {
                        for (y, x) in me.iter_mut().zip(voice.iter()) {
                            m.level += (goal - m.level).clamp(-1.0 / 960.0, 1.0 / 960.0);
                            *y = x * m.level;
                        }
                    }
                    None => me.fill(0.0),
                }
                if let Some(pad) = pad {
                    pad.mix(voice, me);
                }
            });
            self.meters.output.publish(block);
            if let Some(pad) = &mut self.pad {
                pad.record_mix(block);
            }
            let voice = self.voice.voice().max(0.0).to_bits();
            self.meters.voice.fetch_max(voice, Order::Relaxed);
            if let Some(m) = monitor {
                m.limiter.process(me);
                for &y in me.iter() {
                    // A full monitor queue only drops monitor samples.
                    match &mut m.convert {
                        Some(r) => r.push(y, |z| {
                            m.tx.push(z);
                        }),
                        None => {
                            m.tx.push(y);
                        }
                    }
                }
            }
            for &x in block.iter() {
                match sink {
                    Some(r) => r.push(x, |y| over |= !self.tx.push(y)),
                    None => over |= !self.tx.push(x),
                }
            }
        }
        if over {
            self.meters.xruns.fetch_add(1, Order::Relaxed);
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
    use std::sync::{atomic::Ordering, Arc};

    /// Samples waiting between capture and playback at the start of a session.
    const QUEUE: usize = 960;

    pub struct Session {
        _streams: [Stream; 2],
        _monitor: Option<Stream>,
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
            move |data: &[T], info: &cpal::InputCallbackInfo| {
                let at = info.timestamp();
                if let Some(d) = at.callback.duration_since(&at.capture) {
                    input.meters.delay(0, d.as_secs_f64());
                }
                input.feed(data, channels)
            },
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
        let rate = f64::from(cfg.sample_rate.0);
        let mut prefill = Prefill::default();
        dev.build_output_stream(
            cfg,
            move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
                let at = info.timestamp();
                if let Some(d) = at.playback.duration_since(&at.callback) {
                    meters.delay(2, d.as_secs_f64());
                }
                meters.delay(1, rx.level().0 as f64 / rate);
                let ready = render(&mut rx, data, channels);
                prefill.observe(ready && !rx.skipped(), &meters);
            },
            move |_| failed.store(true, Ordering::Relaxed),
            None,
        )
        .map_err(|e| format!("Saída: {e}"))
    }

    pub fn open(
        input: (usize, &String),
        output: (usize, &String),
        monitor: Option<(usize, &String)>,
        params: Arc<EngineParams>,
        meters: Arc<Meters>,
        pad: Option<Mixer>,
        cancelled: impl Fn() -> bool,
    ) -> Result<Session, String> {
        let host = cpal::default_host();
        let mic = host
            .input_devices()
            .map_err(|e| e.to_string())?
            .nth(input.0)
            .ok_or("Entrada inexistente")?;
        let sink = host
            .output_devices()
            .map_err(|e| e.to_string())?
            .nth(output.0)
            .ok_or("Saída inexistente")?;
        crate::devices::verify(Some(input.1), mic.name().ok())?;
        crate::devices::verify(Some(output.1), sink.name().ok())?;
        let a = mic.default_input_config().map_err(|e| e.to_string())?;
        let b = sink.default_output_config().map_err(|e| e.to_string())?;
        let (from, to) = (a.sample_rate().0, b.sample_rate().0);
        let (tx, rx) = crate::ring::live(QUEUE, to);
        let mut source = Input::new(tx, params, meters.clone()).with_rates(from, to)?;
        source.pad = pad;
        let failed = Arc::new(AtomicBool::new(false));
        // Same device as the main output would play the voice twice.
        let monitor_failed = meters.monitor_failed.clone();
        let open_monitor = |(index, name)| -> Result<_, String> {
            let phones = host
                .output_devices()
                .map_err(|e| e.to_string())?
                .nth(index)
                .ok_or("Fone inexistente")?;
            crate::devices::verify(Some(name), phones.name().ok())?;
            let c = phones.default_output_config().map_err(|e| e.to_string())?;
            let rate = c.sample_rate().0;
            let (tx, rx) = crate::ring::live(QUEUE, rate);
            let route = Monitor::new(tx, rate)?;
            // Its own counters: gaps in the phones are not gaps in what others hear.
            let quiet = Arc::<Meters>::default();
            let stream = match c.sample_format() {
                SampleFormat::F32 => {
                    playback::<f32>(&phones, &c.config(), rx, quiet, monitor_failed.clone())
                }
                SampleFormat::I16 => {
                    playback::<i16>(&phones, &c.config(), rx, quiet, monitor_failed.clone())
                }
                SampleFormat::U16 => {
                    playback::<u16>(&phones, &c.config(), rx, quiet, monitor_failed.clone())
                }
                _ => return Err("Formato do fone incompatível".into()),
            }?;
            Ok((stream, route))
        };
        let monitor_stream =
            monitor
                .filter(|m| m.0 != output.0)
                .and_then(|choice| match open_monitor(choice) {
                    Ok((stream, route)) => {
                        source.monitor = Some(route);
                        Some(stream)
                    }
                    Err(_) => {
                        monitor_failed.store(true, Ordering::Relaxed);
                        None
                    }
                });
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
        if cancelled() {
            return Err("Abertura cancelada.".into());
        }
        input_stream.play().map_err(|e| e.to_string())?;
        output_stream.play().map_err(|e| e.to_string())?;
        if let Some(s) = &monitor_stream {
            if s.play().is_err() {
                monitor_failed.store(true, Ordering::Relaxed);
            }
        }
        Ok(Session {
            _streams: [input_stream, output_stream],
            _monitor: monitor_stream,
            failed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vozen_core::pipeline::LATENCY;

    #[test]
    fn mute_silences_every_output_and_comes_back() {
        let (tx, mut rx) = crate::ring::pair(20000);
        let p = Arc::new(EngineParams::new());
        let mut input = Input::new(tx, p.clone(), Arc::default());
        let mut take = |input: &mut Input, n: usize| {
            input.feed(&vec![0.25f32; n], 1);
            let mut out = vec![0.0f32; n];
            render(&mut rx, &mut out, 1);
            out
        };
        // Fill the queue up to the level the servo holds.
        take(&mut input, 10000);
        take(&mut input, 4800);
        p.set_muted(true);
        take(&mut input, 12000);
        assert!(take(&mut input, 4800).iter().all(|&x| x == 0.0));
        p.set_muted(false);
        take(&mut input, 12000);
        assert!(take(&mut input, 4800).iter().all(|&x| x > 0.2));
    }

    #[test]
    fn sounds_skip_the_gate_survive_mute_and_stay_under_the_ceiling() {
        use crate::pad::{pair, Clip, PadParams};
        let p = Arc::new(EngineParams::new());
        // Everything that would erase a sound mixed in too early.
        p.set_noise(1.0);
        p.set_gate_db(Some(-20.0));
        p.set_focus(1.0);
        p.set_muted(true);
        let pads = Arc::new(PadParams::default());
        pads.set(1.0, 0.25, 0.0);
        let (mut remote, mixer) = pair(pads.clone());
        let (tx, mut rx) = crate::ring::pair(200_000);
        let (phone_tx, mut phone) = crate::ring::pair(200_000);
        let mut input = Input::new(tx, p.clone(), Arc::default())
            .with_monitor(phone_tx, 48000)
            .unwrap()
            .with_pad(mixer);
        let tone = vozen_core::testsig::sine(1000.0, 0.5, 48000.0, 480_000);
        let sound: Arc<[i16]> = tone.iter().map(|x| crate::sound::to_i16(*x)).collect();
        let clip = |gain| Clip::new(sound.clone(), [0, 480_000], [0, 0], gain, false).unwrap();
        remote.play(1, clip(1.0), false);
        input.feed(&vec![0.0f32; 100_800], 1);
        let mut out = vec![0.0f32; 96_000];
        render(&mut rx, &mut out, 1);
        let level =
            |x: &[f32]| vozen_core::testsig::goertzel_db(&x[48_000..52_800], 1000.0, 48000.0);
        assert!((level(&out) + 6.02).abs() < 0.1, "{}", level(&out));
        render(&mut phone, &mut out, 1);
        assert!((level(&out) + 18.06).abs() < 0.1, "{}", level(&out));
        // Voice and a sound far too loud together: the limiter still holds the ceiling.
        remote.play(2, clip(8.0), false);
        input.feed(&vec![0.9f32; 90_000], 1);
        render(&mut rx, &mut out, 1);
        let ceiling = vozen_core::dsp::db_to_linear(-1.0) + 1e-4;
        assert!(out.iter().all(|x| x.abs() <= ceiling));
    }

    #[test]
    fn delay_is_smoothed_and_never_absurd() {
        let m = Meters::default();
        m.delay(0, 0.010);
        m.delay(1, 0.020);
        assert!((m.delay_ms() - 30.0).abs() < 0.1);
        m.delay(0, f64::MAX);
        m.delay(1, -1.0);
        assert!(m.delay_ms() < 100.0);
    }

    #[test]
    fn gain_across_large_callback() {
        let (tx, mut rx) = crate::ring::pair(4096);
        let p = Arc::new(EngineParams::new());
        p.set_gain_db(6.0);
        let mut input = Input::new(tx, p, Arc::default());
        input.feed(&[0.25; 2048], 1);
        let mut out = [0.0f32; 2047];
        render(&mut rx, &mut out, 1);
        assert!(out[..LATENCY].iter().all(|&s| s == 0.0));
        assert!(out[LATENCY..]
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
        assert_eq!(out[LATENCY - 1], 0.0);
        assert!((out[LATENCY] - 0.5).abs() < 1e-6);
        assert_eq!(out[LATENCY + 1], 0.0);
    }

    #[test]
    fn bypass_preserves_delay_and_new_stream_has_no_residual_state() {
        let p = Arc::new(EngineParams::new());
        let len = LATENCY + 16;
        let (tx_a, mut rx_a) = crate::ring::pair(len * 2);
        let mut a = Input::new(tx_a, p.clone(), Arc::default());
        let mut pulse = vec![0.0f32; len];
        pulse[0] = 0.5;
        p.set_bypass(true);
        a.feed(&pulse, 1);
        let mut out_a = vec![0.0f32; len - 1];
        render(&mut rx_a, &mut out_a, 1);
        assert!(out_a[..LATENCY].iter().all(|&s| s == 0.0));
        assert!((out_a[LATENCY] - 0.5).abs() < 1e-6);

        // Second stream instance must start clean with zero residual samples.
        let (tx_b, mut rx_b) = crate::ring::pair(len * 2);
        let mut b = Input::new(tx_b, p, Arc::default());
        b.feed(&vec![0.0f32; len], 1);
        let mut out_b = vec![0.0f32; len - 1];
        render(&mut rx_b, &mut out_b, 1);
        assert!(out_b.iter().all(|&s| s == 0.0));
    }

    #[test]
    fn other_device_rates_keep_pitch_and_duration() {
        for (from, to) in [
            (44100, 48000),
            (48000, 44100),
            (44100, 44100),
            (16000, 48000),
        ] {
            let (tx, mut rx) = crate::ring::pair(2 * to as usize);
            let meters = Arc::<Meters>::default();
            let mut input = Input::new(tx, Arc::default(), meters.clone())
                .with_rates(from, to)
                .unwrap();
            let x = vozen_core::testsig::sine(1000.0, 0.5, from as f32, from as usize * 51 / 50);
            for block in x.chunks(441) {
                input.feed(block, 1);
            }
            assert_eq!(meters.xruns(), 0);
            let mut out = vec![0.0f32; to as usize];
            render(&mut rx, &mut out, 1);
            let mid = &out[to as usize / 2..][..to as usize / 5];
            let level = vozen_core::testsig::goertzel_db(mid, 1000.0, to as f32);
            assert!((level + 6.02).abs() < 0.2, "{from}->{to}: {level} dB");
        }
        let (tx, _rx) = crate::ring::pair(8);
        assert!(Input::new(tx, Arc::default(), Arc::default())
            .with_rates(44101, 48000)
            .is_err());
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
    fn failed_monitor_leaves_main_output_running() {
        let (tx, mut rx) = crate::ring::pair(8192);
        let (phone_tx, mut phone) = crate::ring::pair(8192);
        let meters = Arc::<Meters>::default();
        let params = Arc::new(EngineParams::new());
        params.set_monitor(true);
        let mut input = Input::new(tx, params, meters.clone())
            .with_monitor(phone_tx, 48000)
            .unwrap();
        meters.monitor_failed.store(true, Order::Relaxed);
        input.feed(&[0.25f32; 4096], 1);
        let mut out = [0.0f32; 4095];
        assert!(!render(&mut phone, &mut out, 1));
        assert!(render(&mut rx, &mut out, 1));
        assert!((out[4000] - 0.25).abs() < 0.01);
    }

    #[test]
    fn monitor_is_silent_until_switched_on() {
        let p = Arc::new(EngineParams::new());
        let (tx, _rx) = crate::ring::pair(16_384);
        let (phone_tx, mut phone) = crate::ring::pair(8_192);
        let mut input = Input::new(tx, p.clone(), Arc::default())
            .with_monitor(phone_tx, 48000)
            .unwrap();
        input.feed(&[0.25f32; 4800], 1);
        let mut out = [1.0f32; 4799];
        render(&mut phone, &mut out, 1);
        assert!(out.iter().all(|&s| s == 0.0));
        p.set_monitor(true);
        input.feed(&[0.25f32; 4800], 1);
        render(&mut phone, &mut out, 1);
        assert!((out[4000] - 0.25).abs() < 0.01);
    }

    #[test]
    fn fake_duplex() {
        let frames = LATENCY + 8;
        let (tx, mut rx) = crate::ring::pair(frames * 2);
        let meters = Arc::<Meters>::default();
        let mut input = Input::new(tx, Arc::new(EngineParams::new()), meters.clone());
        let mut block = [1i16; 8];
        render(&mut rx, &mut block, 2);
        assert_eq!(block, [0; 8]);
        // Warm up the fixed delay with a constant stereo signal.
        input.feed(&[0.25f32; LATENCY * 2], 2);
        assert!((meters.input.take().peak_db + 12.04).abs() < 0.1);
        assert!(meters.output.take().peak_db <= -90.0);

        input.feed(&[0.25f32; 16], 2);
        let mut drain = vec![0i16; LATENCY * 2];
        render(&mut rx, &mut drain, 2);
        assert!(drain.iter().all(|&s| s == 0));
        assert!((meters.input.take().peak_db + 12.04).abs() < 0.1);
        assert!((meters.output.take().peak_db + 12.04).abs() < 0.1);

        render(&mut rx, &mut block, 2);
        assert_eq!(block, [8192; 8]);
        input.feed(&[0.0; 2048], 1);
        assert_eq!(meters.xruns(), 1);
    }
}
