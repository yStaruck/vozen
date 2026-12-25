//! Live parameters shared between the UI thread and the audio thread.
//!
//! The UI writes, the audio callback reads, and nobody waits: every value is
//! a single atomic, so there are no locks and no allocation on the audio side.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::{dsp::clamp_gain_db, effects::Effect};

/// An `f32` that can be shared between threads without a lock
/// (stored as its bit pattern in an `AtomicU32`).
#[derive(Debug)]
pub struct AtomicF32 {
    bits: AtomicU32,
}

impl AtomicF32 {
    pub fn new(value: f32) -> Self {
        Self {
            bits: AtomicU32::new(value.to_bits()),
        }
    }

    /// Read the latest value. `Relaxed` is enough: each parameter stands alone.
    pub fn load(&self) -> f32 {
        f32::from_bits(self.bits.load(Ordering::Relaxed))
    }

    pub fn store(&self, value: f32) {
        self.bits.store(value.to_bits(), Ordering::Relaxed);
    }
}

impl Default for AtomicF32 {
    fn default() -> Self {
        Self::new(0.0)
    }
}

/// Default output ceiling for the safety limiter, in dBFS.
pub const DEFAULT_CEILING_DB: f32 = -1.0;

/// Everything the audio engine reads on every block. Share it with `Arc<EngineParams>`.
fn unit(v: f32) -> f32 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(0.0, 1.0)
    }
}

#[derive(Debug)]
pub struct EngineParams {
    gain_db: AtomicF32,
    ceiling_db: AtomicF32,
    noise: AtomicF32,
    /// Negative infinity means off.
    gate_db: AtomicF32,
    bypass: AtomicBool,
    muted: AtomicBool,
    focus: AtomicF32,
    /// NaN while not calibrated.
    voice_ref: AtomicF32,
    calibration_request: AtomicU32,
    calibration_left: AtomicU32,
    calibration_ok: AtomicBool,
    focus_db: AtomicF32,
    auto_level: AtomicBool,
    low_cut: AtomicBool,
    tone: [AtomicF32; 3],
    deess: AtomicF32,
    compressor: AtomicF32,
    effect: AtomicU32,
    intensity: AtomicF32,
    effect_delay: AtomicF32,
    monitor: AtomicBool,
}

impl Default for EngineParams {
    fn default() -> Self {
        Self {
            gain_db: AtomicF32::new(0.0),
            ceiling_db: AtomicF32::new(DEFAULT_CEILING_DB),
            noise: AtomicF32::new(0.0),
            gate_db: AtomicF32::new(f32::NEG_INFINITY),
            bypass: AtomicBool::new(false),
            muted: AtomicBool::new(false),
            focus: AtomicF32::default(),
            voice_ref: AtomicF32::new(f32::NAN),
            calibration_request: AtomicU32::new(0),
            calibration_left: AtomicU32::new(0),
            calibration_ok: AtomicBool::new(false),
            focus_db: AtomicF32::default(),
            auto_level: AtomicBool::new(false),
            low_cut: AtomicBool::new(false),
            tone: Default::default(),
            deess: AtomicF32::default(),
            compressor: AtomicF32::default(),
            effect: AtomicU32::new(0),
            intensity: AtomicF32::new(0.5),
            effect_delay: AtomicF32::default(),
            monitor: AtomicBool::new(false),
        }
    }
}

impl EngineParams {
    pub fn new() -> Self {
        Self::default()
    }

    /// Input gain in dB, always inside the safe range (-20 to +40 dB).
    pub fn gain_db(&self) -> f32 {
        self.gain_db.load()
    }

    /// Set the input gain. Out-of-range or NaN values are clamped, never stored raw.
    pub fn set_gain_db(&self, db: f32) {
        self.gain_db.store(clamp_gain_db(db));
    }

    /// Limiter ceiling in dBFS (between -24 and 0).
    pub fn ceiling_db(&self) -> f32 {
        self.ceiling_db.load()
    }

    pub fn set_ceiling_db(&self, db: f32) {
        let db = if db.is_nan() { DEFAULT_CEILING_DB } else { db };
        self.ceiling_db.store(db.clamp(-24.0, 0.0));
    }

