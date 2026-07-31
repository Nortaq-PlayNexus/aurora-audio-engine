# AURORA Audio Engine — Roadmap

High-level plan for AURORA. Items are ordered roughly by priority within each
release milestone; dates are indicative and shift as priorities change.

## Legend

- **[x]** shipped
- **[ ]** planned
- **[wip]** in progress

## v0.1.0 — Foundation (current)

- [x] WASAPI loopback capture (dual track) + mic capture
- [x] WASAPI render for monitor and virtual mic
- [x] Full DSP chain: EQ, compressor, limiter, gate, delay, reverb, ducking,
      crossfader, auto-gain
- [x] Lock-free SPSC ring buffer
- [x] Profiles + first-run calibration
- [x] Spectrum / BPM / level analysis
- [x] `eframe`/`egui` desktop GUI
- [x] Unit + integration test suite
- [x] CI pipeline, dependency audit, issue/PR templates

## v0.2.0 — Polish & reliability

- [ ] Eliminate per-tick allocations in `dsp_loop` (ring-buffer-backed mono
      accumulator and output buffers)
- [ ] Pre-allocate all analysis buffers; move spectrum/BPM state to a fixed
      pool
- [ ] Structured logging (tracing) with a `RUST_LOG` knob and a log file
- [ ] Crash guard: restart capture/render threads on device disconnect
- [ ] Device hot-plug detection and live re-enumeration
- [ ] Persisted last-used config (JSON) + auto-load on start
- [ ] Better meter smoothing and peak-hold in the GUI

## v0.3.0 — Power features

- [ ] Preset manager: save/load/share named profiles as files
- [ ] Per-track routing matrix: arbitrary N sources → M outputs
- [ ] Multi-band compressor and parametric EQ (drag-on-band)
- [ ] Sidechain routing (duck any source from any source)
- [ ] Configurable virtual mic sample rate & bit depth
- [ ] GUI dark/light themes and HiDPI polish

## v0.4.0 — System integration

- [ ] **System-wide virtual audio driver** (Windows APO or WDM-style filter)
      so AURORA routes *all* system audio without per-app loopback setup
- [ ] Signed driver packaging and installer (`aurora-setup.exe`)
- [ ] Auto-start / tray mode / system hotkeys
- [ ] WASAPI exclusive re-open with device fallback
- [ ] Streamer toolkit: scene presets, countdown timers, chat-to-music
      integration

## Later / exploratory

- [ ] ONNX runtime integration for the AI layer (`ai.rs`): voice separation,
      denoise, room correction
- [ ] Cross-platform core (CoreAudio / ALSA backends behind the same
      `dsp` + `ring` core)
- [ ] Plugin bridge (VST3 host for third-party effects)
- [ ] Remote control (WebSocket/HTTP API for streamdeck & OBS)

## Non-goals

- **Not** a DAW: no multi-track recording/editing timeline.
- **Not** a general virtual-cable replacement *yet*: global routing depends on
  the driver work in v0.4.0; current releases route sources A/B + mic.
- **Not** cross-platform *yet*: v0.x targets Windows/WASAPI only.

Contributions toward any of these are welcome — see
[CONTRIBUTING](../CONTRIBUTING.md).
