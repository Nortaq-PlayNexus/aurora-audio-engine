//! WASAPI device enumeration and format handling.

use windows::core::{GUID, PCWSTR, PWSTR};
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IMMDevice, IMMDeviceCollection, IMMDeviceEnumerator, DEVICE_STATE,
    DEVICE_STATEMASK_ALL,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, STGM_READ};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;

// CLSID_MMDeviceEnumerator
const CLSID_MMDEVICE_ENUMERATOR: GUID = GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);
// KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: GUID =
    GUID::from_u128(0x00000003_0000_0010_8000_00AA00389B71);
// PKEY_Device_FriendlyName
const PKEY_DEVICE_FRIENDLY_NAME_FMTID: GUID =
    GUID::from_u128(0xA45C254E_DF1C_4EFD_8020_67D146A850E0);
const PKEY_DEVICE_FRIENDLY_NAME_PID: u32 = 14;

pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// Enumerate all render (output) devices usable as loopback capture
/// or as the monitor/virtual-mic render target.
pub fn list_render_devices() -> windows::core::Result<Vec<AudioDevice>> {
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&CLSID_MMDEVICE_ENUMERATOR, None, CLSCTX_ALL)? };
    let collection: IMMDeviceCollection =
        unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE(DEVICE_STATEMASK_ALL))? };
    let count = unsafe { collection.GetCount()? };

    let default_id = default_render_device_id()?;

    let mut devices = Vec::new();
    for i in 0..count {
        let device: IMMDevice = unsafe { collection.Item(i)? };
        if let Ok(info) = device_info(&device, &default_id) {
            if info.name.is_empty() {
                continue;
            }
            devices.push(info);
        }
    }
    Ok(devices)
}

fn default_render_device_id() -> windows::core::Result<String> {
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&CLSID_MMDEVICE_ENUMERATOR, None, CLSCTX_ALL)? };
    match unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) } {
        Ok(dev) => {
            let pw: PWSTR = unsafe { dev.GetId()? };
            let s = unsafe { pw.to_string()? };
            unsafe {
                CoTaskMemFree(Some(pw.as_ptr().cast()));
            }
            Ok(s)
        }
        Err(_) => Ok(String::new()),
    }
}

pub fn device_info(device: &IMMDevice, default_id: &str) -> windows::core::Result<AudioDevice> {
    let pw: PWSTR = unsafe { device.GetId()? };
    let id = unsafe { pw.to_string()? };
    unsafe {
        CoTaskMemFree(Some(pw.as_ptr().cast()));
    }

    let name = match device_friendly_name(device) {
        Ok(n) => n,
        Err(_) => id.clone(),
    };

    let is_default = !default_id.is_empty() && id == default_id;
    Ok(AudioDevice {
        id,
        name,
        is_default,
    })
}

fn device_friendly_name(device: &IMMDevice) -> windows::core::Result<String> {
    let store: IPropertyStore = unsafe { device.OpenPropertyStore(STGM_READ)? };
    let key = windows::Win32::Foundation::PROPERTYKEY {
        fmtid: PKEY_DEVICE_FRIENDLY_NAME_FMTID,
        pid: PKEY_DEVICE_FRIENDLY_NAME_PID,
    };
    let value = unsafe { store.GetValue(&key)? };
    let name = unsafe {
        let ptr = value.Anonymous.Anonymous.Anonymous.pwszVal;
        if ptr.is_null() {
            String::new()
        } else {
            ptr.to_string()?
        }
    };
    Ok(name)
}

/// Get the format tag, sample rate, channels, bits and whether float.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveFormat {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits: u16,
    pub is_float: bool,
    pub block_align: u16,
}

