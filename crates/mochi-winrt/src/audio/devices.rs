use mochi_system::actions::AudioEndpointInfo;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, IMMDevice, IMMDeviceEnumerator, eCommunications, eConsole, eMultimedia,
    eRender,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
use windows_core::{GUID, PCWSTR};

use crate::native::to_wide;
use crate::paths::{Glyphs, HudKind, HudMessage};
use crate::strings::Language;

use super::CLSID_POLICY_CONFIG_CLIENT;
use super::IPolicyConfig;

const PKEY_AUDIO_ENDPOINT_FORM_FACTOR: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e),
    pid: 0,
};

pub(super) fn device_id(dev: &IMMDevice) -> Option<String> {
    // SAFETY: `dev` is a valid IMMDevice.
    let pw = unsafe { dev.GetId() }.ok()?;
    // SAFETY: `pw` is a valid COM-allocated PWSTR.
    let s = unsafe { pw.to_string() }.ok();
    // SAFETY: `pw` was allocated by COM task allocator.
    unsafe { CoTaskMemFree(Some(pw.0.cast())) };
    s
}

pub(super) fn enumerate_render_devices(
    enumerator: &IMMDeviceEnumerator,
    default_id: Option<&str>,
    lang: Language,
) -> Vec<AudioEndpointInfo> {
    let mut out = Vec::new();
    // SAFETY: Enumerating active audio render endpoints.
    let Ok(col) = (unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }) else {
        return out;
    };
    // SAFETY: Reading endpoint count.
    let count = unsafe { col.GetCount() }.unwrap_or(0);
    for i in 0..count {
        // SAFETY: Accessing endpoint `i`.
        let Ok(dev) = (unsafe { col.Item(i) }) else {
            continue;
        };
        let Some(id) = device_id(&dev) else {
            continue;
        };
        let (name, is_headphones) = describe_device(&dev, lang);
        let is_default = default_id.is_some_and(|d| d == id);
        out.push(AudioEndpointInfo {
            id,
            name,
            is_headphones,
            is_default,
        });
    }
    out
}

pub(super) fn set_default_audio_endpoint(device_id: &str) -> bool {
    // SAFETY: CoCreateInstance creates the Windows PolicyConfigClient COM object.
    let Ok(policy): windows_core::Result<IPolicyConfig> =
        (unsafe { CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL) })
    else {
        return false;
    };
    let wide = to_wide(device_id);
    let mut ok = true;
    for role in [eConsole, eMultimedia, eCommunications] {
        // SAFETY: `wide` is NUL-terminated UTF-16 and `policy` is a valid `IPolicyConfig` COM object.
        let hr = unsafe { policy.set_default_endpoint(PCWSTR(wide.as_ptr()), role) };
        if hr.is_err() {
            ok = false;
        }
    }
    ok
}

pub(super) fn describe_device(dev: &IMMDevice, lang: Language) -> (String, bool) {
    let mut name = lang.strings().hud_audio_output.to_string();
    let mut headphones = false;
    // SAFETY: Opening read-only property store on `dev`.
    if let Ok(store) = unsafe { dev.OpenPropertyStore(STGM_READ) } {
        // SAFETY: Reading PKEY_Device_FriendlyName.
        if let Ok(mut pv) = unsafe { store.GetValue(&PKEY_Device_FriendlyName) } {
            let s = pv.to_string();
            if !s.is_empty() {
                name = s;
            }
            // SAFETY: Clearing PROPVARIANT.
            unsafe {
                let _ = PropVariantClear(&raw mut pv);
            }
        }
        // SAFETY: Reading PKEY_AudioEndpoint_FormFactor.
        if let Ok(mut pv) = unsafe { store.GetValue(&PKEY_AUDIO_ENDPOINT_FORM_FACTOR) } {
            if let Ok(ff) = u32::try_from(&pv) {
                headphones = ff == 3 || ff == 5;
            }
            // SAFETY: Clearing PROPVARIANT.
            unsafe {
                let _ = PropVariantClear(&raw mut pv);
            }
        }
    }
    (name, headphones)
}

pub(super) fn volume_message(level: f32, muted: bool, lang: Language) -> HudMessage {
    let s = lang.strings();
    let percent = (level * 100.0).round() as i32;
    let glyph = if muted || percent == 0 {
        Glyphs::MUTE
    } else if percent < 34 {
        Glyphs::VOLUME_1
    } else if percent < 67 {
        Glyphs::VOLUME_2
    } else {
        Glyphs::VOLUME_3
    };
    let mut msg = if muted {
        let mut m = HudMessage::new(glyph, s.hud_muted);
        m.level = Some(0.0);
        m
    } else {
        let mut m = HudMessage::new(glyph, s.hud_volume);
        m.value = Some(percent.to_string());
        m.level = Some(f64::from(level));
        m
    };
    msg.kind = HudKind::Volume;
    msg
}