    /// Noise suppression strength, from 0 (off) to 1 (full).
    pub fn noise(&self) -> f32 {
        self.noise.load()
    }

    pub fn set_noise(&self, strength: f32) {
        let strength = if strength.is_nan() { 0.0 } else { strength };
        self.noise.store(strength.clamp(0.0, 1.0));
    }

    /// Level in dBFS that opens the noise gate, or `None` when it is off.
    pub fn gate_db(&self) -> Option<f32> {
        Some(self.gate_db.load()).filter(|db| db.is_finite())
    }

    /// Set the gate threshold (-80 to -20 dBFS). `None` or NaN turns it off.
    pub fn set_gate_db(&self, db: Option<f32>) {
        let db = db.filter(|v| !v.is_nan()).map(|v| v.clamp(-80.0, -20.0));
        self.gate_db.store(db.unwrap_or(f32::NEG_INFINITY));
    }

    /// When true, the engine passes the microphone through untouched.
    /// "Focus on my voice" strength, 0 (off) to 1.
    pub fn focus(&self) -> f32 {
        self.focus.load()
    }

    pub fn set_focus(&self, strength: f32) {
        self.focus.store(unit(strength));
    }

    /// Calibrated level of the near voice in dBFS.
    pub fn voice_ref(&self) -> Option<f32> {
        Some(self.voice_ref.load()).filter(|db| db.is_finite())
    }

    pub fn set_voice_ref(&self, db: Option<f32>) {
        let db = db.filter(|v| v.is_finite()).map(|v| v.clamp(-60.0, -3.0));
        self.voice_ref.store(db.unwrap_or(f32::NAN));
    }

    /// Start listening for 5 seconds to learn the near voice.
    pub fn calibrate(&self) {
        self.calibration_left
            .store(crate::focus::CALIBRATION, Ordering::Relaxed);
        self.calibration_ok.store(false, Ordering::Relaxed);
        self.calibration_request.fetch_add(1, Ordering::Relaxed);
    }

    pub fn calibration_request(&self) -> u32 {
        self.calibration_request.load(Ordering::Relaxed)
    }

    /// Frames still to hear, and whether the last finished calibration worked.
    pub fn calibration(&self) -> (u32, bool) {
        (
            self.calibration_left.load(Ordering::Relaxed),
            self.calibration_ok.load(Ordering::Relaxed),
        )
    }

    pub(crate) fn publish_calibration(&self, left: u32, ok: bool) {
        self.calibration_ok.store(ok, Ordering::Relaxed);
        self.calibration_left.store(left, Ordering::Relaxed);
    }

    /// How much the voice focus is turning the sound down right now (0 or negative dB).
    pub fn focus_db(&self) -> f32 {
        self.focus_db.load()
    }

    pub(crate) fn publish_focus_db(&self, db: f32) {
        self.focus_db.store(db);
    }

    pub fn auto_level(&self) -> bool {
        self.auto_level.load(Ordering::Relaxed)
    }

    pub fn set_auto_level(&self, on: bool) {
        self.auto_level.store(on, Ordering::Relaxed);
    }

    pub fn low_cut(&self) -> bool {
        self.low_cut.load(Ordering::Relaxed)
    }

    pub fn set_low_cut(&self, on: bool) {
        self.low_cut.store(on, Ordering::Relaxed);
    }

    /// Bass, presence and brilliance in dB.
    pub fn tone(&self) -> [f32; 3] {
        [
            self.tone[0].load(),
            self.tone[1].load(),
            self.tone[2].load(),
        ]
    }

    pub fn set_tone(&self, db: [f32; 3]) {
        for (slot, v) in self.tone.iter().zip(db) {
            slot.store(if v.is_nan() { 0.0 } else { v.clamp(-9.0, 9.0) });
        }
    }

    pub fn deess(&self) -> f32 {
        self.deess.load()
    }

    pub fn set_deess(&self, amount: f32) {
        self.deess.store(unit(amount));
    }

    pub fn compressor(&self) -> f32 {
        self.compressor.load()
    }

    pub fn set_compressor(&self, amount: f32) {
        self.compressor.store(unit(amount));
    }

