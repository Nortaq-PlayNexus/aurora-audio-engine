//! AURORA AUDIO ENGINE X core library.
//!
//! Ultra-low-latency virtual audio routing, mixing and performance engine:
//!   - WASAPI loopback capture (browser/Spotify/DAW/game audio)
//!   - Real-time DSP (EQ, compressor, limiter, gate, FX) in 64-bit float
//!   - Zero-copy SPSC ring buffers between threads
//!   - Headphone monitoring + virtual microphone bridge
//!   - AI intelligence layer (ONNX-ready, built-in DSP fallback)
//!   - Profiles and first-run hardware calibration

pub mod ai;
pub mod calibrate;
pub mod dsp;
pub mod engine;
pub mod profile;
pub mod ring;
pub mod wasapi;

pub use engine::{AudioEngine, DspSettings, EngineConfig};
pub use profile::Profile;
pub use wasapi::device::{list_render_devices, AudioDevice};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
