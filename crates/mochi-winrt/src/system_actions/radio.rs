use mochi_system::actions::{QuickActionsSnapshot, ToggleState};
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::WiFi::{
    WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO_LIST, WlanCloseHandle, WlanEnumInterfaces,
    WlanFreeMemory, WlanOpenHandle, WlanQueryInterface, wlan_interface_state_connected,
    wlan_intf_opcode_current_connection,
};

pub(super) fn probe_radios(state: &mut QuickActionsSnapshot) {
    let Ok(op) = Radio::GetRadiosAsync() else {
        state.wifi = ToggleState::Unavailable;
        state.bluetooth = ToggleState::Unavailable;
        return;
    };
    let Ok(radios) = op.join() else {
        state.wifi = ToggleState::Unavailable;
        state.bluetooth = ToggleState::Unavailable;
        return;
    };
    let mut wifi = ToggleState::Unavailable;
    let mut bt = ToggleState::Unavailable;
    let count = radios.Size().unwrap_or(0);
    for i in 0..count {
        let Ok(radio) = radios.GetAt(i) else {
            continue;
        };
        let Ok(kind) = radio.Kind() else {
            continue;
        };
        let st = match radio.State() {
            Ok(RadioState::On) => ToggleState::On,
            Ok(RadioState::Off) => ToggleState::Off,
            _ => ToggleState::Unavailable,
        };
        if kind == RadioKind::WiFi {
            wifi = st;
        } else if kind == RadioKind::Bluetooth {
            bt = st;
        }
    }
    state.wifi = wifi;
    state.bluetooth = bt;
}

pub(super) fn set_radio_state(
    kind: RadioKind,
    enable: bool,
) -> Result<ToggleState, crate::error::ServiceError> {
    let access = Radio::RequestAccessAsync()
        .map_err(|e| crate::error::ServiceError::Message(e.to_string()))?
        .join()
        .map_err(|e| crate::error::ServiceError::Message(e.to_string()))?;
    if access != RadioAccessStatus::Allowed {
        return Err(crate::error::ServiceError::Message(
            "Radio access denied by Windows privacy settings".to_string(),
        ));
    }
    let radios = Radio::GetRadiosAsync()
        .map_err(|e| crate::error::ServiceError::Message(e.to_string()))?
        .join()
        .map_err(|e| crate::error::ServiceError::Message(e.to_string()))?;
    let count = radios.Size().unwrap_or(0);
    let target = if enable {
        RadioState::On
    } else {
        RadioState::Off
    };
    let mut found = false;
    for i in 0..count {
        let Ok(radio) = radios.GetAt(i) else {
            continue;
        };
        if radio.Kind().ok() == Some(kind) {
            found = true;
            let status = radio
                .SetStateAsync(target)
                .map_err(|e| crate::error::ServiceError::Message(e.to_string()))?
                .join()
                .map_err(|e| crate::error::ServiceError::Message(e.to_string()))?;
            if status != RadioAccessStatus::Allowed {
                return Err(crate::error::ServiceError::Message(
                    "Radio state change denied".to_string(),
                ));
            }
        }
    }
    if !found {
        return Ok(ToggleState::Unavailable);
    }
    Ok(if enable {
        ToggleState::On
    } else {
        ToggleState::Off
    })
}

pub(super) fn probe_wifi_connection(state: &mut QuickActionsSnapshot) {
    state.wifi_ssid = None;
    state.wifi_signal_pct = None;
    if !state.wifi.is_on() {
        return;
    }
    let mut neg_ver = 0u32;
    let mut handle = HANDLE::default();
    // SAFETY: Opening WLAN client handle; closed before returning.
    if unsafe { WlanOpenHandle(2, None, &raw mut neg_ver, &raw mut handle) } != 0 {
        return;
    }
    let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
    // SAFETY: `handle` is valid and `list_ptr` is freed with `WlanFreeMemory`.
    if unsafe { WlanEnumInterfaces(handle, None, &raw mut list_ptr) } == 0 && !list_ptr.is_null() {
        // SAFETY: `list_ptr` points to a valid `WLAN_INTERFACE_INFO_LIST`.
        let count = unsafe { (*list_ptr).dwNumberOfItems } as usize;
        // SAFETY: `InterfaceInfo` array has `count` contiguous elements.
        let infos =
            unsafe { std::slice::from_raw_parts((*list_ptr).InterfaceInfo.as_ptr(), count) };
        for info in infos {
            if info.isState != wlan_interface_state_connected {
                continue;
            }
            let mut data_size = 0u32;
            let mut data_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
            // SAFETY: Querying current connection attributes for connected WLAN interface.
            let rc = unsafe {
                WlanQueryInterface(
                    handle,
                    &info.InterfaceGuid,
                    wlan_intf_opcode_current_connection,
                    None,
                    &raw mut data_size,
                    &raw mut data_ptr,
                    None,
                )
            };
            if rc == 0
                && !data_ptr.is_null()
                && (data_size as usize) >= std::mem::size_of::<WLAN_CONNECTION_ATTRIBUTES>()
            {
                // SAFETY: `data_ptr` points to a valid `WLAN_CONNECTION_ATTRIBUTES`.
                let attrs = unsafe { &*(data_ptr as *const WLAN_CONNECTION_ATTRIBUTES) };
                let ssid_len = (attrs.wlanAssociationAttributes.dot11Ssid.uSSIDLength as usize)
                    .min(attrs.wlanAssociationAttributes.dot11Ssid.ucSSID.len());
                let ssid = String::from_utf8_lossy(
                    &attrs.wlanAssociationAttributes.dot11Ssid.ucSSID[..ssid_len],
                )
                .trim()
                .to_string();
                if !ssid.is_empty() {
                    state.wifi_ssid = Some(ssid);
                }
                let sig = attrs.wlanAssociationAttributes.wlanSignalQuality.min(100) as u8;
                state.wifi_signal_pct = Some(sig);
                // SAFETY: `data_ptr` was allocated by `WlanQueryInterface`.
                unsafe { WlanFreeMemory(data_ptr) };
                break;
            }
            if !data_ptr.is_null() {
                // SAFETY: `data_ptr` was allocated by `WlanQueryInterface`.
                unsafe { WlanFreeMemory(data_ptr) };
            }
        }
        // SAFETY: `list_ptr` was allocated by `WlanEnumInterfaces`.
        unsafe { WlanFreeMemory(list_ptr.cast()) };
    }
    // SAFETY: `handle` is valid.
    unsafe {
        let _ = WlanCloseHandle(handle, None);
    }
}
