//! WASAPI microphone capture: grabs the default (or selected) input
//! device for voice activity detection, ducking and voice enhancement.

use crate::ring::Ring;
use crate::wasapi::device::{parse_wave_format, pcwstr_from, WaveFormat};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

const CLSID_MMDEVICE_ENUMERATOR: windows::core::GUID =
    windows::core::GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);

pub struct MicCaptureConfig {
    pub device_id: String,
    pub buffer_hns: u64,
}

pub struct MicCapture {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    event: HANDLE,
    format: WaveFormat,
    ring: Arc<Ring>,
    running: Arc<AtomicBool>,
}

impl MicCapture {
    pub fn open(
        cfg: &MicCaptureConfig,
        ring: Arc<Ring>,
        running: Arc<AtomicBool>,
    ) -> windows::core::Result<Self> {
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&CLSID_MMDEVICE_ENUMERATOR, None, CLSCTX_ALL)?;
            let device: IMMDevice = if cfg.device_id.is_empty() {
                enumerator.GetDefaultAudioEndpoint(eCapture, eCommunications)?
            } else {
                let (id, backing) = pcwstr_from(&cfg.device_id);
                let _ = backing;
                enumerator.GetDevice(id)?
            };

            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let mix_ptr = client.GetMixFormat()?;
            let format = parse_wave_format(mix_ptr.cast()).unwrap_or(WaveFormat {
                sample_rate: 48000,
                channels: 2,
                bits: 32,
                is_float: true,
                block_align: 8,
            });
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                crate::wasapi::device::STREAM_FLAGS_EVENTCALLBACK,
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
                ring,
                running,
            })
        }
    }

    unsafe fn pump(&mut self) {
        loop {
            let mut data: *mut u8 = std::ptr::null_mut();
            let mut frames: u32 = 0;
            let mut flags: u32 = 0;
            if self
                .capture
                .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
                .is_err()
                || frames == 0
            {
                break;
            }
            let silent = flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
            let mut tmp = vec![0.0f32; (frames as usize) * 2];
            if !silent && !data.is_null() {
                let ch = self.format.channels.max(1) as usize;
                let bits = self.format.bits;
                let is_float = self.format.is_float;
                if is_float && bits == 32 {
                    let src =
                        std::slice::from_raw_parts(data as *const f32, (frames as usize) * ch);
                    for (i, pair) in tmp.chunks_mut(2).enumerate() {
                        if ch >= 2 {
                            pair[0] = src[i * ch];
                            pair[1] = src[i * ch + 1];
                        } else {
                            pair[0] = src[i];
                            pair[1] = src[i];
                        }
                    }
                } else if !is_float && bits == 16 {
                    let src =
                        std::slice::from_raw_parts(data as *const i16, (frames as usize) * ch);
                    for (i, pair) in tmp.chunks_mut(2).enumerate() {
                        let l = src[i * ch] as f32 / 32768.0;
                        pair[0] = l;
                        pair[1] = if ch >= 2 {
                            src[i * ch + 1] as f32 / 32768.0
                        } else {
                            l
                        };
                    }
                }
            }
            self.ring.push(&tmp);
            let _ = self.capture.ReleaseBuffer(frames);
        }
    }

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

impl Drop for MicCapture {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}
