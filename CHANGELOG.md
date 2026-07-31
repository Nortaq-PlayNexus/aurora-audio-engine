# Changelog

All notable changes to AURORA Audio Engine are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- Initial public release candidate.
- WASAPI virtual audio routing engine with exclusive and shared mode support.
- Multi-track routing matrix (Track A, Track B, Mic, Monitor, Virtual Mic).
- DSP chain: biquad filters, noise gate, compressor, limiter, crossfader.
- Real-time analysis: spectral display, BPM detection, latency calibration.
- Voice activation / ducking integration.
- Profile system with per-slot device assignments.
- `eframe`/`egui` desktop GUI (`aurora` binary).
- CI pipeline (fmt, clippy, tests, release build) and dependency audit.

### Fixed
- `parse_wave_format` reading `WAVEFORMATEXTENSIBLE` subformat GUID from the
  wrong offset (offset 16 vs. 24), which broke float detection on extensible
  formats.
- `parse_wave_format` performing potentially misaligned pointer dereferences;
  replaced with `read_unaligned` and bounds checks.
