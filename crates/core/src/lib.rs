//! vozen-core: pure DSP building blocks (gain, filters, meters).
//!
//! No audio devices and no I/O here, so everything is testable on any OS.
//! The real-time engine (cpal, threads, ring buffers) lives in other crates.

pub mod biquad;
pub mod chain;
pub mod denoise;
pub mod dsp;
pub mod effects;
pub mod focus;
pub mod framer;
pub mod gate;
pub mod hush;
pub mod jingles;
pub mod leveler;
pub mod limiter;
pub mod loudness;
pub mod meter;
pub mod meter_bus;
pub mod params;
pub mod pipeline;
pub mod resample;
pub mod studio;
pub mod testsig;
