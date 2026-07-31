# AURORA Audio Engine — Usage Guide

This guide walks through setting up AURORA on your Windows machine: picking a
profile, choosing devices, running calibration, and tuning latency.

## Table of contents

- [Prerequisites](#prerequisites)
- [First run](#first-run)
- [Profiles](#profiles)
- [Device routing](#device-routing)
- [Calibration](#calibration)
- [Latency tuning](#latency-tuning)
- [DSP controls](#dsp-controls)
- [Troubleshooting](#troubleshooting)

## Prerequisites

- Windows 10 or 11 (x64)
- A physical microphone and an audio endpoint with working WASAPI drivers
- The `aurora` binary (build it with `cargo build --release`, see
  [DEVELOPER.md](DEVELOPER.md))

## First run

1. Launch `aurora.exe`.
2. In the **Devices** area, select:
   - **Music device (A)** — the device your music/browser/game plays to.
   - **Music device (B)** — an optional second source for DJ mixing.
   - **Microphone** — your physical mic.
   - **Monitor** — your headphones.
   - **Virtual mic** — the output that apps will see as a microphone.
3. Run **Calibration** (ENGINE/LATENCY panel) to measure real round-trip
   latency.
4. Select a **Profile** to configure the DSP chain in one click.
5. Press **Start**. In the apps you want to feed (Discord, OBS, browser
   calls), select the AURORA virtual mic as the microphone device.

## Profiles

| Profile | Best for | Buffer @48 kHz | Mode |
| --- | --- | --- | --- |
| **Rust Outpost** | In-game concert mode: music 85%, voice 100%, bass +3 dB, limiter, ducking, ultra-low latency | 64 frames (~1.3 ms) | Exclusive |
| **Discord** | Voice priority, noise removal, ducking on, mic gain +4 dB | 128 | Shared |
| **Streaming** | Broadcast quality, light compression, consistent levels | 192 | Shared |
| **Recording** | Transparent path, gentle makeup, wide dynamic range | 256 | Shared |
| **Music Performance** | DJ suite: BPM sync, FX, monitor on | 96 | Exclusive |
| **Balanced** | Neutral starting point for any use | 128 | Shared |

Profiles set both the DSP parameters and the recommended engine configuration
(sample rate, buffer, exclusive/shared mode). You can start from a profile and
then fine-tune individual controls.

## Device routing

AURORA routes audio in this flow:

```
Music (A) ──► WASAPI loopback ──► DSP ──► Monitor (headphones)
Music (B) ──► WASAPI loopback ──► DSP ──► Virtual mic (apps)
Mic ────────► WASAPI capture ──► DSP ──┘
```

- **Monitor** gets the full mixed bus (music + processed mic) so you hear what
  your audience hears, minus feedback.
- **Virtual mic** carries the same bus; select it as your mic in target apps.

## Calibration

The calibration routine (ENGINE/LATENCY panel) measures the real round-trip
latency through your capture/render endpoints and suggests a buffer size. Run
it whenever you change devices. Lower buffers reduce latency but increase the
risk of glitches on slow hardware.

## Latency tuning

- **Buffer frames**: 64 = ~1.3 ms, 128 = ~2.7 ms, 256 = ~5.3 ms at 48 kHz.
- **Exclusive mode**: bypasses the system mixer and other apps, lowering
  latency; only one app can use the device at a time. Prefer shared mode when
  you also need system sounds or other apps on the same endpoint.
- **Capture buffer**: measured in 100-ns units; 30 000 = 3 ms. Lower it to
  shave latency, raise it if you hear dropouts.

If you hear clicks/pops: raise `buffer_frames` one step, switch to shared
mode, or raise the capture buffer.

## DSP controls

| Control | Default | Effect |
| --- | --- | --- |
| Track A/B gain | 0 dB | Trim each source before the mix |
| Track A/B EQ (low/mid/high) | 0 dB | Per-track tone shaping |
| Crossfade | 0 % | Blend between Track A and B |
| Master gain / EQ | 0 dB | Final tone and level trim |
| Mic gain | 0 dB | Microphone trim into the bus |
| Limiter (ceiling) | on, -1 dB | Hard ceiling; prevents clipping |
| Compressor (threshold) | on, -24 dB | Smooths level, keeps mix consistent |
| Noise gate (threshold) | off | Removes silence/floor noise on voice |
| Ducking | off | Dips music while you speak |
| Delay (time/feedback/mix) | off | Echo effect |
| Reverb (mix/size) | off | Space effect |
| Auto-gain | off | Continuously normalizes level |

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| No audio in monitor | Select the right monitor device; run calibration; check the Start button state |
| Clicks / pops | Raise buffer frames; use shared mode; raise capture buffer |
| Other apps have no sound | Exclusive mode is active — switch to shared or close AURORA |
| Apps don't see the virtual mic | Select AURORA's virtual mic as the mic in the target app |
| Mic too quiet / loud | Adjust mic gain; re-run calibration |
| BPM/spectrum reads 0 | Ensure music is actually playing into Track A |

For bugs, crash logs, or feature requests, see [CONTRIBUTING](../CONTRIBUTING.md).
