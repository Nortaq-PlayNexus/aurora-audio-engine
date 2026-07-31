//! WASAPI loopback capture: event-driven, low-latency, converts to
//! interleaved f32 stereo frames written into a shared Ring.

use crate::ring::Ring;
use crate::wasapi::device::{parse_wave_format, pcwstr_from, WaveFormat};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

const CLSID_MMDEVICE_ENUMERATOR: windows::core::GUID =
    windows::core::GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);

pub struct LoopbackCaptureConfig {
    /// Device id; empty = default render device.
    pub device_id: String,
    /// Buffer duration in 100ns units. 30000 = 3ms.
    pub buffer_hns: u64,
    /// Attempt exclusive-mode stream? (loopback is shared-only, so this
    /// controls the render-side exclusivity instead; kept for calibration.)
    pub _exclusive: bool,
}

pub struct LoopbackCapture {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    event: HANDLE,
    format: WaveFormat,
    sample_rate: u32,
    ring: Arc<Ring>,
    running: Arc<AtomicBool>,
}

impl LoopbackCapture {
    /// Open the loopback stream. Must be called on the thread that runs it.
    pub fn open(
        cfg: &LoopbackCaptureConfig,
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

            // Mix format gives the format Windows actually uses.
            let mix_ptr = client.GetMixFormat()?;
            let format = parse_wave_format(mix_ptr.cast()).unwrap_or(WaveFormat {
                sample_rate: 48000,
                channels: 2,
                bits: 32,
                is_float: true,
                block_align: 8,
            });
            let sample_rate = format.sample_rate;
            // Request the buffer duration in 100ns units.
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                crate::wasapi::device::STREAM_FLAGS_LOOPBACK
                    | crate::wasapi::device::STREAM_FLAGS_EVENTCALLBACK,
                cfg.buffer_hns as i64,
                0,
                mix_ptr.cast(),
                None,
            )?;
            CoTaskMemFree(Some(mix_ptr.cast()));

            let event = CreateEventW(None, true, false, None)?;
            client.SetEventHandle(event)?;

            let capture: IAudioCaptureClient = client.GetService()?;
            client.Start()?;

            Ok(Self {
                client,
                capture,
                event,
                format,
                sample_rate,
                ring,
                running,
            })
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Read available data until buffer empty. Returns frames processed.
    pub fn pump(&mut self) -> u32 {
        let mut total: u32 = 0;
        unsafe {
            loop {
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut frames: u32 = 0;
                let mut flags: u32 = 0;
                let hr = self
                    .capture
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None);
                if hr.is_err() {
                    break;
                }
                if frames == 0 {
                    break;
                }
                let silent = flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
                let mut tmp = vec![0.0f32; (frames as usize) * 2];
                if !silent && !data.is_null() {
                    self.convert_frames(data, frames, &mut tmp);
                }
                self.ring.push(&tmp);
                let _ = self.capture.ReleaseBuffer(frames);
                total += frames;
            }
        }
        total
    }

    /// Convert from WASAPI format to interleaved stereo f32.
    unsafe fn convert_frames(&self, data: *mut u8, frames: u32, out: &mut [f32]) {
        let fmt = &self.format;
        let ch = fmt.channels.max(1) as usize;
        let bits = fmt.bits;
        let is_float = fmt.is_float;

        if is_float && bits == 32 {
            let src = std::slice::from_raw_parts(data as *const f32, (frames as usize) * ch);
            for (i, out_pair) in out.chunks_mut(2).enumerate() {
                if ch >= 2 {
                    out_pair[0] = src[i * ch];
                    out_pair[1] = src[i * ch + 1];
                } else {
                    out_pair[0] = src[i];
                    out_pair[1] = src[i];
                }
            }
        } else if !is_float && bits == 16 {
            let src = std::slice::from_raw_parts(data as *const i16, (frames as usize) * ch);
            for (i, out_pair) in out.chunks_mut(2).enumerate() {
                let l = src[i * ch] as f32 / 32768.0;
                let r = if ch >= 2 {
                    src[i * ch + 1] as f32 / 32768.0
                } else {
                    l
                };
                out_pair[0] = l;
                out_pair[1] = r;
            }
        } else if !is_float && bits == 32 {
            let src = std::slice::from_raw_parts(data as *const i32, (frames as usize) * ch);
            for (i, out_pair) in out.chunks_mut(2).enumerate() {
                let l = src[i * ch] as f32 / 2147483648.0;
                let r = if ch >= 2 {
                    src[i * ch + 1] as f32 / 2147483648.0
                } else {
                    l
                };
                out_pair[0] = l;
                out_pair[1] = r;
            }
        } else {
            // int24 fallback: read 3 bytes per sample
            let src = std::slice::from_raw_parts(data, (frames as usize) * ch * 3);
            for (i, out_pair) in out.chunks_mut(2).enumerate() {
                let read24 = |b: &[u8]| -> f32 {
                    let raw = (b[0] as i32) | ((b[1] as i32) << 8) | ((b[2] as i32) << 16);
                    let raw = if raw & 0x800000 != 0 {
                        raw | !0xFFFFFF
                    } else {
                        raw
                    };
                    raw as f32 / 8388608.0
                };
                let base = i * ch * 3;
                out_pair[0] = read24(&src[base..base + 3]);
                if ch >= 2 {
                    out_pair[1] = read24(&src[base + 3..base + 6]);
                } else {
                    out_pair[1] = out_pair[0];
                }
            }
        }
    }

    /// Run the capture loop until `running` is false. Returns when stopped.
    pub fn run(&mut self) {
        unsafe {
            while self.running.load(Ordering::Relaxed) {
                let wait = WaitForSingleObject(self.event, 250);
                if wait == WAIT_OBJECT_0 {
                    self.pump();
                } else if wait == WAIT_TIMEOUT {
                    continue;
                } else {
                    break;
                }
            }
            let _ = self.client.Stop();
            let _ = CloseHandle(self.event);
        }
    }
}

impl Drop for LoopbackCapture {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}
