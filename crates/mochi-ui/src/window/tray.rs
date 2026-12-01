use std::cell::RefCell;
use std::rc::Rc;

use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::Shell::{
    DragAcceptFiles, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, HICON, MF_CHECKED,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_TOPALIGN, TrackPopupMenu,
};
use windows_core::PCWSTR;

use mochi_winrt::native::{set_capture_exclusion, to_wide};
use mochi_winrt::strings::fmt1;

use super::{
    CMD_DEMO, CMD_HIDE, CMD_INSTALL_UPDATE, CMD_OPEN, CMD_QUIT, CMD_SETTINGS, CMD_UPDATES,
    HOTKEY_JUMP, HOTKEY_MIC, HOTKEY_TOGGLE, WM_TRAY, WindowHost,
};

pub(super) fn update_hotkeys(host: &mut WindowHost) {
    let Ok((hk, jhk, mhk)) = host.app.try_borrow().map(|app| {
        let s = &app.store.data.settings;
        (
            s.hotkey_enabled,
            s.jump_hotkey_enabled,
            s.mic_hotkey_enabled,
        )
    }) else {
        return;
    };
    let mods = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
    if hk != host.hotkey_reg {
        // SAFETY: Registering/unregistering Ctrl+Alt+Y.
        unsafe {
            if hk {
                host.hotkey_reg =
                    RegisterHotKey(Some(host.hwnd), HOTKEY_TOGGLE, mods, b'Y' as u32).is_ok();
            } else {
                let _ = UnregisterHotKey(Some(host.hwnd), HOTKEY_TOGGLE);
                host.hotkey_reg = false;
            }
        }
    }
    if jhk != host.jump_reg {
        // SAFETY: Registering/unregistering Ctrl+Alt+J.
        unsafe {
            if jhk {
                host.jump_reg =
                    RegisterHotKey(Some(host.hwnd), HOTKEY_JUMP, mods, b'J' as u32).is_ok();
            } else {
                let _ = UnregisterHotKey(Some(host.hwnd), HOTKEY_JUMP);
                host.jump_reg = false;
            }
        }
    }
    if mhk != host.mic_reg {
        // SAFETY: Registering/unregistering Ctrl+Alt+M.
        unsafe {
            if mhk {
                host.mic_reg =
                    RegisterHotKey(Some(host.hwnd), HOTKEY_MIC, mods, b'M' as u32).is_ok();
            } else {
                let _ = UnregisterHotKey(Some(host.hwnd), HOTKEY_MIC);
                host.mic_reg = false;
            }
        }
    }
    if !host.drop_registered {
        // SAFETY: Fallback file drop when OLE RegisterDragDrop is unavailable.
        unsafe {
            DragAcceptFiles(host.hwnd, true);
        }
    }
}

pub(super) fn apply_capture_exclusion(host: &mut WindowHost) {
    let Ok(exclude) = host
        .app
        .try_borrow()
        .map(|app| app.store.data.settings.hide_from_capture && !app.capturable)
    else {
        return;
    };
    if host.excluded_capture != Some(exclude) && set_capture_exclusion(host.hwnd, exclude) {
        host.excluded_capture = Some(exclude);
    }
}

pub(super) fn add_tray_icon(host: &mut WindowHost) {
    if host.tray_added {
        return;
    }
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: host.hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: host.tray_icon,
        ..Default::default()
    };
    let tip = to_wide("Mochi");
    let n = tip.len().min(nid.szTip.len());
    nid.szTip[..n].copy_from_slice(&tip[..n]);
    // SAFETY: Adding tray icon via Shell_NotifyIconW.
    if unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool() {
        host.tray_added = true;
    }
}

pub(super) fn remove_tray_icon(host: &mut WindowHost) {
    if host.tray_added {
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: host.hwnd,
            uID: 1,
            ..Default::default()
        };
        // SAFETY: Removing tray icon.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
        host.tray_added = false;
    }
    if !host.tray_icon.is_invalid() {
        // SAFETY: Destroying loaded tray icon.
        unsafe {
            let _ = DestroyIcon(host.tray_icon);
        }
        host.tray_icon = HICON::default();
    }
}

pub(super) fn show_tray_menu(host_rc: &Rc<RefCell<WindowHost>>) {
    let Some((hwnd, s, hidden, demo_on, update_avail, disp_y)) =
        host_rc.try_borrow().ok().and_then(|host| {
            host.app.try_borrow().ok().map(|app| {
                (
                    host.hwnd,
                    app.lang.strings(),
                    app.hidden_by_user,
                    app.simulated_idle_secs.is_some() || app.force_ambient,
                    app.update_available.clone(),
                    host.cached_disp.y,
                )
            })
        })
    else {
        return;
    };
    // SAFETY: Creating and showing Win32 popup menu at cursor position without holding any borrow.
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_OPEN,
            PCWSTR(to_wide(s.tray_open).as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING | if hidden { MF_CHECKED } else { MF_UNCHECKED },
            CMD_HIDE,
            PCWSTR(to_wide(s.tray_hide).as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_SETTINGS,
            PCWSTR(to_wide(s.tray_settings).as_ptr()),
        );
        if let Some(ref ver) = update_avail {
            let lbl = fmt1(s.tray_update_now, ver);
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_INSTALL_UPDATE,
                PCWSTR(to_wide(&lbl).as_ptr()),
            );
        }
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_UPDATES,
            PCWSTR(to_wide(s.tray_check_updates).as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING | if demo_on { MF_CHECKED } else { MF_UNCHECKED },
            CMD_DEMO,
            PCWSTR(to_wide(s.tray_demo).as_ptr()),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_QUIT,
            PCWSTR(to_wide(s.tray_quit).as_ptr()),
        );
        let mut pt = POINT::default();
        let _ = GetCursorPos(&raw mut pt);
        let _ = SetForegroundWindow(hwnd);
        let valign = if pt.y < disp_y + 200 {
            TPM_TOPALIGN
        } else {
            TPM_BOTTOMALIGN
        };
        let _ = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | valign,
            pt.x,
            pt.y,
            Some(0),
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
    }
}
