//! WASAPI render: pulls interleaved f32 stereo frames from a Ring and
//! plays them out of the selected device. Supports shared and exclusive
//! modes for ultra-low-latency monitoring.

use crate::ring::Ring;
use crate::wasapi::device::{make_float_stereo_format, parse_wave_format, pcwstr_from, WaveFormat};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioClient, IAudioRenderClient, IMMDevice, IMMDeviceEnumerator,
    AUDCLNT_SHAREMODE_EXCLUSIVE, AUDCLNT_SHAREMODE_SHARED,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

const CLSID_MMDEVICE_ENUMERATOR: windows::core::GUID =
    windows::core::GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);

pub struct RenderConfig {
    pub device_id: String,
    pub sample_rate: u32,
    pub buffer_frames: u32,
    pub exclusive: bool,
}

pub struct WasapiRender {
    client: IAudioClient,
    render: IAudioRenderClient,
    event: HANDLE,
    format: WaveFormat,
    buffer_frames: u32,
    sample_rate: u32,
    ring: Arc<Ring>,
    running: Arc<AtomicBool>,
    pub underruns: Arc<AtomicU32>,
}

impl WasapiRender {
    pub fn open(
        cfg: &RenderConfig,
        ring: Arc<Ring>,
        running: Arc<AtomicBool>,
    ) -> windows::core::Result<Self> {
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&CLSID_MMDEVICE_ENUMERATOR, None, CLSCTX_ALL)?;
            let device: IMMDevice = if cfg.device_id.is_empty() {
                enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?
            } else {
                let (id, backing) = pcwstr_from(&cfg.device_id);
                let _ = backing;
                enumerator.GetDevice(id)?
            };

            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;

            let rate = if cfg.sample_rate > 0 {
                cfg.sample_rate
            } else {
                48000
            };
            let channels: u16 = 2;
            let fmt = make_float_stereo_format(rate, channels);
            let fmt_ptr = fmt.as_ptr();

            let buffer_hns = (cfg.buffer_frames.max(64) as i64) * 10_000_000 / (rate as i64);

            // Try exclusive mode first (lowest latency), fall back to shared.
            let share_mode = if cfg.exclusive {
                AUDCLNT_SHAREMODE_EXCLUSIVE
            } else {
                AUDCLNT_SHAREMODE_SHARED
            };

