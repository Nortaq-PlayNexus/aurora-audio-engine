# AURORA Audio Engine — Architecture

This document describes the internal design of AURORA Audio Engine: the module
layout, the real-time DSP chain, the threading model, and the real-time safety
rules that govern the audio path.

## High-level overview

AURORA is a Rust workspace with two members:

| Crate | Type | Purpose |
| --- | --- | --- |
| `aurora-core` | library | WASAPI capture/render, DSP, lock-free ring buffers, profiles, calibration |
| `aurora-gui` | binary (`aurora`) | `eframe`/`egui` desktop interface on top of the core |

The core crate has **no GUI dependency** and is where all audio logic lives.
The GUI reads engine state through shared atomics and mutex-guarded snapshots,
and writes configuration through the same shared handles.

```
                 ┌──────────────────────────────────────────────┐
                 │                 aurora-gui                   │
                 │  eframe/egui  ◄── snapshot (atomics + locks) │
                 └──────────────┬───────────────────────────────┘
                                │ config / settings (Arc<Mutex>)
                 ┌──────────────▼───────────────────────────────┐
                 │                 aurora-core                  │
                 │  engine.rs        thread orchestration       │
                 │  wasapi/          device I/O                 │
                 │  dsp/             real-time DSP chain        │
                 │  ring.rs          lock-free SPSC buffers     │
                 │  profile.rs       presets                    │
                 │  calibrate.rs     latency calibration        │
                 └──────────────────────────────────────────────┘
```

## Module layout (`aurora-core`)

| Module | Responsibility |
| --- | --- |
| `engine.rs` | `AudioEngine` — owns configuration, spawns threads, hosts the DSP loop, publishes `AnalysisSnapshot` |
| `wasapi/device.rs` | COM-based device enumeration, `WAVEFORMATEX` parsing, `list_render_devices()` |
| `wasapi/capture.rs` | WASAPI loopback capture (Track A/B music sources) via `IAudioClient`/`IAudioCaptureClient` |
| `wasapi/mic.rs` | Microphone capture |
| `wasapi/render.rs` | WASAPI render clients for monitor and virtual mic outputs |
| `dsp/biquad.rs` | `Biquad`, `FilterKind`, `ThreeBandEq` |
| `dsp/dynamics.rs` | `Compressor`, `Limiter`, `NoiseGate`, `AutoGain` |
| `dsp/fx.rs` | `Crossfader`, `Delay`, `Reverb`, `Duck` |
| `dsp/analysis.rs` | `SpectrumAnalyzer` (rustfft), `BpmDetector` |
| `dsp/voice.rs` | `VoiceEnhancer`, `VoiceLevel` (voice-activity envelope for ducking) |
| `ring.rs` | Lock-free SPSC ring buffer for producer→consumer audio exchange |
| `profile.rs` | `Profile` presets and `recommend_engine()` latency config |
| `calibrate.rs` | Round-trip latency measurement and suggested buffer size |
| `ai.rs` | AI intelligence layer (ONNX-ready, built-in DSP fallback) |

## Threading model

When `AudioEngine::start()` is called, it spawns one thread per I/O path plus
one DSP thread:

```
wasapi loopback capture (Track A)  ──► music_ring   ─┐
wasapi loopback capture (Track B)  ──► music_ring_b ─┤
wasapi mic capture                 ──► mic_ring     ─┼──► dsp_loop ──► monitor_ring ─► wasapi render (headphones)
                                                    │                └──────► vmic_ring  ─► wasapi render (virtual mic)
                                                    │
                                                    └──► dsp_loop (analysis → snapshot)
```

- **Producers**: capture threads push fixed-size float chunks into lock-free
  rings.
- **Consumer/DSP**: `dsp_loop` pops a chunk from each ring, runs the DSP chain,
  and pushes the result into the monitor and virtual-mic rings.
