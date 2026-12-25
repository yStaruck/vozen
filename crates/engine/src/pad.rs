//! Soundpad mixer. The window sends commands through a queue; the audio thread mixes, never
//! allocates, frees or waits, and sends back the memory of what it finished playing.
//!
//! Sounds enter after noise reduction, gate and focus, which would erase them, and before the
//! limiter, so voice plus sounds never pass the ceiling.
use rtrb::{Consumer, Producer, PushError, RingBuffer};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    Arc,
};
use vozen_core::params::AtomicF32;

/// Sounds that can be heard at once.
pub const VOICES: usize = 16;
/// Above this the oldest sound fades out, so there is always room for one more.
const BUSY: usize = 12;
const QUEUE: usize = 64;
/// Fade when a sound is stopped or the pad paused (15 ms at 48 kHz).
const RELEASE: f32 = 1.0 / 720.0;
/// Shortest fade where a sound was cut, so the cut never clicks (2 ms).
const EDGE: usize = 96;
/// Room for the recorder to be half a second late.
const TAP: usize = 24_000;
/// Two seconds: a session is written to disk, and disks stall.
const MIX: usize = 96_000;

pub type Samples = Arc<[i16]>;

/// A sound ready to play: mono, 48 kHz.
pub struct Clip {
    samples: Samples,
    start: usize,
    end: usize,
    fade_in: usize,
    fade_out: usize,
    gain: f32,
    repeat: bool,
}

impl Clip {
    /// Positions and fades are in samples and are corrected to fit the sound. `None` if
    /// nothing is left to play.
    pub fn new(
        samples: Samples,
        [start, end]: [usize; 2],
        [fade_in, fade_out]: [usize; 2],
        gain: f32,
        repeat: bool,
    ) -> Option<Self> {
        let end = end.min(samples.len());
        if start >= end || !gain.is_finite() {
            return None;
        }
        let edge = |cut: bool, fade: usize| if cut { fade.max(EDGE) } else { fade };
        let length = end - start;
        Some(Self {
            fade_in: edge(start > 0, fade_in).min(length),
            fade_out: edge(end < samples.len(), fade_out).min(length),
            samples,
            start,
            end,
            gain: gain.clamp(0.0, 16.0),
            repeat,
        })
    }
}

enum Command {
    Play { id: u32, clip: Clip, alone: bool },
    Stop(u32),
    StopAll,
}

/// Volumes read by the audio thread on every block.
#[derive(Debug, Default)]
pub struct PadParams {
    /// Linear gain of the sounds for the others and for the user's phones.
    others: AtomicF32,
    me: AtomicF32,
    /// How far the voice goes down while a sound plays for the others, in dB. 0 is off.
    duck_db: AtomicF32,
    paused: AtomicBool,
}

impl PadParams {
    pub fn set(&self, others: f32, me: f32, duck_db: f32) {
        let gain = |v: f32| {
            if v.is_finite() {
                v.clamp(0.0, 2.0)
            } else {
                0.0
            }
        };
        self.others.store(gain(others));
        self.me.store(gain(me));
        let duck = if duck_db.is_finite() { duck_db } else { 0.0 };
        self.duck_db.store(duck.clamp(0.0, 40.0));
    }
    pub fn set_paused(&self, on: bool) {
        self.paused.store(on, Relaxed);
    }
    pub fn paused(&self) -> bool {
        self.paused.load(Relaxed)
    }
}

/// Sound and progress (0 to 1000) of each voice, packed so both are read together.
type Status = [AtomicU64; VOICES];

/// The window side.
pub struct Remote {
    tx: Producer<Command>,
    trash: Consumer<Samples>,
    status: Arc<Status>,
    tap: Option<Consumer<f32>>,
    tapping: Arc<AtomicBool>,
    mix: Option<Consumer<f32>>,
    mixing: Arc<AtomicBool>,
}