    pub fn effect(&self) -> Effect {
        let i = self.effect.load(Ordering::Relaxed) as usize;
        Effect::ALL.get(i).copied().unwrap_or_default()
    }

    pub fn intensity(&self) -> f32 {
        self.intensity.load()
    }

    pub fn set_effect(&self, effect: Effect, intensity: f32) {
        self.intensity.store(unit(intensity));
        self.effect.store(effect as u32, Ordering::Relaxed);
    }

    /// Extra delay of the active effect, in samples.
    pub fn effect_delay(&self) -> f32 {
        self.effect_delay.load()
    }

    pub(crate) fn publish_effect_delay(&self, samples: f32) {
        self.effect_delay.store(samples);
    }

    /// Whether the treated voice is also played to the monitor device.
    pub fn monitor(&self) -> bool {
        self.monitor.load(Ordering::Relaxed)
    }

    pub fn set_monitor(&self, on: bool) {
        self.monitor.store(on, Ordering::Relaxed);
    }

    /// Whether the outputs get silence, with the engine still running.
    pub fn muted(&self) -> bool {
        self.muted.load(Ordering::Relaxed)
    }

    pub fn set_muted(&self, on: bool) {
        self.muted.store(on, Ordering::Relaxed);
    }

    pub fn bypass(&self) -> bool {
        self.bypass.load(Ordering::Relaxed)
    }

    pub fn set_bypass(&self, on: bool) {
        self.bypass.store(on, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;

    #[test]
    fn atomic_f32_round_trips_exact_bits() {
        let a = AtomicF32::default();
        for v in [0.0, -0.0, 1.5, -123.456, f32::MIN_POSITIVE, f32::INFINITY] {
            a.store(v);
            assert_eq!(a.load().to_bits(), v.to_bits());
        }
    }

    #[test]
    fn gain_is_clamped_and_nan_safe() {
        let p = EngineParams::new();
        p.set_gain_db(100.0);
        assert_eq!(p.gain_db(), 40.0);
        p.set_gain_db(-100.0);
        assert_eq!(p.gain_db(), -20.0);
        p.set_gain_db(f32::NAN);
        assert!(p.gain_db().is_finite());
    }

    #[test]
    fn ceiling_stays_in_range() {
        let p = EngineParams::new();
        assert_eq!(p.ceiling_db(), DEFAULT_CEILING_DB);
        p.set_ceiling_db(6.0);
        assert_eq!(p.ceiling_db(), 0.0);
        p.set_ceiling_db(f32::NAN);
        assert_eq!(p.ceiling_db(), DEFAULT_CEILING_DB);
        for (set, get) in [(0.8, 0.8), (3.0, 1.0), (-1.0, 0.0), (f32::NAN, 0.0)] {
            p.set_noise(set);
            assert_eq!(p.noise(), get);
        }
        assert_eq!(p.gate_db(), None);
        for (set, get) in [
            (Some(-50.0), Some(-50.0)),
            (Some(0.0), Some(-20.0)),
            (Some(f32::NAN), None),
            (Some(f32::NEG_INFINITY), Some(-80.0)),
            (None, None),
        ] {
            p.set_gate_db(set);
            assert_eq!(p.gate_db(), get);
        }
    }

    #[test]
    fn reader_thread_never_sees_torn_or_older_values() {
        // UI thread writes 0, 1, 2, ... 20000; the "audio" thread reads in a loop.
        // Every read must be one of the written values and never go backwards.
        const LAST: u32 = 20_000;
        let p = Arc::new(EngineParams::new());
        let writer = {
            let p = Arc::clone(&p);
            thread::spawn(move || {
                for i in 0..=LAST {
                    p.gain_db.store(i as f32);
                }
                p.set_bypass(true); // signals "done"
            })
        };
        let mut last = 0.0_f32;
        loop {
            let done = p.bypass();
            let v = p.gain_db.load();
            assert_eq!(v.fract(), 0.0, "torn value {v}");
            assert!((0.0..=LAST as f32).contains(&v), "unexpected value {v}");
            assert!(v >= last, "went backwards: {last} -> {v}");
            last = v;
            if done {
                break;
            }
        }
        writer.join().expect("writer thread panicked");
        assert_eq!(p.gain_db.load(), LAST as f32);
    }
}
