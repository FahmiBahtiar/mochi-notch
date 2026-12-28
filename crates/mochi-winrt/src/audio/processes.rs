use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_core::PCWSTR;

use crate::native::to_wide;

pub fn process_display_name(pid: u32) -> String {
    // SAFETY: OpenProcess returns Result; handle is closed before returning.
    let Ok(proc) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return format!("PID {pid}");
    };
    let mut buf = vec![0u16; 1024];
    let mut size = buf.len() as u32;
    // SAFETY: `proc` is valid and `buf` has `size` UTF-16 code units.
    let ok = unsafe {
        QueryFullProcessImageNameW(
            proc,
            PROCESS_NAME_WIN32,
            windows_core::PWSTR(buf.as_mut_ptr()),
            &raw mut size,
        )
    };
    // SAFETY: `proc` is valid.
    unsafe {
        let _ = CloseHandle(proc);
    }
    if ok.is_err() {
        return format!("PID {pid}");
    }
    let path = String::from_utf16_lossy(&buf[..size as usize]);
    if let Some(desc) = file_description(&path) {
        return desc;
    }
    Path::new(&path)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| format!("PID {pid}"))
}

pub fn file_description(path: &str) -> Option<String> {
    static DESC_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    let cache = DESC_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(cached) = guard.get(path)
    {
        return cached.clone();
    }
    let resolved = query_file_description(path);
    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= 128 {
            guard.clear();
        }
        guard.insert(path.to_string(), resolved.clone());
    }
    resolved
}

fn query_file_description(path: &str) -> Option<String> {
    let wide = to_wide(path);
    let mut dummy = 0u32;
    // SAFETY: `wide` is NUL-terminated UTF-16.
    let size = unsafe { GetFileVersionInfoSizeW(PCWSTR(wide.as_ptr()), Some(&raw mut dummy)) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    // SAFETY: `data` has `size` bytes.
    if unsafe {
        GetFileVersionInfoW(
            PCWSTR(wide.as_ptr()),
            Some(0),
            size,
            data.as_mut_ptr().cast(),
        )
    }
    .is_err()
    {
        return None;
    }
    let mut trans_ptr = std::ptr::null_mut();
    let mut trans_len = 0u32;
    let trans_q = to_wide("\\VarFileInfo\\Translation");
    // SAFETY: `data` holds valid version info.
    let has_trans = unsafe {
        VerQueryValueW(
            data.as_ptr().cast(),
            PCWSTR(trans_q.as_ptr()),
            &raw mut trans_ptr,
            &raw mut trans_len,
        )
    };
    let (lang, cp) = if has_trans.as_bool() && trans_len >= 4 && !trans_ptr.is_null() {
        // SAFETY: `trans_ptr` points to at least 2 u16 values inside `data`.
        let pair = unsafe { std::slice::from_raw_parts(trans_ptr.cast::<u16>(), 2) };
        (pair[0], pair[1])
    } else {
        (0x0409, 0x04B0)
    };
    let sub = to_wide(&format!(
        "\\StringFileInfo\\{lang:04x}{cp:04x}\\FileDescription"
    ));
    let mut val_ptr = std::ptr::null_mut();
    let mut val_len = 0u32;
    // SAFETY: `data` holds valid version info and `sub` is NUL-terminated UTF-16.
    let ok = unsafe {
        VerQueryValueW(
            data.as_ptr().cast(),
            PCWSTR(sub.as_ptr()),
            &raw mut val_ptr,
            &raw mut val_len,
        )
    };
    if ok.as_bool() && val_len > 0 && !val_ptr.is_null() {
        // SAFETY: `val_ptr` points to `val_len` UTF-16 code units inside `data`.
        let slice = unsafe { std::slice::from_raw_parts(val_ptr.cast::<u16>(), val_len as usize) };
        let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        let text = String::from_utf16_lossy(&slice[..end]).trim().to_string();
        if !text.is_empty() {
            return Some(text);
        }
    }
    None
}