impl Remote {
    /// `alone` fades out everything else first. False when the queue is full.
    pub fn play(&mut self, id: u32, clip: Clip, alone: bool) -> bool {
        self.collect();
        self.tx.push(Command::Play { id, clip, alone }).is_ok()
    }
    pub fn stop(&mut self, id: u32) {
        let _ = self.tx.push(Command::Stop(id));
    }
    pub fn stop_all(&mut self) {
        let _ = self.tx.push(Command::StopAll);
    }
    /// Frees finished sounds. Call it now and then, from any thread but the audio one.
    pub fn collect(&mut self) {
        while self.trash.pop().is_ok() {}
    }
    /// Sounds playing now with their progress, from 0 to 1.
    pub fn playing(&self) -> Vec<(u32, f32)> {
        let slots = self.status.iter().map(|s| s.load(Relaxed));
        slots
            .filter(|s| *s != 0)
            .map(|s| ((s >> 32) as u32, (s as u32) as f32 / 1000.0))
            .collect()
    }
    /// Starts copying the treated voice, before mute and sounds. The consumer comes back
    /// through [`Remote::end_tap`]; `None` while another recording holds it.
    pub fn begin_tap(&mut self) -> Option<Consumer<f32>> {
        let mut rx = self.tap.take()?;
        while rx.pop().is_ok() {}
        self.tapping.store(true, Relaxed);
        Some(rx)
    }
    /// Same as [`Remote::begin_tap`], for everything the others hear.
    pub fn begin_mix(&mut self) -> Option<Consumer<f32>> {
        let mut rx = self.mix.take()?;
        while rx.pop().is_ok() {}
        self.mixing.store(true, Relaxed);
        Some(rx)
    }
    pub fn end_mix(&mut self, rx: Consumer<f32>) {
        self.mixing.store(false, Relaxed);
        self.mix = Some(rx);
    }
    pub fn end_tap(&mut self, rx: Consumer<f32>) {
        self.tapping.store(false, Relaxed);
        self.tap = Some(rx);
    }
}

struct Voice {
    id: u32,
    clip: Clip,
    at: usize,
    played: usize,
    /// Goes from 1 to 0 once the sound was told to stop.
    level: f32,
    leaving: bool,
}

impl Voice {
    fn next(&mut self) -> Option<f32> {
        let c = &self.clip;
        if self.at >= c.end {
            if !c.repeat {
                return None;
            }
            self.at = c.start;
        }
        let mut x = f32::from(c.samples[self.at]) * (1.0 / 32768.0) * c.gain;
        if self.played < c.fade_in {
            x *= self.played as f32 / c.fade_in as f32;
        }
        let left = c.end - self.at;
        if !c.repeat && left < c.fade_out {
            x *= left as f32 / c.fade_out as f32;
        }
        if self.leaving {
            self.level -= RELEASE;
            if self.level <= 0.0 {
                return None;
            }
            x *= self.level;
        }
        self.at += 1;
        self.played = self.played.saturating_add(1);
        Some(x)
    }
    fn progress(&self) -> u64 {
        ((self.at - self.clip.start) * 1000 / (self.clip.end - self.clip.start)) as u64
    }
}

/// The audio side.
pub struct Mixer {
    rx: Consumer<Command>,
    trash: Producer<Samples>,
    status: Arc<Status>,
    params: Arc<PadParams>,
    tap: Producer<f32>,
    tapping: Arc<AtomicBool>,
    mix: Producer<f32>,
    mixing: Arc<AtomicBool>,
    voices: [Option<Voice>; VOICES],
    others: f32,
    me: f32,
    duck: f32,
    /// 1 while playing, 0 when paused.
    run: f32,
}

pub fn pair(params: Arc<PadParams>) -> (Remote, Mixer) {
    let (tx, rx) = RingBuffer::new(QUEUE);
    // Everything that can be waiting or playing fits here.
    let (trash_tx, trash_rx) = RingBuffer::new(QUEUE + VOICES);
    let (tap_tx, tap_rx) = RingBuffer::new(TAP);
    let status: Arc<Status> = Arc::default();
    let tapping: Arc<AtomicBool> = Arc::default();
    let (mix_tx, mix_rx) = RingBuffer::new(MIX);
    let mixing: Arc<AtomicBool> = Arc::default();
    let remote = Remote {
        tx,
        trash: trash_rx,
        status: status.clone(),
        tap: Some(tap_rx),
        tapping: tapping.clone(),
        mix: Some(mix_rx),
        mixing: mixing.clone(),
    };
    let mixer = Mixer {
        rx,
        trash: trash_tx,
        status,
        tap: tap_tx,
        tapping,
        mix: mix_tx,
        mixing,
        voices: Default::default(),
        others: params.others.load(),
        me: params.me.load(),
        duck: 1.0,
        run: if params.paused() { 0.0 } else { 1.0 },
        params,
    };
    (remote, mixer)
}

