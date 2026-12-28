use std::path::Path;

use windows::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, WPARAM,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_EXPAND_SZ, RegCloseKey, RegCreateKeyExW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};
use windows_core::PCWSTR;

use crate::native::to_wide;

pub struct UserPath;

impl UserPath {
    const KEY: &str = "Environment";

    fn entries() -> Result<Vec<String>, crate::error::ServiceError> {
        let sub = to_wide(Self::KEY);
        let val = to_wide("Path");
        let mut hkey = Default::default();
        // SAFETY: `sub` is NUL-terminated UTF-16; `hkey` is closed before returning.
        let open_err = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(sub.as_ptr()),
                Some(0),
                KEY_READ,
                &raw mut hkey,
            )
        };
        if open_err == ERROR_FILE_NOT_FOUND {
            return Ok(Vec::new());
        }
        if open_err.is_err() {
            return Err(crate::error::ServiceError::Message(format!(
                "RegOpenKeyExW failed: {}",
                open_err.0
            )));
        }

        let mut out = Err(crate::error::ServiceError::Message(
            "RegQueryValueExW exceeded retry limit".to_string(),
        ));
        for _ in 0..4 {
            let mut bytes = 0u32;
            // SAFETY: Querying required buffer size.
            let size_err = unsafe {
                RegQueryValueExW(
                    hkey,
                    PCWSTR(val.as_ptr()),
                    None,
                    None,
                    None,
                    Some(&raw mut bytes),
                )
            };
            if size_err == ERROR_FILE_NOT_FOUND || bytes == 0 {
                out = Ok(Vec::new());
                break;
            }
            if size_err.is_err() {
                out = Err(crate::error::ServiceError::Message(format!(
                    "RegQueryValueExW size failed: {}",
                    size_err.0
                )));
                break;
            }
            let mut buf = vec![0u16; (bytes as usize).div_ceil(2) + 1];
            let mut actual = (buf.len() * 2) as u32;
            // SAFETY: `buf` has `actual` bytes capacity.
            let read_err = unsafe {
                RegQueryValueExW(
                    hkey,
                    PCWSTR(val.as_ptr()),
                    None,
                    None,
                    Some(buf.as_mut_ptr().cast()),
                    Some(&raw mut actual),
                )
            };
            if read_err == ERROR_MORE_DATA {
                continue;
            }
            if read_err == ERROR_FILE_NOT_FOUND {
                out = Ok(Vec::new());
                break;
            }
            if read_err.is_err() {
                out = Err(crate::error::ServiceError::Message(format!(
                    "RegQueryValueExW read failed: {}",
                    read_err.0
                )));
                break;
            }
            let len = (actual as usize / 2).min(buf.len());
            let s = String::from_utf16_lossy(&buf[..len])
                .trim_end_matches('\0')
                .to_string();
            out = Ok(Self::parse_entries(&s));
            break;
        }
        // SAFETY: `hkey` is valid.
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        out
    }

    pub(super) fn parse_entries(raw: &str) -> Vec<String> {
        raw.split(';')
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect()
    }

    pub(super) fn update_entries(existing: &[String], dir: &str, on: bool) -> Vec<String> {
        let mut entries: Vec<String> = existing
            .iter()
            .filter(|e| !Self::same(e, dir))
            .cloned()
            .collect();
        if on {
            entries.push(dir.to_string());
        }
        entries
    }

    fn same(a: &str, b: &str) -> bool {
        a.trim_end_matches('\\')
            .eq_ignore_ascii_case(b.trim_end_matches('\\'))
    }

    pub fn contains(dir: &Path) -> bool {
        let d = dir.to_string_lossy();
        Self::entries().is_ok_and(|list| list.iter().any(|e| Self::same(e, &d)))
    }

    pub fn set(dir: &Path, on: bool) -> bool {
        let Ok(existing) = Self::entries() else {
            return false;
        };
        let d = dir.to_string_lossy();
        let entries = Self::update_entries(&existing, &d, on);
        let joined = entries.join(";");
        let sub = to_wide(Self::KEY);
        let val = to_wide("Path");
        let mut hkey = Default::default();
        // SAFETY: `sub` is NUL-terminated UTF-16; `hkey` is closed before returning.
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
        let wide = to_wide(&joined);
        // SAFETY: `wide` is NUL-terminated UTF-16 and `wide.len() * 2` is its byte length.
        let bytes =
            unsafe { std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2) };
        // SAFETY: `hkey` is valid.
        let ok = unsafe {
            RegSetValueExW(
                hkey,
                PCWSTR(val.as_ptr()),
                Some(0),
                REG_EXPAND_SZ,
                Some(bytes),
            )
        }
        .is_ok();
        // SAFETY: `hkey` is valid.
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if ok {
            let env = to_wide("Environment");
            // SAFETY: Broadcasting WM_SETTINGCHANGE for Environment.
            unsafe {
                let _ = SendMessageTimeoutW(
                    HWND_BROADCAST,
                    WM_SETTINGCHANGE,
                    WPARAM(0),
                    LPARAM(env.as_ptr() as isize),
                    SMTO_ABORTIFHUNG,
                    3000,
                    None,
                );
            }
        }
        ok
    }
}

pub fn copy_text_to_clipboard(text: &str) -> bool {
    let wide = to_wide(text);
    let bytes = wide.len() * 2;
    // SAFETY: Standard Win32 clipboard sequence with CF_UNICODETEXT (13).
    unsafe {
        if OpenClipboard(Some(HWND::default())).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let Ok(hmem): Result<HGLOBAL, _> = GlobalAlloc(GMEM_MOVEABLE, bytes) else {
            let _ = CloseClipboard();
            return false;
        };
        let ptr = GlobalLock(hmem);
        if ptr.is_null() {
            let _ = GlobalFree(Some(hmem));
            let _ = CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr().cast::<u8>(), ptr.cast::<u8>(), bytes);
        let _ = GlobalUnlock(hmem);
        let ok = SetClipboardData(13, Some(HANDLE(hmem.0))).is_ok();
        if !ok {
            let _ = GlobalFree(Some(hmem));
        }
        let _ = CloseClipboard();
        ok
    }
}
