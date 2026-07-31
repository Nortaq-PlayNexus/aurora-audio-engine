//! Real-time voice activity detection and simple enhancement.
//! This is the lightweight built-in fallback used when the ONNX AI
//! engine is not loaded. `ai.rs` provides the ONNX Runtime integration
//! for full neural voice isolation / music separation.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Atomic f32 wrapper backed by AtomicU32 (AtomicF32 is not stable).
pub struct AtomicF32(AtomicU32);

impl Default for AtomicF32 {
    fn default() -> Self {
        Self::new(-80.0)
    }
}

impl AtomicF32 {
    pub fn new(v: f32) -> Self {
        Self(AtomicU32::new(v.to_bits()))
    }
    pub fn store(&self, v: f32, order: Ordering) {
        self.0.store(v.to_bits(), order);
    }
    pub fn load(&self, order: Ordering) -> f32 {
        f32::from_bits(self.0.load(order))
    }
}

pub struct VoiceLevel {
    envelope_db: f64,
    #[allow(dead_code)]
    sample_rate: f64,
    pub level_db: AtomicF32,
}

impl VoiceLevel {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            envelope_db: -60.0,
            sample_rate,
            level_db: AtomicF32::new(-60.0),
        }
    }

    /// Returns the smoothed voice level in dB; the peak of both channels.
    pub fn process(&mut self, l: f64, r: f64) -> f64 {
        let peak = l.abs().max(r.abs()).max(1e-6);
        let inst = 20.0 * peak.log10();
        self.envelope_db += (inst - self.envelope_db) * 0.02;
        self.level_db
            .store(self.envelope_db as f32, Ordering::Relaxed);
        self.envelope_db
    }
}

/// Voice enhancement: high-shelf presence boost + de-esser (subtle).
#[derive(Clone)]
pub struct VoiceEnhancer {
    pub enabled: bool,
    pub presence_db: f64,
    presence_filter: crate::dsp::biquad::Biquad,
}

impl VoiceEnhancer {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            enabled: true,
            presence_db: 4.0,
            presence_filter: crate::dsp::biquad::Biquad::design(
                crate::dsp::biquad::FilterKind::HighShelf,
                sample_rate,
                2800.0,
                0.7,
                4.0,
            ),
        }
    }

    pub fn process_stereo(&mut self, l: &mut f64, r: &mut f64) {
        if !self.enabled {
            return;
        }
        *l = self.presence_filter.process(*l);
        *r = self.presence_filter.process(*r);
    }
}

/// Shared analysis snapshot: audio meters, spectrum, BPM, waveform.
#[derive(Default)]
pub struct AnalysisSnapshot {
    pub mic_level_db: AtomicF32,
    pub music_level_db: AtomicF32,
    pub monitor_level_db: AtomicF32,
    pub vmic_level_db: AtomicF32,
    pub spectrum: std::sync::Mutex<Vec<f32>>,
    pub waveform: std::sync::Mutex<Vec<f32>>,
    pub bpm: AtomicF32,
    pub running: AtomicBool,
    pub latency_us: AtomicF32,
}

impl AnalysisSnapshot {
    pub fn new() -> Self {
        Self {
            mic_level_db: AtomicF32::new(-80.0),
            music_level_db: AtomicF32::new(-80.0),
            monitor_level_db: AtomicF32::new(-80.0),
            vmic_level_db: AtomicF32::new(-80.0),
            spectrum: std::sync::Mutex::new(vec![0.0; 64]),
            waveform: std::sync::Mutex::new(vec![0.0; 512]),
            bpm: AtomicF32::new(0.0),
            running: AtomicBool::new(false),
            latency_us: AtomicF32::new(0.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_f32_round_trips() {
        let a = AtomicF32::new(1.5);
        assert_eq!(a.load(Ordering::Relaxed), 1.5);
        a.store(-42.25, Ordering::Relaxed);
        assert_eq!(a.load(Ordering::Relaxed), -42.25);
        // NaN bit patterns round-trip exactly.
        let nan = f32::NAN;
        a.store(nan, Ordering::Relaxed);
        assert!(a.load(Ordering::Relaxed).is_nan());
    }

    #[test]
    fn atomic_f32_default_is_silent() {
        assert_eq!(AtomicF32::default().load(Ordering::Relaxed), -80.0);
    }

    #[test]
    fn voice_level_tracks_input_and_smooths() {
        let mut v = VoiceLevel::new(48000.0);
        // Loud sustained input should settle near its dB value.
        let mut last = -60.0f64;
        for _ in 0..2000 {
            last = v.process(0.5, 0.5); // 0.5 peak ~ -6 dB
        }
        assert!(
            (last - (-6.0)).abs() < 1.0,
            "voice level should approach -6 dB, got {}",
            last
        );
        assert!((v.level_db.load(Ordering::Relaxed) as f64 - last).abs() < 1e-3);
    }

    #[test]
    fn voice_level_tracks_peak_of_both_channels() {
        let mut v = VoiceLevel::new(48000.0);
        let mut last = 0.0f64;
        for _ in 0..2000 {
            last = v.process(0.001, 0.5); // right channel dominates
        }
        let expect = 20.0 * 0.5f64.log10(); // ~ -6 dB
        assert!(
            (last - expect).abs() < 1.0,
            "expected ~{}, got {}",
            expect,
            last
        );
    }

    #[test]
    fn snapshot_defaults_are_silent() {
        let s = AnalysisSnapshot::new();
        assert_eq!(s.mic_level_db.load(Ordering::Relaxed), -80.0);
        assert_eq!(s.music_level_db.load(Ordering::Relaxed), -80.0);
        assert_eq!(s.spectrum.lock().unwrap().len(), 64);
        assert_eq!(s.waveform.lock().unwrap().len(), 512);
        assert!(!s.running.load(Ordering::Relaxed));
    }
}