/// Hands the memory back. If nobody collects it, losing it beats freeing it here.
fn discard(trash: &mut Producer<Samples>, samples: Samples) {
    if let Err(PushError::Full(samples)) = trash.push(samples) {
        std::mem::forget(samples);
    }
}

impl Mixer {
    fn obey(&mut self) {
        while let Ok(command) = self.rx.pop() {
            match command {
                Command::Play { id, clip, alone } => self.play(id, clip, alone),
                Command::Stop(id) => self.leave(|v| v.id == id),
                Command::StopAll => self.leave(|_| true),
            }
        }
    }

    fn leave(&mut self, which: impl Fn(&Voice) -> bool) {
        for v in self.voices.iter_mut().flatten().filter(|v| which(v)) {
            v.leaving = true;
        }
    }

    fn play(&mut self, id: u32, clip: Clip, alone: bool) {
        if alone {
            self.leave(|_| true);
        }
        let staying = || self.voices.iter().flatten().filter(|v| !v.leaving);
        if staying().count() >= BUSY {
            let oldest = staying().map(|v| v.played).max();
            if let Some(v) = self
                .voices
                .iter_mut()
                .flatten()
                .find(|v| !v.leaving && Some(v.played) == oldest)
            {
                v.leaving = true;
            }
        }
        match self.voices.iter_mut().find(|v| v.is_none()) {
            Some(slot) => {
                *slot = Some(Voice {
                    id,
                    at: clip.start,
                    clip,
                    played: 0,
                    level: 1.0,
                    leaving: false,
                });
            }
            None => discard(&mut self.trash, clip.samples),
        }
    }

    /// Copies the voice to a recording in progress.
    pub fn record(&mut self, voice: &[f32]) {
        if self.tapping.load(Relaxed) {
            for &x in voice {
                let _ = self.tap.push(x);
            }
        }
    }

    /// Copies what the others hear to a session recording in progress.
    pub fn record_mix(&mut self, block: &[f32]) {
        if self.mixing.load(Relaxed) {
            for &x in block {
                let _ = self.mix.push(x);
            }
        }
    }

