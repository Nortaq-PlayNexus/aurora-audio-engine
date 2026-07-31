//! Integration tests for the AURORA core public API.
//!
//! These exercise the library through its public interface exactly as the GUI
//! would, without requiring any audio hardware (the WASAPI device I/O paths
//! are covered manually on real hardware).

use aurora_core::dsp::{
    BpmDetector, Compressor, Crossfader, Delay, Limiter, NoiseGate, Reverb, SpectrumAnalyzer,
    ThreeBandEq,
};
use aurora_core::engine::{AudioEngine, DspSettings, EngineConfig};
use aurora_core::ring::Ring;
use aurora_core::wasapi::device::{make_float_stereo_format, parse_wave_format, WaveFormat};
use aurora_core::VERSION;

#[test]
fn public_api_surface_is_stable() {
    // Version is always set at build time.
    assert!(!VERSION.is_empty());
    assert!(
        VERSION.split('.').count() >= 3,
        "semver expected, got {VERSION}"
    );
}

#[test]
fn engine_constructs_and_exposes_shared_state() {
    let engine = AudioEngine::new();
    assert!(!engine.is_running());

    // Settings and config are clonable snapshots behind mutexes.
    let cfg = engine.config();
    let lock = cfg.lock().unwrap();
    assert_eq!(lock.sample_rate, 48_000);
    drop(lock);

    let s = engine.settings();
    let lock = s.lock().unwrap();
    assert!(lock.limiter_enabled);
    drop(lock);

    // Snapshot telemetry is wired up with sensible defaults.
    let snap = &engine.snapshot;
    assert_eq!(snap.spectrum.lock().unwrap().len(), 64);
    assert_eq!(snap.waveform.lock().unwrap().len(), 512);
}

#[test]
fn engine_config_round_trips_through_arc_mutex() {
    let engine = AudioEngine::new();
    {
        let cfg = engine.config();
        let mut lock = cfg.lock().unwrap();
        lock.sample_rate = 96_000;
        lock.buffer_frames = 256;
        lock.exclusive = true;
    }
    {
        let cfg = engine.config();
        let lock = cfg.lock().unwrap();
        assert_eq!(lock.sample_rate, 96_000);
        assert_eq!(lock.buffer_frames, 256);
        assert!(lock.exclusive);
    }
}

#[test]
fn full_dsp_chain_is_bounded_on_hot_input() {
    // Simulate a worst-case hot signal through the whole processor stack:
    // the master bus must remain bounded by the limiter.
    let sr = 48_000.0;
    let mut eq = ThreeBandEq::new(sr);
    let mut comp = Compressor::new(sr);
    let mut lim = Limiter::new(sr);
    let mut delay = Delay::new(sr);
    let mut reverb = Reverb::new(sr);

    eq.set_band(0, 6.0, sr);
    eq.set_band(1, 6.0, sr);
    eq.set_band(2, 6.0, sr);
    comp.threshold_db = -30.0;
    comp.ratio = 8.0;
    lim.ceiling_db = -1.0;
    delay.enabled = true;
    delay.mix = 0.4;
    delay.feedback = 0.6;
    reverb.enabled = true;
    reverb.mix = 0.3;

    let ceiling = 10f64.powf(lim.ceiling_db / 20.0);
    let mut peak = 0.0f64;
    for i in 0..48_000 {
        let x = ((i as f64) * 0.1).sin() * 1.5; // clip-prone
        let mut l = x;
        let mut r = -x;
        eq.process_stereo(&mut l, &mut r);
        delay.process(&mut l, &mut r);
        reverb.process(&mut l, &mut r);
        l = comp.process(l);
        r = comp.process(r);
        l = lim.process(l);
        r = lim.process(r);
        peak = peak.max(l.abs()).max(r.abs());
    }
    assert!(
        peak <= ceiling + 0.1,
        "chain must stay bounded by limiter, got {peak}"
    );
}

#[test]
fn crossfader_routing_never_clips() {
    let mut xf = Crossfader::new();
    for p in [0.0, 0.1, 0.3, 0.5, 0.7, 0.9, 1.0] {
        xf.position = p;
        let (a, b) = xf.gains();
        // Equal-power crossfade: max summed gain never exceeds 1.0.
        assert!(a * a + b * b <= 1.0 + 1e-6, "sum of squares must stay <= 1");
        assert!(a >= 0.0 && b >= 0.0);
    }
}

#[test]
fn noise_gate_plus_limiter_suppresses_floor_and_peak() {
    let sr = 48_000.0;
    let mut gate = NoiseGate::new(sr);
    gate.enabled = true;
    gate.threshold_db = -40.0;
    gate.release_s = 0.01;
    let mut lim = Limiter::new(sr);
    lim.ceiling_db = -3.0;

    // Silence -> gate shuts down; then a hot transient -> limiter clamps.
    let mut quiet_peak = 0.0f64;
    for _ in 0..48_000 {
        let v = gate.process(0.0);
        quiet_peak = quiet_peak.max(v.abs());
    }
    assert!(quiet_peak < 1e-6, "gate must remove silence");

    let ceiling = 10f64.powf(-3.0 / 20.0);
    let mut hot_peak = 0.0f64;
    for _ in 0..48_000 {
        let v = lim.process(2.0);
        hot_peak = hot_peak.max(v.abs());
    }
    assert!(
        hot_peak <= ceiling + 0.1,
        "limiter must clamp hot signal, got {hot_peak}"
    );
}

