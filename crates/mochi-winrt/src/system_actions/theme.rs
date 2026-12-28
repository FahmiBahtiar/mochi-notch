use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD, RegCloseKey, RegCreateKeyExW, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};
use windows_core::PCWSTR;

use crate::native::to_wide;

const PERSONALIZE_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";

pub(super) fn read_dark_mode() -> bool {
    let sub = to_wide(PERSONALIZE_KEY);
    let val = to_wide("AppsUseLightTheme");
    let mut hkey = Default::default();
    // SAFETY: Opening HKCU Personalize key read-only.
    if unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            Some(0),
            KEY_READ,
            &raw mut hkey,
        )
    }
    .is_err()
    {
        return true;
    }
    let mut dword = 0u32;
    let mut bytes = std::mem::size_of::<u32>() as u32;
    // SAFETY: `hkey` is valid and `dword` is 4 bytes.
    let ok = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(val.as_ptr()),
            None,
            None,
            Some((&raw mut dword).cast()),
            Some(&raw mut bytes),
        )
    };
    // SAFETY: `hkey` is valid.
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if ok.is_ok() { dword == 0 } else { true }
}

pub(super) fn set_dark_mode(dark: bool) -> bool {
    let sub = to_wide(PERSONALIZE_KEY);
    let mut hkey = Default::default();
    // SAFETY: Opening or creating HKCU Personalize key for writing.
    if unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            Some(0),
            None,
            Default::default(),
            KEY_WRITE,
            None,
            &raw mut hkey,
            None,
        )
    }
    .is_err()
    {
        return false;
    }
    let light_val: u32 = if dark { 0 } else { 1 };
    let bytes = light_val.to_le_bytes();
    let mut ok = true;
    for name in ["AppsUseLightTheme", "SystemUsesLightTheme"] {
        let wname = to_wide(name);
        // SAFETY: `hkey` is valid and `bytes` is a 4-byte REG_DWORD.
        if unsafe {
            RegSetValueExW(
                hkey,
                PCWSTR(wname.as_ptr()),
                Some(0),
                REG_DWORD,
                Some(&bytes),
            )
        }
        .is_err()
        {
            ok = false;
        }
    }
    // SAFETY: `hkey` is valid.
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if ok {
        let param = to_wide("ImmersiveColorSet");
        // SAFETY: Notifying top-level windows of theme change with short timeout.
        unsafe {
            let _ = SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(param.as_ptr() as isize),
                SMTO_ABORTIFHUNG,
                200,
                None,
            );
        }
    }
    ok
}