- **Consumers**: render threads pop from their ring and write samples to the
  WASAPI endpoint.
- The DSP thread samples `DspSettings` once per iteration (mutex-locked) and
  applies all parameters coherently for that chunk.
- `AnalysisSnapshot` (atomics + a couple of mutex-guarded buffers) is
  published for the GUI.

### Lock-free exchange

`ring.rs` implements a single-producer/single-consumer ring with atomic
head/tail indices. This is the only mechanism allowed on the audio path —
mutexes and allocations are banned there. Because capture and render threads
run on the real-time audio stack, they never take locks and never allocate.

## The DSP chain

The processing chain for each chunk (per stereo pair `l, r`) runs in this
order inside `dsp_loop`:

```
Track A ── gain ──► 3-band EQ ──┐
Track B ── gain ──► 3-band EQ ──┼──► crossfade sum ─► ducking ─► 3-band EQ (master)
Mic ── gain ──► gate ──► voice-level ─► duck envelope ──────────► │
                                                                  ▼
                                        master EQ → delay → reverb → compressor → limiter → master gain
```

1. **Per-track gain** — `db_to_linear()` applied in 64-bit float.
2. **3-band EQ** (`ThreeBandEq`) — per-track and per-master low/mid/high
   biquads.
3. **Crossfader** — positionally blends Track A and Track B gains.
4. **Ducking** — the mic path (`VoiceLevel`) derives a voice-activity
   envelope; `Duck` converts it into a gain reduction applied to the music bus,
   so voice cuts through the mix.
5. **Master EQ**, **Delay**, **Reverb** — insert effects on the summed bus.
6. **Compressor** → **Limiter** — level control with a hard ceiling (default
   `-1 dB`); the limiter guarantees the output cannot clip.
7. **Master gain** — final trim.

Analysis (spectrum via FFT, BPM detection, level meters) runs on a decimated
cadence (every 8th chunk) so the hot loop stays cheap.

## Data formats

- WASAPI float formats (32-bit `IEEE_FLOAT`/`WAVEFORMATEXTENSIBLE`) are used
  when the endpoint supports them; PCM formats are converted.
- `parse_wave_format` reads `WAVEFORMATEX`/`WAVEFORMATEXTENSIBLE` from
  `IMMDevice`/`IAudioClient` **without assuming alignment** (`read_unaligned`),
  and resolves the float subformat from the correct offset (24) for extensible
  formats.
- All DSP math is 64-bit float internally; samples are converted to/from 32-bit
  float at the device boundary.

## Real-time safety rules

Code running on the audio threads (capture `run()`, render `run()`, and the
DSP loop) must obey:

1. **No allocation.** All buffers are pre-allocated before the loop starts.
2. **No locks.** Shared state uses `AtomicU32`/`AtomicBool` or the SPSC ring.
   The only mutex on the DSP thread is a single short lock per chunk to clone
   `DspSettings`.
3. **No blocking I/O.** No disk, network, or console output.
4. **Bounded work.** Per-chunk cost is O(buffer size).

`dsp_loop` does allocate small helper vectors each analysis tick; this is
outside the strict audio callback and is a known simplification that a
subsequent hardening pass should remove (see ROADMAP).

## Calibration

`calibrate.rs` measures real round-trip latency by timing a probe through the
capture/render endpoints and stores the result alongside a recommended buffer
size per profile. `recommend_engine(profile, sample_rate)` derives an
`EngineConfig` (sample rate, buffer frames, exclusive/shared mode) from the
active profile.

## Dependencies

The workspace deliberately keeps a minimal dependency surface:

- `windows` (0.62) — Win32/WASAPI/COM bindings, feature-gated.
- `rustfft` (6.4) — FFT for the spectrum analyzer.
- `eframe`/`egui` (0.35) — GUI only, in `aurora-gui`.

Dependencies are audited weekly with `cargo-deny` (see `.github/workflows/deny.yml`).