    /// Adds the sounds to both mixes, lowering the voice already in them if asked to.
    pub fn mix(&mut self, others: &mut [f32], me: &mut [f32]) {
        self.obey();
        let goal = if self.params.paused() { 0.0 } else { 1.0 };
        let (to_others, to_me) = (self.params.others.load(), self.params.me.load());
        let busy = self.voices.iter().flatten().any(|v| !v.leaving);
        let duck = if busy && goal > 0.0 && to_others > 0.0 {
            vozen_core::dsp::db_to_linear(-self.params.duck_db.load())
        } else {
            1.0
        };
        if !busy && self.duck > 0.9999 && self.voices.iter().all(Option::is_none) {
            // Nothing to do: the voice goes through untouched, and volumes jump unheard.
            (self.others, self.me, self.duck, self.run) = (to_others, to_me, 1.0, goal);
            return;
        }
        for (o, m) in others.iter_mut().zip(me) {
            // Down in about 30 ms, back in about a quarter of a second.
            let speed = if duck < self.duck {
                1.0 / 1440.0
            } else {
                1.0 / 12_000.0
            };
            self.duck += (duck - self.duck) * speed;
            *o *= self.duck;
            *m *= self.duck;
            self.others += (to_others - self.others) * (1.0 / 480.0);
            self.me += (to_me - self.me) * (1.0 / 480.0);
            self.run += (goal - self.run).clamp(-RELEASE, RELEASE);
            if self.run <= 0.0 {
                // Paused: positions stay. A stopped sound leaves without being heard.
                continue;
            }
            let mut sum = 0.0;
            for slot in &mut self.voices {
                let Some(voice) = slot else { continue };
                match voice.next() {
                    Some(x) => sum += x,
                    None => {
                        if let Some(done) = slot.take() {
                            discard(&mut self.trash, done.clip.samples);
                        }
                    }
                }
            }
            sum *= self.run;
            *o += sum * self.others;
            *m += sum * self.me;
        }
        if self.run <= 0.0 {
            for slot in &mut self.voices {
                if slot.as_ref().is_some_and(|v| v.leaving) {
                    if let Some(done) = slot.take() {
                        discard(&mut self.trash, done.clip.samples);
                    }
                }
            }
        }
        for (slot, voice) in self.status.iter().zip(&self.voices) {
            let shown = voice.as_ref().filter(|v| !v.leaving);
            let packed = shown.map_or(0, |v| (u64::from(v.id) << 32) | v.progress());
            slot.store(packed, Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF: i16 = 16384;

    fn setup(others: f32, me: f32, duck: f32) -> (Remote, Mixer, Arc<PadParams>) {
        let params = Arc::new(PadParams::default());
        params.set(others, me, duck);
        let (remote, mixer) = pair(params.clone());
        (remote, mixer, params)
    }
    fn flat(n: usize) -> Samples {
        vec![HALF; n].into()
    }
    fn clip(n: usize, repeat: bool) -> Clip {
        Clip::new(flat(n), [0, n], [0, 0], 1.0, repeat).unwrap()
    }
    /// Mixes over a constant voice and returns what the others and the user hear.
    fn run(mixer: &mut Mixer, voice: f32, n: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut o, mut m) = (vec![voice; n], vec![0.0; n]);
        for (o, m) in o.chunks_mut(100).zip(m.chunks_mut(100)) {
            mixer.mix(o, m);
        }
        (o, m)
    }

    #[test]
    fn each_side_has_its_own_volume_and_the_memory_comes_back() {
        let (mut remote, mut mixer, _) = setup(1.0, 0.5, 0.0);
        let sound = flat(1000);
        let clip = Clip::new(sound.clone(), [0, 1000], [0, 0], 1.0, false).unwrap();
        assert!(remote.play(7, clip, false));
        let (o, m) = run(&mut mixer, 0.1, 500);
        assert!((o[300] - 0.6).abs() < 1e-4 && (m[300] - 0.25).abs() < 1e-4);
        assert_eq!(remote.playing(), [(7, 0.5)]);
        let (o, _) = run(&mut mixer, 0.1, 1000);
        assert!((o[999] - 0.1).abs() < 1e-6);
        assert!(remote.playing().is_empty());
        assert_eq!(Arc::strong_count(&sound), 2);
        remote.collect();
        assert_eq!(Arc::strong_count(&sound), 1);
    }

    #[test]
    fn cut_fades_and_gain_follow_the_clip() {
        let samples: Samples = (0..10_000)
            .map(|i| if i < 5000 { 0 } else { HALF })
            .collect();
        let clip = Clip::new(samples, [5000, 9000], [1000, 1000], 0.5, false).unwrap();
        let (mut remote, mut mixer, _) = setup(1.0, 1.0, 0.0);
        remote.play(1, clip, false);
        let (o, _) = run(&mut mixer, 0.0, 4100);
        assert!(o[0].abs() < 1e-3);
        assert!((o[500] - 0.125).abs() < 1e-3, "{}", o[500]);
        assert!((o[2000] - 0.25).abs() < 1e-3);
        assert!((o[3500] - 0.125).abs() < 1e-3);
        assert_eq!(o[4001], 0.0);
        assert!(Clip::new(flat(10), [10, 10], [0, 0], 1.0, false).is_none());
        assert!(Clip::new(flat(10), [0, 10], [0, 0], f32::NAN, false).is_none());
        assert!(Clip::new(flat(0), [0, 10], [0, 0], 1.0, false).is_none());
    }

    #[test]
    fn repeat_goes_on_until_stopped_without_a_click() {
        let (mut remote, mut mixer, _) = setup(1.0, 1.0, 0.0);
        remote.play(1, clip(300, true), false);
        let (o, _) = run(&mut mixer, 0.0, 5000);
        assert!(o[1000..].iter().all(|x| (x - 0.5).abs() < 1e-4));
        remote.stop(1);
        let (o, _) = run(&mut mixer, 0.0, 1000);
        assert!(o.windows(2).all(|w| (w[0] - w[1]).abs() < 0.002));
        assert_eq!(o[999], 0.0);
        assert!(remote.playing().is_empty());
    }

    #[test]
    fn one_at_a_time_or_layered() {
        let (mut remote, mut mixer, _) = setup(1.0, 1.0, 0.0);
        remote.play(1, clip(90_000, false), false);
        remote.play(2, clip(90_000, false), false);
        let (o, _) = run(&mut mixer, 0.0, 1000);
        assert!((o[900] - 1.0).abs() < 1e-3);
        remote.play(3, clip(90_000, false), true);
        let (o, _) = run(&mut mixer, 0.0, 1000);
        assert!((o[900] - 0.5).abs() < 1e-3);
        assert_eq!(remote.playing()[0].0, 3);
    }

    #[test]
    fn pause_keeps_the_place_and_stop_works_while_paused() {
        let (mut remote, mut mixer, params) = setup(1.0, 1.0, 0.0);
        remote.play(1, clip(10_000, false), false);
        run(&mut mixer, 0.0, 2000);
        params.set_paused(true);
        run(&mut mixer, 0.0, 1000);
        let at = remote.playing()[0].1;
        let (o, _) = run(&mut mixer, 0.2, 20_000);
        assert!(o.iter().all(|x| (x - 0.2).abs() < 1e-6));
        assert_eq!(remote.playing()[0].1, at);
        params.set_paused(false);
        let (o, _) = run(&mut mixer, 0.0, 2000);
        assert!((o[1000] - 0.5).abs() < 1e-3);
        params.set_paused(true);
        run(&mut mixer, 0.0, 1000);
        remote.stop_all();
        run(&mut mixer, 0.0, 100);
        assert!(remote.playing().is_empty());
        params.set_paused(false);
        let (o, _) = run(&mut mixer, 0.0, 2000);
        assert!(o.iter().all(|x| x.abs() < 1e-3));
    }

    #[test]
    fn voice_goes_down_only_while_others_hear_a_sound() {
        let (mut remote, mut mixer, params) = setup(1.0, 1.0, 20.0);
        let silent = |n: usize| Clip::new(vec![0; n].into(), [0, n], [0, 0], 1.0, false).unwrap();
        remote.play(1, silent(48_000), false);
        let (o, _) = run(&mut mixer, 0.5, 47_000);
        assert!((o[46_000] - 0.05).abs() < 1e-3);
        assert!(o.windows(2).all(|w| (w[0] - w[1]).abs() < 0.001));
        let (o, _) = run(&mut mixer, 0.5, 150_000);
        assert!((o[149_999] - 0.5).abs() < 1e-3);
        params.set(0.0, 1.0, 20.0);
        remote.play(1, silent(48_000), false);
        let (o, _) = run(&mut mixer, 0.5, 40_000);
        assert!((o[39_000] - 0.5).abs() < 1e-3);
    }

    #[test]
    fn a_burst_of_presses_never_runs_out_of_room() {
        let (mut remote, mut mixer, _) = setup(0.05, 0.05, 0.0);
        let sound = flat(480_000);
        for id in 1..500 {
            let clip = Clip::new(sound.clone(), [0, 480_000], [0, 0], 1.0, false).unwrap();
            assert!(remote.play(id, clip, false));
            run(&mut mixer, 0.0, 300);
            assert!(remote.playing().iter().any(|p| p.0 == id), "{id}");
            assert!(remote.playing().len() <= BUSY);
        }
        remote.stop_all();
        run(&mut mixer, 0.0, 2000);
        remote.collect();
        assert_eq!(Arc::strong_count(&sound), 1);
    }

    #[test]
    fn recording_gets_the_voice_only_while_asked() {
        let (mut remote, mut mixer, _) = setup(1.0, 1.0, 0.0);
        mixer.record(&[0.1; 50]);
        let mut rx = remote.begin_tap().unwrap();
        assert!(remote.begin_tap().is_none());
        mixer.record(&[0.3; 50]);
        let got: Vec<f32> = std::iter::from_fn(|| rx.pop().ok()).collect();
        assert_eq!(got, [0.3; 50]);
        remote.end_tap(rx);
        assert!(remote.begin_tap().is_some());
    }
}