#[test]
fn spectrum_and_bpm_tools_run_on_synthetic_audio() {
    let mut spec = SpectrumAnalyzer::new();
    let mut bpm = BpmDetector::new(48_000.0);

    let mut mono = vec![0.0f32; 2048];
    for (i, s) in mono.iter_mut().enumerate() {
        let beat = if (i % 24_000) < 4 { 1.0f32 } else { 0.0 };
        *s = (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 48_000.0).sin() * 0.3 + beat * 0.5;
    }
    spec.process(&mono);
    bpm.push(&mono);

    let bands = spec.bands_owned();
    assert_eq!(bands.len(), 64);
    for &b in &bands {
        assert!((0.0..=1.0).contains(&b));
    }
    assert!(bpm.detect() >= 0.0);
}

#[test]
fn ring_buffer_isolation_between_producer_and_consumer() {
    let ring = Ring::new(8);
    // Interleaved stereo: frame 0 (1.0, -1.0), frame 1 (2.0, -2.0) ...
    let mut src = Vec::new();
    for i in 0..8 {
        src.push(i as f32);
        src.push(-(i as f32));
    }
    assert_eq!(ring.push(&src), 8);
    let mut out = vec![0.0f32; 16];
    assert_eq!(ring.pop(&mut out), 8);
    assert_eq!(out, src);
    assert!(ring.is_empty());
}

#[test]
fn parse_wave_format_handles_extensible_float() {
    let fmt = make_float_stereo_format(48_000, 2);
    let parsed = unsafe { parse_wave_format(fmt.as_ptr()) }.unwrap();
    assert_eq!(
        parsed,
        WaveFormat {
            sample_rate: 48_000,
            channels: 2,
            bits: 32,
            is_float: true,
            block_align: 8,
        }
    );
}

#[test]
fn parse_wave_format_handles_plain_pcm() {
    // Hand-craft a legacy WAVEFORMATEX: PCM (tag 1), 44.1 kHz, mono, 16-bit.
    let mut buf = [0u8; 18];
    buf[0..2].copy_from_slice(&1u16.to_le_bytes()); // wFormatTag = PCM
    buf[2..4].copy_from_slice(&1u16.to_le_bytes()); // nChannels
    buf[4..8].copy_from_slice(&44_100u32.to_le_bytes()); // nSamplesPerSec
    buf[8..12].copy_from_slice(&(44_100u32 * 2).to_le_bytes()); // nAvgBytesPerSec
    buf[12..14].copy_from_slice(&2u16.to_le_bytes()); // nBlockAlign
    buf[14..16].copy_from_slice(&16u16.to_le_bytes()); // wBitsPerSample

    let parsed = unsafe { parse_wave_format(buf.as_ptr()) }.unwrap();
    assert_eq!(
        parsed,
        WaveFormat {
            sample_rate: 44_100,
            channels: 1,
            bits: 16,
            is_float: false,
            block_align: 2,
        }
    );
}

#[test]
fn parse_wave_format_handles_float_tag_directly() {
    // WAVE_FORMAT_IEEE_FLOAT (tag 3), stereo, 48 kHz.
    let mut buf = [0u8; 18];
    buf[0..2].copy_from_slice(&3u16.to_le_bytes());
    buf[2..4].copy_from_slice(&2u16.to_le_bytes());
    buf[4..8].copy_from_slice(&48_000u32.to_le_bytes());
    buf[8..12].copy_from_slice(&(48_000u32 * 8).to_le_bytes());
    buf[12..14].copy_from_slice(&8u16.to_le_bytes());
    buf[14..16].copy_from_slice(&32u16.to_le_bytes());

    let parsed = unsafe { parse_wave_format(buf.as_ptr()) }.unwrap();
    assert_eq!(
        parsed,
        WaveFormat {
            sample_rate: 48_000,
            channels: 2,
            bits: 32,
            is_float: true,
            block_align: 8,
        }
    );
}

#[test]
fn parse_wave_format_rejects_null() {
    assert!(unsafe { parse_wave_format(std::ptr::null()) }.is_none());
}

#[test]
fn engine_config_defaults_are_documented_values() {
    let cfg = EngineConfig::default();
    assert_eq!(cfg.sample_rate, 48_000);
    assert_eq!(cfg.buffer_frames, 128);
    assert_eq!(cfg.capture_buffer_hns, 30_000);
    assert!(!cfg.exclusive);
    assert!(cfg.music_device.is_empty());
    assert!(cfg.music_device_b.is_empty());
    assert!(cfg.mic_device.is_empty());
    assert!(cfg.monitor_device.is_empty());
    assert!(cfg.vmic_device.is_empty());
}

#[test]
fn dsp_settings_defaults_match_reference() {
    let s = DspSettings::default();
    assert_eq!(s.limiter_ceiling_db, -1.0);
    assert_eq!(s.compressor_threshold_db, -24.0);
    assert_eq!(s.gate_threshold_db, -45.0);
    assert_eq!(s.ducking_db, -12.0);
    assert_eq!(s.delay_ms, 250.0);
    assert_eq!(s.delay_feedback, 0.35);
    assert_eq!(s.delay_mix, 0.3);
    assert_eq!(s.reverb_mix, 0.25);
    assert_eq!(s.reverb_size, 0.8);
}
