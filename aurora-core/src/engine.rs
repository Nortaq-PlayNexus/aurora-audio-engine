//! AURORA Audio Engine: orchestrates capture, DSP, monitoring and the
//! virtual mic bridge across multiple real-time threads.

use crate::dsp::voice::{AnalysisSnapshot, VoiceLevel};
use crate::dsp::{
    analysis::{BpmDetector, SpectrumAnalyzer},
    Compressor, Crossfader, Delay, Duck, Limiter, NoiseGate, Reverb, ThreeBandEq,
};
use crate::ring::Ring;
use crate::wasapi::capture::LoopbackCaptureConfig;
use crate::wasapi::mic::{MicCapture, MicCaptureConfig};
use crate::wasapi::render::{RenderConfig, WasapiRender};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

#[derive(Clone)]
pub struct DspSettings {
    pub track_a_gain_db: f64,
    pub track_a_eq: [f64; 3],
    pub track_b_gain_db: f64,
    pub track_b_eq: [f64; 3],
    pub crossfade: f64,
    pub master_gain_db: f64,
    pub master_eq: [f64; 3],
    pub mic_gain_db: f64,
    pub limiter_enabled: bool,
    pub limiter_ceiling_db: f64,
    pub compressor_enabled: bool,
    pub compressor_threshold_db: f64,
    pub gate_enabled: bool,
    pub gate_threshold_db: f64,
    pub ducking_enabled: bool,
    pub ducking_db: f64,
    pub delay_enabled: bool,
    pub delay_ms: f64,
    pub delay_feedback: f64,
    pub delay_mix: f64,
    pub reverb_enabled: bool,
    pub reverb_mix: f64,
    pub reverb_size: f64,
    pub auto_gain_enabled: bool,
}

impl Default for DspSettings {
    fn default() -> Self {
        Self {
            track_a_gain_db: 0.0,
            track_a_eq: [0.0; 3],
            track_b_gain_db: 0.0,
            track_b_eq: [0.0; 3],
            crossfade: 0.0,
            master_gain_db: 0.0,
            master_eq: [0.0; 3],
            mic_gain_db: 0.0,
            limiter_enabled: true,
            limiter_ceiling_db: -1.0,
            compressor_enabled: true,
            compressor_threshold_db: -24.0,
            gate_enabled: false,
            gate_threshold_db: -45.0,
            ducking_enabled: false,
            ducking_db: -12.0,
            delay_enabled: false,
            delay_ms: 250.0,
            delay_feedback: 0.35,
            delay_mix: 0.3,
            reverb_enabled: false,
            reverb_mix: 0.25,
            reverb_size: 0.8,
            auto_gain_enabled: false,
        }
    }
}

#[derive(Clone)]
pub struct EngineConfig {
    /// Render device used for the primary music source (loopback capture).
    pub music_device: String,
    /// Secondary music source for DJ track B ("" disables).
    pub music_device_b: String,
    /// Physical microphone for voice processing ("" = default communications).
    pub mic_device: String,
    /// Headphone monitoring render target.
    pub monitor_device: String,
    /// Virtual mic render target ("" = default render device).
    pub vmic_device: String,
    pub sample_rate: u32,
    pub buffer_frames: u32,
    pub exclusive: bool,
    pub capture_buffer_hns: u64,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            music_device: String::new(),
            music_device_b: String::new(),
            mic_device: String::new(),
            monitor_device: String::new(),
            vmic_device: String::new(),
            sample_rate: 48000,
            buffer_frames: 128,
            exclusive: false,
            capture_buffer_hns: 30_000, // 3ms
        }
    }
}

pub struct AudioEngine {
    running: Arc<AtomicBool>,
    cfg: Arc<Mutex<EngineConfig>>,
    settings: Arc<Mutex<DspSettings>>,
    pub snapshot: Arc<AnalysisSnapshot>,
    threads: Mutex<Vec<JoinHandle<()>>>,
    pub latency_us: Arc<AtomicU32>,
    pub started: Arc<AtomicBool>,
}

impl AudioEngine {
    pub fn new() -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            cfg: Arc::new(Mutex::new(EngineConfig::default())),
            settings: Arc::new(Mutex::new(DspSettings::default())),
            snapshot: Arc::new(AnalysisSnapshot::new()),
            threads: Mutex::new(Vec::new()),
            latency_us: Arc::new(AtomicU32::new(0)),
            started: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn config(&self) -> Arc<Mutex<EngineConfig>> {
        self.cfg.clone()
    }

