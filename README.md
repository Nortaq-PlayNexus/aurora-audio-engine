<p align="center">
  <picture>
    <img src="assets/logo.svg" alt="AURORA engine logo" width="180" />
  </picture>
</p>

# AURORA AUDIO ENGINE

**Ultra-low-latency virtual audio routing, mixing & performance platform for Windows.**

<p align="center">
  <img src="https://img.shields.io/badge/PLATFORM-Windows%2010%2F11-3dd5ff?style=flat-square&logo=windows&logoColor=3dd5ff&labelColor=0a0e1a" alt="platform"/>
  <img src="https://img.shields.io/badge/RUST-1.87%2B-ffc430?style=flat-square&logo=rust&logoColor=ffc430&labelColor=0a0e1a" alt="rust"/>
  <img src="https://img.shields.io/badge/AUDIO-WASAPI-00E5FF?style=flat-square&labelColor=0a0e1a" alt="wasapi"/>
  <img src="https://img.shields.io/badge/DSP-64%2Dbit%20float-B8FF1E?style=flat-square&labelColor=0a0e1a" alt="dsp"/>
  <img src="https://img.shields.io/badge/TESTS-67%2B-E8E8E8?style=flat-square&labelColor=0a0e1a" alt="tests"/>
  <a href="LICENSE"><img src="https://img.shields.io/badge/LICENSE-MIT-ff3b3b?style=flat-square&labelColor=0a0e1a" alt="license"/></a>
</p>

```
    O     O
   /|\   /|\
  / | \ / | \
```

<pre>
IDENT ......... AURORA-01
CLASS ......... VIRTUAL AUDIO ROUTER / MIXER
STATUS ........ EXPERIMENTAL / BROADCAST-GRADE
PLATFORM ...... WINDOWS (WASAPI)
FREQ .......... 48K / 96K MASTER BUS
LINK .......... /aurora-audio-engine
</pre>

---

## // 01 :: SIGNAL

Real-time virtual audio routing and mixing built for Windows. AURORA captures WASAPI loopback audio from up to two independent music sources (browser, games, Spotify, DAWs), runs them through a 64-bit float DSP chain, and routes the result to headphones, monitors, and a virtual microphone — all on lock-free, real-time-safe audio threads.

It started as one rig for one job: *in-game concert DJing*. It is now a general platform for streamers, musicians, and power users.

---

## // 02 :: CAPABILITIES

<table>
<tr><td>🎚️ Dual-track routing matrix</td><td>two music sources (Track A / Track B), independent gain + 3-band EQ, crossfader, master chain</td></tr>
<tr><td>⚙️ Real-time DSP in 64-bit float</td><td>3-band EQ, compressor, noise gate, limiter, delay, reverb, ducking, auto-gain, voice activation</td></tr>
<tr><td>🎤 Virtual microphone bridge</td><td>route processed audio to any app as a mic</td></tr>
<tr><td>⏱️ WASAPI shared + exclusive</td><td>buffer sizes down to 64 frames (≈1.3 ms @ 48 kHz)</td></tr>
<tr><td>🧭 Intelligent profiles</td><td><code>Rust Outpost</code>, <code>Discord</code>, <code>Streaming</code>, <code>Recording</code>, <code>Music Performance</code>, <code>Balanced</code> — one click, whole chain</td></tr>
<tr><td>📏 First-run calibration</td><td>measures real round-trip latency, suggests best buffer for your device</td></tr>
<tr><td>📉 Real-time analysis</td><td>live spectrum, BPM detection, latency readout</td></tr>
<tr><td>🧼 Clean-room engineered</td><td><code>windows</code> FFI, lock-free SPSC ring buffers, fully test-covered DSP core</td></tr>
</table>

---

## // 03 :: THE RIG

```
aurora-audio-engine/
├── aurora-core/           # core engine library (no GUI dependency)
│   ├── src/dsp/           #   EQ, dynamics, FX, analysis, voice
│   ├── src/wasapi/        #   WASAPI capture, render, mic, device enum
│   ├── src/engine.rs      #   thread orchestration & DSP loop
│   ├── src/ring.rs        #   lock-free SPSC ring buffer
│   └── src/{profile,calibrate,ai}.rs
├── aurora-gui/            # eframe/egui desktop app (bin: aurora)
├── docs/                  # architecture, usage, developer docs
├── assets/                # branding (logo, banner, icon)
└── .github/               # CI workflows & issue/PR templates
```

<pre>
THREADING ........ lock-free SPSC ring buffers
AUDIO API ........ WASAPI (shared + exclusive)
MIX ............ 64-bit float DSP graph
LATENCY ......... 64 frames min (~1.3 ms @ 48 kHz)
STATUS .......... pre-release v0.1.0
</pre>

---

## // 04 :: SETUP

### Prerequisites

- **Windows 10/11** (x64)
- **Rust** stable (1.87+, see `rust-toolchain.toml`)
- physical microphone + audio device with WASAPI drivers

### Boot the engine

```powershell
$ cargo build --release                        # build entire workspace
$ cargo run --release --bin aurora             # run desktop app
$ cargo test --workspace                       # full test suite
$ cargo clippy --workspace --all-targets -- -D warnings   # lint
```

### First run

1. Plug in your mic and headphones.
2. Launch `aurora`.
3. Run **Calibration** in the ENGINE/LATENCY panel — it measures real round-trip latency and recommends a buffer.
4. Pick a profile (e.g. `Rust Outpost` for in-game music).
5. Route playback into Track A, select the virtual mic as output target in the apps you want to feed.

---

## // 05 :: TUNING / DOCS

| Document | Contents |
| --- | --- |
| [Architecture](docs/ARCHITECTURE.md) | module design, DSP chain, threading model |
| [Usage guide](docs/USAGE.md) | profiles, routing, calibration, latency tuning |
| [Developer guide](docs/DEVELOPER.md) | building, testing, extending the engine |
| [Contributing](CONTRIBUTING.md) | how to contribute |
| [Security](SECURITY.md) | vulnerability reporting & policy |
| [Roadmap](docs/ROADMAP.md) | planned work |
| [Changelog](CHANGELOG.md) | release history |

---

## // 06 :: STATUS // MANIFEST

<details>
  <summary><code>$ cat manifest.log - 0.1.0</code></summary>

- [x] core engine, DSP chain, ring buffer
- [x] profiles, calibration, GUI
- [x] unit + integration test suite (67+ tests)
- [x] CI pipeline (fmt, clippy, tests, release build, dependency audit)
- [ ] virtual audio driver packaging (optional, for global system routing)
- [ ] preset manager & shareable profile files
- [ ] ONNX-based AI voice intelligence

</details>

---

## // 07 :: LEGAL

**License:** [MIT](LICENSE) — built with Rust, the `windows` crate, and `egui`/`eframe`.

---

```
 ┌─────────────────────────────────────────────┐
 │  AUDIO ROUTING // SIGNAL NEVER BREAKS       │
 │  AURORA-01 // TRANSMISSION LOCKED           │
 └─────────────────────────────────────────────┘
END OF TRANSMISSION
```