# Contributing to AURORA Audio Engine

First off, thanks for taking the time to contribute! Contributions are what
make the open-source community an amazing place to learn, inspire, and create.

Please read our [Code of Conduct](CODE_OF_CONDUCT.md) — by participating you
agree to abide by its terms.

## Table of contents

- [Getting started](#getting-started)
- [Repository layout](#repository-layout)
- [Development workflow](#development-workflow)
- [Code style](#code-style)
- [Testing](#testing)
- [Real-time audio safety](#real-time-audio-safety)
- [Opening a pull request](#opening-a-pull-request)
- [Reporting issues](#reporting-issues)

## Getting started

AURORA Audio Engine is a Rust workspace. To build it you need:

- **Rust** — stable toolchain (see `rust-toolchain.toml`; 1.87+)
- **Windows 10/11** with WASAPI-compatible audio devices

```powershell
# Build the whole workspace
cargo build --workspace

# Run the GUI
cargo run --bin aurora

# Run the full test suite
cargo test --workspace
```

## Repository layout

```
aurora-core/            Core audio engine library (no GUI dependency)
aurora-gui/             eframe/egui desktop application
docs/                   Project documentation
.github/                CI workflows, issue templates, dependabot
assets/                 Logos, banners, icons
```

The core library has no UI dependencies and is the home for all DSP, device
enumeration, and routing logic. Keep GUI concerns out of `aurora-core`.

## Development workflow

1. **Pick or create an issue.** Say that you're working on it so no one
   duplicates the effort.
2. **Create a feature branch.**

   ```powershell
   git checkout -b feature/my-feature
   ```

3. **Make your change.** Small, focused commits are appreciated.
4. **Run the quality gates** (see [Code style](#code-style)).
5. **Open a pull request** against `main` using the PR template.

## Code style

The CI pipeline enforces the following. Make sure everything passes locally
first:

```powershell
cargo fmt --all                          # rustfmt (config: rustfmt.toml)
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
```

- Follow rustfmt defaults (100-column limit, see `rustfmt.toml`).
- **No `#![allow(...)]`** at the crate root unless justified; prefer fixing the
  lint.
- Use `snake_case` for functions/variables, `CamelCase` for types, and avoid
  unnecessary abbreviations.
- Do not use `unwrap()`/`expect()` in library code paths that can fail at
  runtime; return `Result` or use explicit handling. `unwrap()` is acceptable
  in `main.rs` and in tests where the invariant is proven.
- Prefer `f64` for DSP math, converting only at FFI/device boundaries.
- No new dependencies without a good reason — the workspace intentionally keeps
  its dependency footprint small. If you must add one, discuss it in the PR.

## Testing

Unit tests live next to the code (`#[cfg(test)] mod tests`); integration tests
live in `aurora-core/tests/`.

New DSP code **must** ship with tests that assert numeric behaviour:

- Filters: response at DC, Nyquist, and a mid-band frequency; stability.
- Dynamics: attack/release envelope behaviour; gain-reduction bounds.
- Ring buffer: producer/consumer isolation under stress.

For tests that need a real audio device, mark them with `#[ignore]` and add a
`Run ignored tests` CI step — do not make the default test run depend on
hardware.

## Real-time audio safety

The audio callback thread is real-time critical. Code that runs on it must:

- **Never allocate** (no `Box`, `Vec`, `String`, `format!` on the hot path).
- **Never lock a mutex.** The engine uses lock-free communication
  (`ring.rs`). If you need to share state with the audio thread, use the
  existing lock-free primitives.
- **Never call blocking I/O** or any OS call that can stall.
- Be bounded and O(n) in the buffer size.

Reviewers will look closely at anything added to `engine.rs`, `dsp/*`, and
`wasapi/capture.rs` / `wasapi/render.rs`. When in doubt, move the work off the
audio thread.

## Opening a pull request

- Reference the issue your PR closes (e.g. "Closes #12").
- Keep the diff focused — one logical change per PR.
- Update `CHANGELOG.md` under `[Unreleased]`.
- If you change the GUI, add a screenshot to the PR description.
- Wait for CI to go green; review comments are expected, don't take them
  personally.

## Reporting issues

Use the issue templates:

- **Bug report** — something is broken; include Windows version, audio device,
  and logs.
- **Feature request** — something you'd like to see; describe the use case.
- **Config issue** — problems with a specific profile or device setup.
- **Documentation** — missing or incorrect docs.

Security vulnerabilities should be reported privately — see
[SECURITY.md](SECURITY.md).
