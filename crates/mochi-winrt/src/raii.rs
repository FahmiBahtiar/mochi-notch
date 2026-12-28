use windows::Win32::Foundation::{CloseHandle, FreeLibrary, HANDLE, HMODULE};
use windows::Win32::Graphics::Gdi::{DeleteDC, DeleteObject, HDC, HGDIOBJ};
use windows::Win32::NetworkManagement::WiFi::WlanCloseHandle;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Registry::{HKEY, RegCloseKey};

/// RAII guard for COM apartment initialization (`CoInitializeEx` / `CoUninitialize`).
pub(crate) struct ComGuard(bool);

impl ComGuard {
    pub(crate) fn mta() -> Self {
        // SAFETY: Initializes COM MTA on the current worker thread; balanced by `CoUninitialize` in `Drop` when `S_OK`/`S_FALSE`.
        let ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        Self(ok)
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: Matches the successful `CoInitializeEx` call on the same thread.
            unsafe {
                CoUninitialize();
            }
        }
    }
}

/// RAII guard for Win32 `HANDLE` closed via `CloseHandle`.
pub(crate) struct HandleGuard(pub(crate) HANDLE);

impl HandleGuard {
    pub(crate) fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` is an owned Win32 kernel handle.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// RAII guard for Win32 kernel Event handles (`CreateEventW`), safe to signal/wait across threads.
pub(crate) struct EventHandle(pub(crate) HANDLE);

// SAFETY: Win32 kernel Event handles are thread-safe kernel objects (`SetEvent`/`WaitForMultipleObjects`).
unsafe impl Send for EventHandle {}
// SAFETY: Win32 kernel Event handles support concurrent `SetEvent` and `WaitForMultipleObjects`.
unsafe impl Sync for EventHandle {}

impl EventHandle {
    pub(crate) fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for EventHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` is an owned Win32 kernel Event handle.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// RAII guard for Win32 registry `HKEY` closed via `RegCloseKey`.
pub(crate) struct RegKeyGuard(pub(crate) HKEY);

impl RegKeyGuard {
    pub(crate) fn raw(&self) -> HKEY {
        self.0
    }
}

impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` is an owned registry handle opened via `RegOpenKeyExW`.
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

/// RAII guard for GDI objects (`HBITMAP`, etc.) freed via `DeleteObject`.
pub(crate) struct GdiObjGuard(pub(crate) HGDIOBJ);

impl Drop for GdiObjGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` is an owned GDI object not selected into any active DC.
            unsafe {
                let _ = DeleteObject(self.0);
            }
        }
    }
}

/// RAII guard for memory `HDC` freed via `DeleteDC`.
pub(crate) struct DcGuard(pub(crate) HDC);

impl DcGuard {
    pub(crate) fn raw(&self) -> HDC {
        self.0
    }
}

impl Drop for DcGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` was created via `CreateCompatibleDC`.
            unsafe {
                let _ = DeleteDC(self.0);
            }
        }
    }
}

/// RAII guard for dynamically loaded `HMODULE` freed via `FreeLibrary`.
pub(crate) struct ModuleGuard(pub(crate) HMODULE);

impl ModuleGuard {
    pub(crate) fn raw(&self) -> HMODULE {
        self.0
    }

    pub(crate) fn into_raw(mut self) -> HMODULE {
        let h = self.0;
        self.0 = HMODULE::default();
        h
    }
}

impl Drop for ModuleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` was loaded via `LoadLibraryW`.
            unsafe {
                let _ = FreeLibrary(self.0);
            }
        }
    }
}

/// RAII guard for a WLAN client handle opened via `WlanOpenHandle`.
pub(crate) struct WlanHandleGuard(pub(crate) HANDLE);

impl WlanHandleGuard {
    pub(crate) fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for WlanHandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` was opened via `WlanOpenHandle`.
            unsafe {
                let _ = WlanCloseHandle(self.0, None);
            }
        }
    }
}

/// RAII guard for a background watcher thread wake/stop callback.
pub struct WatcherHandle {
    on_stop: Option<Box<dyn FnOnce() + Send>>,
}

impl WatcherHandle {
    pub(crate) fn new(on_stop: impl FnOnce() + Send + 'static) -> Self {
        Self {
            on_stop: Some(Box::new(on_stop)),
        }
    }

    pub fn stop(&mut self) {
        if let Some(f) = self.on_stop.take() {
            f();
        }
    }
}

impl Drop for WatcherHandle {
    fn drop(&mut self) {
        self.stop();
    }
}
