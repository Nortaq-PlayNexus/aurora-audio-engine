# AURORA Audio Engine — Developer Guide

Everything you need to build, test, and extend AURORA from source.

## Prerequisites

- **Rust** — install via [rustup](https://rustup.rs). The workspace pins a
  stable toolchain in `rust-toolchain.toml` (1.81+).
- **Windows 10/11** — audio features require a real Windows host (or a VM with
  audio device passthrough).
- **Optional**: `cargo-deny` for dependency auditing
  (`cargo install --locked cargo-deny`).

## Building

```powershell
# Full workspace, debug
cargo build --workspace

# Release binary (recommended for real use)
cargo build --release

# Just the core library
cargo build -p aurora-core

# Just the GUI
cargo build -p aurora-gui --release
```

The `aurora` executable lands in `target/release/aurora.exe`.

## Testing

```powershell
# All unit + integration tests
cargo test --workspace

# Just the core library
cargo test -p aurora-core

# Run ignored (hardware-dependent) tests
cargo test --workspace -- --ignored

# Doc-tests
cargo test --workspace --doc
```

### Test layout

- **Unit tests** live in `#[cfg(test)] mod tests` blocks next to the code
  (e.g. `dsp/biquad.rs`, `profile.rs`, `engine.rs`).
- **Integration tests** live in `aurora-core/tests/integration.rs` and cover
  cross-module behaviour: ring-buffer isolation, full DSP chain bounds,
  format parsing, and device enumeration (device-dependent tests are marked
  `#[ignore]`).

The default suite must pass with **no audio hardware present**.

## Linting & formatting

```powershell
cargo fmt --all -- --check      # formatting check
cargo fmt --all                # apply formatting
cargo clippy --workspace --all-targets -- -D warnings
```

These are enforced in CI (`fmt`, `clippy`, `test`, `build` jobs). Clippy runs
with `-D warnings` so a warning fails the build.

## Dependency audit

```powershell
cargo deny check all --manifest-path Cargo.toml
```

`deny.toml` defines allowed licenses, ban rules, and advisory policies. The
weekly CI job (`deny.yml`) runs the same check.

## Architecture quick tour

Start here when extending the engine:

1. `aurora-core/src/engine.rs` — `AudioEngine::start()` spawns the capture,
   mic, render, and DSP threads; `dsp_loop` is the heart of the real-time path.
2. `aurora-core/src/ring.rs` — lock-free SPSC ring; producers push, consumers
   pop. This is the only channel between audio threads.
3. `aurora-core/src/dsp/` — all processing blocks. Each module owns its state
   and exposes a tiny, testable API.
4. `aurora-core/src/wasapi/` — COM/WASAPI bindings. `device.rs` enumerates
   devices and parses formats; `capture.rs`/`render.rs` run the real-time
   loops.

See [ARCHITECTURE.md](ARCHITECTURE.md) for the full design, including the DSP
chain order and real-time safety rules.

## Adding a DSP block

1. Create `aurora-core/src/dsp/<block>.rs`.
2. Implement a stateful struct with a `process()` method that takes
   `&mut f64` samples (stereo pairs) and an `enabled`/parameter fields.
3. Export it from `aurora-core/src/dsp/mod.rs`.
4. Add a field to `DspSettings` (with a safe default) and wire it into
   `dsp_loop` in `engine.rs`.
5. **Write tests** — numeric behaviour (DC/Nyquist response, envelope bounds,
   stability), not just "doesn't crash".
6. Run `cargo fmt`, `cargo clippy`, `cargo test`.

> The DSP thread runs in real time: no allocation, no locks, no blocking I/O
> inside `process()`. Pre-allocate everything in the constructor.

## Exposing new state to the GUI

- Add atomics or a small mutex-guarded struct to `AnalysisSnapshot`
  (`dsp/voice.rs` defines it).
- Publish from `dsp_loop`; read in `aurora-gui/src/main.rs`.
- Keep updates off the hot path (e.g. every N chunks), and use relaxed
  ordering for meters.

## Releasing

1. Bump `version` in the workspace `Cargo.toml`.
2. Update `CHANGELOG.md` (move `[Unreleased]` entries into a new version).
3. Tag and push: `git tag v0.1.0 && git push origin v0.1.0`.
4. The `release.yml` workflow builds `aurora.exe`, zips it, and creates a
   GitHub Release.
