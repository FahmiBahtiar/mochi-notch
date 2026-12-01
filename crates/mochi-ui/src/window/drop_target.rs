use std::cell::RefCell;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, POINT, POINTL};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl,
    ReleaseStgMedium,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows_core::{Ref, implement};

use crate::state::NotchApp;

use super::WindowHost;
use super::present::render_and_present;
use super::wnd_proc::get_host_rc;

#[implement(IDropTarget)]
pub(super) struct MochiDropTarget {
    pub hwnd: HWND,
}

impl MochiDropTarget {
    fn host(&self) -> Option<Rc<RefCell<WindowHost>>> {
        get_host_rc(self.hwnd)
    }

    fn client_dip(&self, host: &WindowHost, pt: &POINTL) -> (f64, f64) {
        let mut p = POINT { x: pt.x, y: pt.y };
        // SAFETY: Converting screen coordinates to client coordinates.
        unsafe {
            let _ = ScreenToClient(self.hwnd, &raw mut p);
        }
        let scale = host.last_scale.max(0.5);
        (f64::from(p.x) / scale, f64::from(p.y) / scale)
    }
}

impl IDropTarget_Impl for MochiDropTarget_Impl {
    fn DragEnter(
        &self,
        pdataobj: Ref<'_, IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows_core::Result<()> {
        let Some(host_rc) = self.host() else {
            if !pdweffect.is_null() {
                // SAFETY: Caller provides valid `pdweffect` pointer.
                unsafe { *pdweffect = DROPEFFECT_NONE };
            }
            return Ok(());
        };
        let Ok(mut host) = host_rc.try_borrow_mut() else {
            if !pdweffect.is_null() {
                // SAFETY: Caller provides valid `pdweffect` pointer.
                unsafe { *pdweffect = DROPEFFECT_NONE };
            }
            return Ok(());
        };
        let count = pdataobj.as_ref().and_then(extract_hdrop_count);
        if let Some(n) = count
            && n > 0
        {
            if !pdweffect.is_null() {
                // SAFETY: Caller provides valid `pdweffect` pointer.
                unsafe { *pdweffect = DROPEFFECT_COPY };
            }
            let dip = self.client_dip(&host, pt);
            if let Ok(mut app) = host.app.try_borrow_mut() {
                app.on_drag_enter(n, dip, Some(&host.factories));
            }
            render_and_present(&mut host);
        } else {
            if !pdweffect.is_null() {
                // SAFETY: Caller provides valid `pdweffect` pointer.
                unsafe { *pdweffect = DROPEFFECT_NONE };
            }
            if let Ok(mut app) = host.app.try_borrow_mut() {
                app.clear_drag_approach(Some(&host.factories));
            }
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows_core::Result<()> {
        let Some(host_rc) = self.host() else {
            if !pdweffect.is_null() {
                // SAFETY: Caller provides valid `pdweffect` pointer.
                unsafe { *pdweffect = DROPEFFECT_NONE };
            }
            return Ok(());
        };
        let Ok(host) = host_rc.try_borrow() else {
            if !pdweffect.is_null() {
                // SAFETY: Caller provides valid `pdweffect` pointer.
                unsafe { *pdweffect = DROPEFFECT_NONE };
            }
            return Ok(());
        };
        if host.app.try_borrow().is_ok_and(|a| a.drop_hinting) {
            if !pdweffect.is_null() {
                // SAFETY: Caller provides valid `pdweffect` pointer.
                unsafe { *pdweffect = DROPEFFECT_COPY };
            }
            let dip = self.client_dip(&host, pt);
            if let Ok(mut app) = host.app.try_borrow_mut() {
                app.on_drag_over(dip);
            }
        } else if !pdweffect.is_null() {
            // SAFETY: Caller provides valid `pdweffect` pointer.
            unsafe { *pdweffect = DROPEFFECT_NONE };
        }
        Ok(())
    }

    fn DragLeave(&self) -> windows_core::Result<()> {
        if let Some(host_rc) = self.host()
            && let Ok(mut host) = host_rc.try_borrow_mut()
        {
            if let Ok(mut app) = host.app.try_borrow_mut() {
                app.on_drag_leave(Some(&host.factories));
            }
            render_and_present(&mut host);
        }
        Ok(())
    }

    fn Drop(
        &self,
        pdataobj: Ref<'_, IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows_core::Result<()> {
        let Some(host_rc) = self.host() else {
            if !pdweffect.is_null() {
                // SAFETY: Caller provides valid `pdweffect` pointer.
                unsafe { *pdweffect = DROPEFFECT_NONE };
            }
            return Ok(());
        };
        let Ok(mut host) = host_rc.try_borrow_mut() else {
            if !pdweffect.is_null() {
                // SAFETY: Caller provides valid `pdweffect` pointer.
                unsafe { *pdweffect = DROPEFFECT_NONE };
            }
            return Ok(());
        };
        let paths = pdataobj
            .as_ref()
            .and_then(extract_hdrop_paths)
            .unwrap_or_default();
        if !paths.is_empty() {
            if !pdweffect.is_null() {
                // SAFETY: Caller provides valid `pdweffect` pointer.
                unsafe { *pdweffect = DROPEFFECT_COPY };
            }
            let dip = self.client_dip(&host, pt);
            let entries = NotchApp::prepare_shelf_entries(&paths, Some(&host.factories));
            if let Ok(mut app) = host.app.try_borrow_mut() {
                app.on_drag_drop_entries(entries, Some(dip), Some(&host.factories));
            }
            render_and_present(&mut host);
        } else {
            if !pdweffect.is_null() {
                // SAFETY: Caller provides valid `pdweffect` pointer.
                unsafe { *pdweffect = DROPEFFECT_NONE };
            }
            if let Ok(mut app) = host.app.try_borrow_mut() {
                app.on_drag_leave(Some(&host.factories));
            }
            render_and_present(&mut host);
        }
        Ok(())
    }
}

fn hdrop_format() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

fn extract_hdrop_count(data_obj: &IDataObject) -> Option<usize> {
    let fmt = hdrop_format();
    // SAFETY: Querying whether `IDataObject` offers `CF_HDROP`.
    if unsafe { data_obj.QueryGetData(&fmt) }.is_err() {
        return None;
    }
    // SAFETY: Retrieving `CF_HDROP` storage medium to count dragged files.
    let mut medium = unsafe { data_obj.GetData(&fmt) }.ok()?;
    if medium.tymed != TYMED_HGLOBAL.0 as u32 {
        // SAFETY: Releasing unexpected `STGMEDIUM`.
        unsafe {
            ReleaseStgMedium(&raw mut medium);
        }
        return None;
    }
    // SAFETY: `medium.u.hGlobal` holds an `HDROP` handle for `TYMED_HGLOBAL`.
    let hdrop_ptr = unsafe { medium.u.hGlobal.0 };
    if hdrop_ptr.is_null() {
        // SAFETY: Releasing empty `STGMEDIUM`.
        unsafe {
            ReleaseStgMedium(&raw mut medium);
        }
        return None;
    }
    let hdrop = HDROP(hdrop_ptr);
    // SAFETY: Querying file count from `HDROP`.
    let count = unsafe { DragQueryFileW(hdrop, u32::MAX, None) } as usize;
    // SAFETY: Releasing `STGMEDIUM`.
    unsafe {
        ReleaseStgMedium(&raw mut medium);
    }
    Some(count)
}

fn extract_hdrop_paths(data_obj: &IDataObject) -> Option<Vec<String>> {
    let fmt = hdrop_format();
    // SAFETY: Retrieving `CF_HDROP` storage medium.
    let mut medium = unsafe { data_obj.GetData(&fmt) }.ok()?;
    if medium.tymed != TYMED_HGLOBAL.0 as u32 {
        // SAFETY: Releasing unexpected `STGMEDIUM`.
        unsafe {
            ReleaseStgMedium(&raw mut medium);
        }
        return None;
    }
    // SAFETY: `medium.u.hGlobal` holds an `HDROP` handle for `TYMED_HGLOBAL`.
    let hdrop_ptr = unsafe { medium.u.hGlobal.0 };
    if hdrop_ptr.is_null() {
        // SAFETY: Releasing empty `STGMEDIUM`.
        unsafe {
            ReleaseStgMedium(&raw mut medium);
        }
        return None;
    }
    let hdrop = HDROP(hdrop_ptr);
    // SAFETY: Querying file count from `HDROP`.
    let count = unsafe { DragQueryFileW(hdrop, u32::MAX, None) };
    let mut paths = Vec::with_capacity(count as usize);
    for i in 0..count {
        // SAFETY: Querying length of path `i`.
        let len = unsafe { DragQueryFileW(hdrop, i, None) };
        let mut buf = vec![0u16; len as usize + 1];
        // SAFETY: Reading path `i` into `buf`.
        unsafe {
            DragQueryFileW(hdrop, i, Some(&mut buf));
        }
        paths.push(String::from_utf16_lossy(&buf[..len as usize]));
    }
    // SAFETY: Releasing `STGMEDIUM`.
    unsafe {
        ReleaseStgMedium(&raw mut medium);
    }
    Some(paths)
}