/// Parse a WAVEFORMATEX returned by WASAPI (may be WAVEFORMATEXTENSIBLE).
///
/// # Safety
///
/// `ptr` must point to at least 40 readable bytes of a `WAVEFORMATEX` /
/// `WAVEFORMATEXTENSIBLE` structure for the lifetime of the call, or be null
/// (which is accepted and returns `None`). Reads are performed unaligned so
/// the buffer does not need to satisfy C struct alignment, but it must be
/// valid for reads.
pub unsafe fn parse_wave_format(ptr: *const u8) -> Option<WaveFormat> {
    if ptr.is_null() {
        return None;
    }
    // Use unaligned reads: WASAPI buffers are byte streams that are not
    // guaranteed to satisfy the alignment of the C struct fields.
    let tag = std::ptr::read_unaligned(ptr.cast::<u16>());
    // These fields share the same offsets in WAVEFORMATEX and
    // WAVEFORMATEXTENSIBLE.
    let channels = std::ptr::read_unaligned(ptr.add(2).cast::<u16>());
    let rate = std::ptr::read_unaligned(ptr.add(4).cast::<u32>());
    let block_align = std::ptr::read_unaligned(ptr.add(12).cast::<u16>());
    let bits = std::ptr::read_unaligned(ptr.add(14).cast::<u16>());

    // Determine float-ness: tag IEEE_FLOAT (3) or extensible with float subformat.
    let is_float = if tag == 3 {
        true
    } else if tag == 0xFFFE {
        // WAVEFORMATEXTENSIBLE: SubFormat GUID is at byte offset 24
        // (WAVEFORMATEX 18 bytes + wValidBitsPerSample 2 + dwChannelMask 4).
        let sub = std::ptr::read_unaligned(ptr.add(24).cast::<GUID>());
        sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
    } else {
        false
    };

    Some(WaveFormat {
        sample_rate: rate,
        channels,
        bits,
        is_float,
        block_align,
    })
}

/// Build a WAVEFORMATEXTENSIBLE for a requested internal format (f32 stereo).
pub fn make_float_stereo_format(sample_rate: u32, channels: u16) -> [u8; 40] {
    // WAVEFORMATEXTENSIBLE = WAVEFORMATEX (18) + 2 + 4 + GUID(16) = 40 bytes
    let mut buf = [0u8; 40];
    let block_align = channels * 4;
    let avg_bytes = sample_rate * block_align as u32;
    // wFormatTag = WAVE_FORMAT_EXTENSIBLE
    buf[0..2].copy_from_slice(&0xFFFEu16.to_le_bytes());
    // nChannels
    buf[2..4].copy_from_slice(&channels.to_le_bytes());
    // nSamplesPerSec
    buf[4..8].copy_from_slice(&sample_rate.to_le_bytes());
    // nAvgBytesPerSec
    buf[8..12].copy_from_slice(&avg_bytes.to_le_bytes());
    // nBlockAlign
    buf[12..14].copy_from_slice(&block_align.to_le_bytes());
    // wBitsPerSample
    buf[14..16].copy_from_slice(&32u16.to_le_bytes());
    // cbSize = 22 (rest of extensible)
    buf[16..18].copy_from_slice(&22u16.to_le_bytes());
    // wValidBitsPerSample
    buf[18..20].copy_from_slice(&32u16.to_le_bytes());
    // dwChannelMask: stereo = 0x3
    buf[20..24].copy_from_slice(&0x3u32.to_le_bytes());
    // SubFormat = KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
    buf[24..28].copy_from_slice(&KSDATAFORMAT_SUBTYPE_IEEE_FLOAT.data1.to_le_bytes());
    buf[28..30].copy_from_slice(&KSDATAFORMAT_SUBTYPE_IEEE_FLOAT.data2.to_le_bytes());
    buf[30..32].copy_from_slice(&KSDATAFORMAT_SUBTYPE_IEEE_FLOAT.data3.to_le_bytes());
    buf[32..40].copy_from_slice(&KSDATAFORMAT_SUBTYPE_IEEE_FLOAT.data4);
    buf
}

/// Create a PCWSTR from a string, returning it alongside the backing storage.
pub fn pcwstr_from(s: &str) -> (PCWSTR, Vec<u16>) {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    (PCWSTR::from_raw(v.as_ptr()), v)
}

pub const STREAM_FLAGS_LOOPBACK: u32 = 0x0002_0000;
pub const STREAM_FLAGS_EVENTCALLBACK: u32 = 0x0004_0000;