            let _exclusive_ok = cfg.exclusive;
            let init = client.Initialize(
                share_mode,
                crate::wasapi::device::STREAM_FLAGS_EVENTCALLBACK,
                buffer_hns,
                0,
                fmt_ptr.cast(),
                None,
            );
            if init.is_err() {
                client.Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    crate::wasapi::device::STREAM_FLAGS_EVENTCALLBACK,
                    buffer_hns,
                    0,
                    fmt_ptr.cast(),
                    None,
                )?;
            } else {
                init?;
            }

            // Query actual format WASAPI accepted.
            let mix_ptr = client.GetMixFormat()?;
            let format = parse_wave_format(mix_ptr.cast()).unwrap_or(WaveFormat {
                sample_rate: rate,
                channels: 2,
                bits: 32,
                is_float: true,
                block_align: 8,
            });
            CoTaskMemFree(Some(mix_ptr.cast()));

            let event = CreateEventW(None, true, false, None)?;
            client.SetEventHandle(event)?;

            let render: IAudioRenderClient = client.GetService()?;
            let buffer_frames = client.GetBufferSize()?;

            client.Start()?;

            let rate_used = if format.sample_rate > 0 {
                format.sample_rate
            } else {
                rate
            };
            Ok(Self {
                client,
                render,
                event,
                format,
                buffer_frames,
                sample_rate: rate_used,
                ring,
                running,
                underruns: Arc::new(AtomicU32::new(0)),
            })
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Write `frames` of interleaved stereo f32 into the device buffer.
    unsafe fn write_frames(&self, data: *mut u8, frames: u32, src: &[f32]) {
        let fmt = &self.format;
        let ch = fmt.channels.max(1) as usize;
        if fmt.is_float && fmt.bits == 32 {
            let dst = std::slice::from_raw_parts_mut(data as *mut f32, (frames as usize) * ch);
            for (i, pair) in src.chunks(2).enumerate() {
                if i >= frames as usize {
                    break;
                }
                if ch >= 2 {
                    dst[i * ch] = pair[0];
                    dst[i * ch + 1] = pair[1];
                } else {
                    dst[i] = (pair[0] + pair[1]) * 0.5;
                }
            }
        } else if !fmt.is_float && fmt.bits == 16 {
            let dst = std::slice::from_raw_parts_mut(data as *mut i16, (frames as usize) * ch);
            for (i, pair) in src.chunks(2).enumerate() {
                if i >= frames as usize {
                    break;
                }
                let l = (pair[0].clamp(-1.0, 1.0) * 32767.0) as i16;
                let r = (pair[1].clamp(-1.0, 1.0) * 32767.0) as i16;
                if ch >= 2 {
                    dst[i * ch] = l;
                    dst[i * ch + 1] = r;
                } else {
                    dst[i] = l;
                }
            }
        } else if !fmt.is_float && fmt.bits == 32 {
            let dst = std::slice::from_raw_parts_mut(data as *mut i32, (frames as usize) * ch);
            for (i, pair) in src.chunks(2).enumerate() {
                if i >= frames as usize {
                    break;
                }
                let l = (pair[0].clamp(-1.0, 1.0) * 2147483647.0) as i32;
                let r = (pair[1].clamp(-1.0, 1.0) * 2147483647.0) as i32;
                if ch >= 2 {
                    dst[i * ch] = l;
                    dst[i * ch + 1] = r;
                } else {
                    dst[i] = l;
                }
            }
        } else {
            // int24
            let dst = std::slice::from_raw_parts_mut(data, (frames as usize) * ch * 3);
            for (i, pair) in src.chunks(2).enumerate() {
                if i >= frames as usize {
                    break;
                }
                let write24 = |v: f32, b: &mut [u8]| {
                    let raw = (v.clamp(-1.0, 1.0) * 8388607.0) as i32;
                    b[0] = (raw & 0xFF) as u8;
                    b[1] = ((raw >> 8) & 0xFF) as u8;
                    b[2] = ((raw >> 16) & 0xFF) as u8;
                };
                let base = i * ch * 3;
                write24(pair[0], &mut dst[base..base + 3]);
                if ch >= 2 {
                    write24(pair[1], &mut dst[base + 3..base + 6]);
                }
            }
        }
    }

    /// Fill a device buffer slot from the ring, silence if underrun.
    unsafe fn fill_slot(&self, data: *mut u8, frames: u32) {
        let n = frames as usize * 2;
        let mut tmp = vec![0.0f32; n];
        let got = self.ring.pop(&mut tmp);
        if got < frames as usize {
            for v in tmp.iter_mut().skip(got * 2) {
                *v = 0.0;
            }
            self.underruns.fetch_add(1, Ordering::Relaxed);
        }
        self.write_frames(data, frames, &tmp);
    }

    pub fn run(&mut self) {
        unsafe {
            let chunk = (self.sample_rate / 1000).max(64); // ~1ms
            while self.running.load(Ordering::Relaxed) {
                let wait = WaitForSingleObject(self.event, 250);
                if wait == WAIT_TIMEOUT {
                    continue;
                }
                if wait != WAIT_OBJECT_0 {
                    break;
                }
                let padding = match self.client.GetCurrentPadding() {
                    Ok(p) => p,
                    Err(_) => continue,
                };
                let available = self.buffer_frames.saturating_sub(padding);
                if available < chunk {
                    continue;
                }
                match self.render.GetBuffer(available) {
                    Ok(data) => {
                        self.fill_slot(data, available);
                        let _ = self.render.ReleaseBuffer(available, 0);
                    }
                    Err(_) => continue,
                }
            }
            let _ = self.client.Stop();
            let _ = CloseHandle(self.event);
        }
    }
}

impl Drop for WasapiRender {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}