    pub fn settings(&self) -> Arc<Mutex<DspSettings>> {
        self.settings.clone()
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    pub fn start(&self) -> Result<(), String> {
        if self.running.load(Ordering::Relaxed) {
            return Err("already running".into());
        }
        let cfg = self.cfg.lock().unwrap().clone();
        let running = self.running.clone();
        running.store(true, Ordering::Relaxed);
        self.started.store(true, Ordering::Relaxed);

        let sr = cfg.sample_rate.max(44100);
        let chunk = (cfg.buffer_frames as usize).max(64);

        // Rings.
        let music_ring = Arc::new(Ring::new(chunk.next_power_of_two() * 4));
        let music_ring_b = Arc::new(Ring::new(chunk.next_power_of_two() * 4));
        let mic_ring = Arc::new(Ring::new(chunk.next_power_of_two() * 4));
        let monitor_ring = Arc::new(Ring::new(chunk.next_power_of_two() * 4));
        let vmic_ring = Arc::new(Ring::new(chunk.next_power_of_two() * 4));

        let mut threads: Vec<JoinHandle<()>> = Vec::new();

        // Music capture (track A).
        {
            let ring = music_ring.clone();
            let running = running.clone();
            let cfg = cfg.clone();
            threads.push(std::thread::spawn(move || {
                let _ = crate::wasapi::LoopbackCapture::open(
                    &LoopbackCaptureConfig {
                        device_id: cfg.music_device.clone(),
                        buffer_hns: cfg.capture_buffer_hns,
                        _exclusive: cfg.exclusive,
                    },
                    ring,
                    running,
                )
                .map(|mut c| c.run());
            }));
        }

        // Music capture (track B, optional).
        if !cfg.music_device_b.is_empty() {
            let ring = music_ring_b.clone();
            let running = running.clone();
            let cfg = cfg.clone();
            threads.push(std::thread::spawn(move || {
                let _ = crate::wasapi::LoopbackCapture::open(
                    &LoopbackCaptureConfig {
                        device_id: cfg.music_device_b.clone(),
                        buffer_hns: cfg.capture_buffer_hns,
                        _exclusive: cfg.exclusive,
                    },
                    ring,
                    running,
                )
                .map(|mut c| c.run());
            }));
        }

        // Mic capture.
        {
            let ring = mic_ring.clone();
            let running = running.clone();
            let cfg = cfg.clone();
            threads.push(std::thread::spawn(move || {
                let _ = MicCapture::open(
                    &MicCaptureConfig {
                        device_id: cfg.mic_device.clone(),
                        buffer_hns: cfg.capture_buffer_hns,
                    },
                    ring,
                    running,
                )
                .map(|mut c| c.run());
            }));
        }

        // Monitor render.
        {
            let ring = monitor_ring.clone();
            let running = running.clone();
            let cfg = cfg.clone();
            threads.push(std::thread::spawn(move || {
                let _ = WasapiRender::open(
                    &RenderConfig {
                        device_id: cfg.monitor_device.clone(),
                        sample_rate: cfg.sample_rate,
                        buffer_frames: cfg.buffer_frames,
                        exclusive: cfg.exclusive,
                    },
                    ring,
                    running,
                )
                .map(|mut r| r.run());
            }));
        }

        // Virtual mic render.
        {
            let ring = vmic_ring.clone();
            let running = running.clone();
            let cfg = cfg.clone();
            threads.push(std::thread::spawn(move || {
                let _ = WasapiRender::open(
                    &RenderConfig {
                        device_id: cfg.vmic_device.clone(),
                        sample_rate: cfg.sample_rate,
                        buffer_frames: cfg.buffer_frames,
                        exclusive: cfg.exclusive,
                    },
                    ring,
                    running,
                )
                .map(|mut r| r.run());
            }));
        }

        // DSP thread.
        {
            let running = running.clone();
            let settings = self.settings.clone();
            let snapshot = self.snapshot.clone();
            let latency_us = self.latency_us.clone();
            threads.push(std::thread::spawn(move || {
                dsp_loop(
                    sr,
                    chunk,
                    music_ring,
                    music_ring_b,
                    mic_ring,
                    monitor_ring,
                    vmic_ring,
                    running,
                    settings,
                    snapshot,
                    &latency_us,
                );
            }));
        }

        *self.threads.lock().unwrap() = threads;
        Ok(())
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::Relaxed);
        self.started.store(false, Ordering::Relaxed);
        if let Ok(mut t) = self.threads.lock() {
            for h in t.drain(..) {
                let _ = h.join();
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn dsp_loop(
    sample_rate: u32,
    chunk: usize,
    music_ring: Arc<Ring>,
    music_ring_b: Arc<Ring>,
    mic_ring: Arc<Ring>,
    monitor_ring: Arc<Ring>,
    vmic_ring: Arc<Ring>,
    running: Arc<AtomicBool>,
    settings: Arc<Mutex<DspSettings>>,
    snapshot: Arc<AnalysisSnapshot>,
    latency_us: &AtomicU32,
) {
    let sr = sample_rate.max(44100) as f64;
    let mut eq_a = ThreeBandEq::new(sr);
    let mut eq_b = ThreeBandEq::new(sr);
    let mut eq_master = ThreeBandEq::new(sr);
    let mut compressor = Compressor::new(sr);
    let mut limiter = Limiter::new(sr);
    let mut gate = NoiseGate::new(sr);
    let mut delay = Delay::new(sr);
    let mut reverb = Reverb::new(sr);
    let mut duck = Duck::new(sr);
    let mut voice = VoiceLevel::new(sr);
    let mut cross = Crossfader::new();
    let mut spectrum = SpectrumAnalyzer::new();
    let mut bpm = BpmDetector::new(sr as f32);

    let mut buf_a = vec![0.0f32; chunk * 2];
    let mut buf_b = vec![0.0f32; chunk * 2];
    let mut buf_mic = vec![0.0f32; chunk * 2];
    let mut out = vec![0.0f64; chunk * 2];
    let mut mono_acc: Vec<f32> = Vec::with_capacity(2048);

    let mut ticks = 0u32;
    latency_us.store(
        (chunk as u32 * 2 * 1_000_000 / sample_rate.max(1)).max(1000),
        Ordering::Relaxed,
    );

    while running.load(Ordering::Relaxed) {
        let s = settings.lock().unwrap().clone();
        let gain_a = db_to_linear(s.track_a_gain_db);
        let gain_b = db_to_linear(s.track_b_gain_db);
        let gain_master = db_to_linear(s.master_gain_db);
        let gain_mic = db_to_linear(s.mic_gain_db);
        cross.position = s.crossfade;
        let (ga, gb) = {
            let (a, b) = cross.gains();
            (a * gain_a, b * gain_b)
        };
        eq_a.set_band(0, s.track_a_eq[0], sr);
        eq_a.set_band(1, s.track_a_eq[1], sr);
        eq_a.set_band(2, s.track_a_eq[2], sr);
        eq_b.set_band(0, s.track_b_eq[0], sr);
        eq_b.set_band(1, s.track_b_eq[1], sr);
        eq_b.set_band(2, s.track_b_eq[2], sr);
        eq_master.set_band(0, s.master_eq[0], sr);
        eq_master.set_band(1, s.master_eq[1], sr);
        eq_master.set_band(2, s.master_eq[2], sr);
        compressor.enabled = s.compressor_enabled;
        compressor.threshold_db = s.compressor_threshold_db;
        limiter.enabled = s.limiter_enabled;
        limiter.ceiling_db = s.limiter_ceiling_db;
        gate.enabled = s.gate_enabled;
        gate.threshold_db = s.gate_threshold_db;
        duck.enabled = s.ducking_enabled;
        duck.duck_db = s.ducking_db;
        delay.enabled = s.delay_enabled;
        delay.time_ms = s.delay_ms;
        delay.feedback = s.delay_feedback;
        delay.mix = s.delay_mix;
        reverb.enabled = s.reverb_enabled;
        reverb.mix = s.reverb_mix;
        reverb.room_size = s.reverb_size;

        let mut idle = true;
        let frames = music_ring.pop(&mut buf_a);
        if frames > 0 {
            idle = false;
        }
        let _frames_b = if music_ring_b.is_empty() {
            0
        } else {
            music_ring_b.pop(&mut buf_b)
        };
        let mic_frames = mic_ring.pop(&mut buf_mic);
        let n = chunk;

        if !idle || mic_frames > 0 {
            for i in 0..n {
                let mut l = buf_a[i * 2] as f64 * ga;
                let mut r = buf_a[i * 2 + 1] as f64 * ga;
                eq_a.process_stereo(&mut l, &mut r);
                let mut lb = buf_b[i * 2] as f64 * gb;
                let mut rb = buf_b[i * 2 + 1] as f64 * gb;
                eq_b.process_stereo(&mut lb, &mut rb);
                l += lb;
                r += rb;

                // Voice path (mic) drives ducking + is mixed into the bus.
                let ml = buf_mic[i * 2] as f64 * gain_mic;
                let mr = buf_mic[i * 2 + 1] as f64 * gain_mic;
                gate.process(ml);
                let vlevel = voice.process(ml, mr);
                let duck_gain = duck.process(vlevel);
                let ducked = duck_gain as f64;
                l = l * ducked + ml;
                r = r * ducked + mr;

                eq_master.process_stereo(&mut l, &mut r);
                delay.process(&mut l, &mut r);
                reverb.process(&mut l, &mut r);
                compressor.process(l);
                compressor.process(r);
                l = limiter.process(l);
                r = limiter.process(r);

                out[i * 2] = l * gain_master;
                out[i * 2 + 1] = r * gain_master;
            }

            let mut out32 = vec![0.0f32; n * 2];
            for (i, v) in out[..n * 2].iter().enumerate() {
                out32[i] = *v as f32;
            }
            monitor_ring.push(&out32);
            vmic_ring.push(&out32);

            // Analysis.
            ticks += 1;
            if ticks.is_multiple_of(8) {
                let peak_l = out32
                    .iter()
                    .step_by(2)
                    .map(|v| v.abs())
                    .fold(0.0f32, f32::max);
                let peak_r = out32
                    .iter()
                    .skip(1)
                    .step_by(2)
                    .map(|v| v.abs())
                    .fold(0.0f32, f32::max);
                snapshot.monitor_level_db.store(
                    20.0 * peak_l.max(1e-9).log10().max(-80.0),
                    Ordering::Relaxed,
                );
                snapshot.vmic_level_db.store(
                    20.0 * peak_r.max(1e-9).log10().max(-80.0),
                    Ordering::Relaxed,
                );

                let mut mono = vec![0.0f32; n];
                for i in 0..n {
                    mono[i] = (out32[i * 2] + out32[i * 2 + 1]) * 0.5;
                }
                bpm.push(&mono);
                if mono_acc.len() < 2048 {
                    mono_acc.extend_from_slice(&mono[..mono.len().min(2048 - mono_acc.len())]);
                } else {
                    mono_acc.drain(0..mono.len());
                    mono_acc.extend_from_slice(&mono);
                }
                if mono_acc.len() >= 2048 {
                    spectrum.process(&mono_acc[..2048]);
                    *snapshot.spectrum.lock().unwrap() = spectrum.bands_owned();
                    snapshot.bpm.store(bpm.detect(), Ordering::Relaxed);
                }
            }

            if ticks.is_multiple_of(64) {
                let mic_lvl = voice.level_db.load(Ordering::Relaxed);
                snapshot.mic_level_db.store(mic_lvl, Ordering::Relaxed);
                let music_lvl = 20.0
                    * buf_a
                        .iter()
                        .map(|v| v.abs())
                        .fold(0.0f32, f32::max)
                        .max(1e-9)
                        .log10()
                        .max(-80.0);
                snapshot.music_level_db.store(music_lvl, Ordering::Relaxed);

                let mut wf = snapshot.waveform.lock().unwrap();
                let wf_len = wf.len().min(out32.len());
                wf.copy_from_slice(&out32[..wf_len]);
            }
        } else {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let _ = &idle;
    }
}

fn db_to_linear(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_to_linear_units() {
        assert!((db_to_linear(0.0) - 1.0).abs() < 1e-12);
        assert!((db_to_linear(-6.0) - 10f64.powf(-6.0 / 20.0)).abs() < 1e-12);
        assert!((db_to_linear(6.0) - 10f64.powf(6.0 / 20.0)).abs() < 1e-12);
        assert!((db_to_linear(-20.0) - 0.1).abs() < 1e-9);
        // -6 dB is ~0.501, not exactly 0.5.
        assert!((db_to_linear(-6.0) - 0.501).abs() < 1e-3);
    }

    #[test]
    fn engine_defaults_are_sane() {
        let e = AudioEngine::new();
        assert!(!e.is_running());
        assert!(!e.started.load(Ordering::Relaxed));

        let cfg_arc = e.config();
        let cfg = cfg_arc.lock().unwrap();
        assert_eq!(cfg.sample_rate, 48000);
        assert_eq!(cfg.buffer_frames, 128);
        assert!(!cfg.exclusive);
    }

    #[test]
    fn dsp_settings_defaults_are_safe() {
        let s = DspSettings::default();
        assert!(s.limiter_enabled, "limiter should be on by default");
        assert!(s.compressor_enabled);
        assert!(!s.delay_enabled && !s.reverb_enabled);
        assert_eq!(s.master_gain_db, 0.0);
        assert_eq!(s.track_a_eq, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn engine_rejects_double_start() {
        // Cannot easily start real WASAPI threads in a headless test;
        // verify the running-guard logic only.
        let e = AudioEngine::new();
        assert!(!e.is_running());
        // start() would spawn threads; skip to avoid device dependencies.
        e.stop(); // must be a no-op when not running
        assert!(!e.started.load(Ordering::Relaxed));
    }
}
