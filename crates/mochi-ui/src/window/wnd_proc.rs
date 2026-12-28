use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::DataExchange::RemoveClipboardFormatListener;
use windows::Win32::System::Ole::RevokeDragDrop;
use windows::Win32::UI::Input::KeyboardAndMouse::UnregisterHotKey;
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetWindowLongPtrW, HTCLIENT, HTTRANSPARENT,
    KillTimer, MA_NOACTIVATE, PostQuitMessage, SetWindowLongPtrW, WA_INACTIVE, WM_ACTIVATE,
    WM_CHAR, WM_CLIPBOARDUPDATE, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_DROPFILES, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCALCSIZE, WM_NCCREATE, WM_NCDESTROY, WM_NCHITTEST,
    WM_RBUTTONUP, WM_SHOWWINDOW, WM_TIMER, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING,
    WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};

use mochi_winrt::clipboard::read_clipboard_payload;
use mochi_winrt::watchers::unregister_session_notifications;

use crate::state::{EXPANDED_WIDE, HoverTarget};

use super::click::{exit_keyboard_mode, open_settings_detached, open_settings_params};
use super::input::{
    handle_wm_char, handle_wm_dropfiles, handle_wm_keydown, handle_wm_lbuttondown,
    handle_wm_lbuttonup, handle_wm_mouseleave, handle_wm_mousemove, handle_wm_mousewheel,
    handle_wm_timer,
};
use super::present::{
    cursor_in_live_notch_bounds, hit_target_at, hit_target_for_click, hits_current,
    is_ole_drag_active, refresh_display_cache, render_and_present, schedule_click_through_sync,
    sync_click_through, update_main_timer,
};
use super::services::{drain_bg_events, spawn_update_check, spawn_update_install};
use super::tray::{apply_capture_exclusion, remove_tray_icon, show_tray_menu, update_hotkeys};
use super::{
    CMD_DEMO, CMD_HIDE, CMD_INSTALL_UPDATE, CMD_OPEN, CMD_QUIT, CMD_SETTINGS, CMD_UPDATES,
    HOTKEY_JUMP, HOTKEY_MIC, HOTKEY_TOGGLE, TIMER_HOVER_WATCH, TIMER_MAIN, WM_MOUSELEAVE,
    WM_SYNC_CLICK_THROUGH, WM_TRAY, WM_WAKE, WindowHost,
};

pub(super) fn attach_host_userdata(hwnd: HWND, host_rc: &Rc<RefCell<WindowHost>>) {
    let host_ptr: *const RefCell<WindowHost> = Rc::into_raw(Rc::clone(host_rc));
    // SAFETY: Storing `Rc<RefCell<WindowHost>>` pointer in GWLP_USERDATA; reclaimed in `WM_NCDESTROY`.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, host_ptr as isize);
    }
}

pub(super) fn get_host_rc(hwnd: HWND) -> Option<Rc<RefCell<WindowHost>>> {
    // SAFETY: `GWLP_USERDATA` holds a valid `Rc<RefCell<WindowHost>>` pointer until `WM_NCDESTROY`.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const RefCell<WindowHost>;
    if ptr.is_null() {
        None
    } else {
        // SAFETY: `ptr` remains valid until `WM_NCDESTROY`.
        Some(unsafe { clone_host_rc(ptr) })
    }
}

/// # Safety
/// `ptr` must be a live pointer produced by `Rc::into_raw` that has not yet been reclaimed.
unsafe fn clone_host_rc(ptr: *const RefCell<WindowHost>) -> Rc<RefCell<WindowHost>> {
    // SAFETY: Caller guarantees `ptr` is a valid `Rc` allocation until `WM_NCDESTROY`.
    unsafe {
        Rc::increment_strong_count(ptr);
        Rc::from_raw(ptr)
    }
}

// SAFETY: Standard Win32 window procedure for the notch overlay window.
pub(super) unsafe extern "system" fn notch_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if matches!(
        msg,
        WM_NCCREATE | WM_NCCALCSIZE | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_SHOWWINDOW
    ) {
        // SAFETY: Default handling for non-client/window-pos/show messages avoids re-entrant `WindowHost` borrow conflicts.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    // SAFETY: Retrieving `Rc<RefCell<WindowHost>>` pointer from GWLP_USERDATA.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const RefCell<WindowHost>;
    if ptr.is_null() {
        // SAFETY: Default window proc.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    if msg == WM_NCDESTROY {
        // SAFETY: Reclaiming the window's owning `Rc` reference on final teardown.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Rc::from_raw(ptr));
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
    }
    // SAFETY: `ptr` remains valid until `WM_NCDESTROY`.
    let host_rc = unsafe { clone_host_rc(ptr) };

    match msg {
        WM_NCHITTEST => {
            let Ok(mut host) = host_rc.try_borrow_mut() else {
                return LRESULT(HTTRANSPARENT as isize);
            };
            let mut pt = POINT {
                x: ((lparam.0 & 0xFFFF) as i16) as i32,
                y: (((lparam.0 >> 16) & 0xFFFF) as i16) as i32,
            };
            // SAFETY: Converting screen coordinates to client coordinates for hit testing.
            unsafe {
                let _ = ScreenToClient(hwnd, &raw mut pt);
            }
            let scale = host.last_scale.max(0.5) as f32;
            let x = pt.x as f32 / scale;
            let y = pt.y as f32 / scale;
            let Ok((seeking, drop_hinting, win_w, notch_w, notch_h, was_approaching)) =
                host.app.try_borrow().map(|app| {
                    (
                        app.is_dragging_slider(),
                        app.drop_hinting,
                        app.window_w as f32,
                        app.width.value.max(120.0) as f32,
                        app.height.value.max(30.0) as f32,
                        app.drag_approaching,
                    )
                })
            else {
                return if hit_target_at(&host, x, y) == HoverTarget::None {
                    schedule_click_through_sync(&mut host);
                    LRESULT(HTTRANSPARENT as isize)
                } else {
                    LRESULT(HTCLIENT as isize)
                };
            };
            if seeking {
                return LRESULT(HTCLIENT as isize);
            }
            if drop_hinting {
                let cx = win_w * 0.5;
                let in_target =
                    (x - cx).abs() <= 380.0 && (0.0..=EXPANDED_WIDE.1 as f32).contains(&y);
                return if in_target || hit_target_at(&host, x, y) != HoverTarget::None {
                    LRESULT(HTCLIENT as isize)
                } else {
                    schedule_click_through_sync(&mut host);
                    LRESULT(HTTRANSPARENT as isize)
                };
            }
            if is_ole_drag_active() {
                let cx = win_w * 0.5;
                let catch_half_w = notch_w * 0.5 + 36.0;
                let catch_h = notch_h + 44.0;
                if (x - cx).abs() <= catch_half_w && (0.0..=catch_h).contains(&y) {
                    return LRESULT(HTCLIENT as isize);
                }
                if (x - cx).abs() <= 280.0 && (0.0..=120.0).contains(&y) {
                    let dx = ((x - cx).abs() - catch_half_w).max(0.0);
                    let dy = (y - catch_h).max(0.0);
                    let dist = (dx * dx + dy * dy).sqrt();
                    let proximity = (1.0 - f64::from(dist) / 140.0).clamp(0.18, 1.0);
                    if let Ok(mut app) = host.app.try_borrow_mut() {
                        app.on_drag_approach(
                            (f64::from(x), f64::from(y)),
                            proximity,
                            Some(&host.factories),
                        );
                    }
                    schedule_click_through_sync(&mut host);
                    return LRESULT(HTTRANSPARENT as isize);
                }
                if was_approaching && let Ok(mut app) = host.app.try_borrow_mut() {
                    app.clear_drag_approach(Some(&host.factories));
                }
                schedule_click_through_sync(&mut host);
                return LRESULT(HTTRANSPARENT as isize);
            }
            if was_approaching && let Ok(mut app) = host.app.try_borrow_mut() {
                app.clear_drag_approach(Some(&host.factories));
            }
            let capture = hit_target_at(&host, x, y) != HoverTarget::None
                || (!hits_current(&host)
                    && cursor_in_live_notch_bounds(x, y, win_w, notch_w, notch_h));
            if !capture {
                schedule_click_through_sync(&mut host);
                LRESULT(HTTRANSPARENT as isize)
            } else {
                LRESULT(HTCLIENT as isize)
            }
        }
        WM_SYNC_CLICK_THROUGH => {
            if let Ok(mut host) = host_rc.try_borrow_mut() {
                host.sync_pending = false;
                sync_click_through(&mut host);
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE
                && let Ok(mut host) = host_rc.try_borrow_mut()
            {
                let dirty = if let Ok(mut app) = host.app.try_borrow_mut() {
                    if app.keyboard_mode || app.task_input_focused || app.agent_prompt_focused {
                        app.task_input_focused = false;
                        app.agent_prompt_focused = false;
                        let _ = exit_keyboard_mode(hwnd, &mut app, false);
                        app.dirty = true;
                    }
                    app.dirty
                } else {
                    false
                };
                if dirty {
                    render_and_present(&mut host);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => {
            let kb = host_rc
                .try_borrow()
                .ok()
                .and_then(|h| h.app.try_borrow().ok().map(|a| a.keyboard_mode))
                .unwrap_or(false);
            if kb {
                // SAFETY: Default activation when typing in Tasks input.
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            } else {
                LRESULT(MA_NOACTIVATE as isize)
            }
        }
        WM_WAKE => {
            let should_exit = {
                let Ok(mut host) = host_rc.try_borrow_mut() else {
                    return LRESULT(0);
                };
                if let Some(ref mut pb) = host.perf_bench {
                    pb.wakes += 1;
                }
                let mut exit = drain_bg_events(&mut host);
                exit |= host.app.try_borrow().is_ok_and(|a| a.update_pending_exit);
                if !exit {
                    let mon_changed = host
                        .app
                        .try_borrow()
                        .is_ok_and(|a| a.store.data.settings.monitor != host.last_monitor_setting);
                    if mon_changed {
                        refresh_display_cache(&mut host);
                    }
                    if let Ok(app) = host.app.try_borrow() {
                        app.sync_online_config();
                    }
                    update_hotkeys(&mut host);
                    apply_capture_exclusion(&mut host);
                    render_and_present(&mut host);
                    update_main_timer(&mut host);
                }
                exit
            };
            if should_exit {
                // SAFETY: Closing main window cleanly without holding any borrow.
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            if let Ok(mut host) = host_rc.try_borrow_mut() {
                refresh_display_cache(&mut host);
                render_and_present(&mut host);
            }
            LRESULT(0)
        }
        WM_WTSSESSION_CHANGE => {
            let code = wparam.0 as u32;
            if (code == WTS_SESSION_LOCK || code == WTS_SESSION_UNLOCK)
                && let Ok(mut host) = host_rc.try_borrow_mut()
            {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.session_locked = code == WTS_SESSION_LOCK;
                    app.sync_sysinfo_active();
                    app.dirty = true;
                }
                render_and_present(&mut host);
                update_main_timer(&mut host);
            }
            LRESULT(0)
        }
        WM_TIMER => handle_wm_timer(&host_rc, hwnd, wparam),
        WM_HOTKEY => {
            let Ok(mut host) = host_rc.try_borrow_mut() else {
                return LRESULT(0);
            };
            let id = wparam.0 as i32;
            match id {
                HOTKEY_JUMP => {
                    if let Ok(mut app) = host.app.try_borrow_mut() {
                        app.session_locked = false;
                        app.on_jump_hotkey(Some(&host.factories));
                    }
                }
                HOTKEY_MIC => {
                    if let Ok(app) = host.app.try_borrow()
                        && let Some(ref audio) = app.audio_service
                    {
                        audio.toggle_mic_mute();
                    }
                }
                HOTKEY_TOGGLE => {
                    if let Ok(mut app) = host.app.try_borrow_mut() {
                        app.session_locked = false;
                        if app.hidden_by_user {
                            app.hidden_by_user = false;
                        }
                        if app.is_visible() {
                            let next = !app.expanded;
                            app.hover_deadline = None;
                            app.pinned_until = if next {
                                Some(Instant::now() + Duration::from_secs(10))
                            } else {
                                None
                            };
                            app.set_expanded(next, Some(&host.factories));
                        }
                    }
                }
                _ => {}
            }
            render_and_present(&mut host);
            LRESULT(0)
        }
        WM_MOUSEMOVE => handle_wm_mousemove(&host_rc, hwnd, lparam),
        WM_MOUSELEAVE => handle_wm_mouseleave(&host_rc),
        WM_LBUTTONDOWN => handle_wm_lbuttondown(&host_rc, lparam),
        WM_LBUTTONUP => handle_wm_lbuttonup(&host_rc, hwnd, lparam),
        WM_MOUSEWHEEL => handle_wm_mousewheel(&host_rc, wparam),
        WM_CHAR => handle_wm_char(&host_rc, hwnd, wparam),
        WM_KEYDOWN => handle_wm_keydown(&host_rc, hwnd, wparam),
        WM_RBUTTONUP => {
            let show_menu = host_rc.try_borrow().is_ok_and(|host| {
                let scale = host.last_scale.max(0.5) as f32;
                let x = ((lparam.0 & 0xFFFF) as i16) as f32 / scale;
                let y = (((lparam.0 >> 16) & 0xFFFF) as i16) as f32 / scale;
                hit_target_for_click(&host, x, y) != HoverTarget::None
            });
            if show_menu {
                show_tray_menu(&host_rc);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            // SAFETY: Destroying notch window on close request without holding any borrow.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DROPFILES => handle_wm_dropfiles(&host_rc, wparam),
        WM_TRAY => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            if ev == WM_RBUTTONUP {
                show_tray_menu(&host_rc);
            } else if ev == windows::Win32::UI::WindowsAndMessaging::WM_LBUTTONDBLCLK {
                let params = host_rc
                    .try_borrow_mut()
                    .ok()
                    .and_then(|mut host| open_settings_params(&mut host));
                if let Some((app_c, fac_c, hwnd_raw)) = params {
                    open_settings_detached(app_c, fac_c, hwnd_raw);
                }
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xFFFF;
            if cmd == CMD_QUIT {
                // SAFETY: Destroying main window to quit without holding any borrow.
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return LRESULT(0);
            }
            let settings_params = {
                let Ok(mut host) = host_rc.try_borrow_mut() else {
                    return LRESULT(0);
                };
                let mut params = None;
                match cmd {
                    CMD_OPEN => {
                        if let Ok(mut app) = host.app.try_borrow_mut() {
                            app.session_locked = false;
                            app.hidden_by_user = false;
                            app.pinned_until = Some(Instant::now() + Duration::from_secs(10));
                            app.set_expanded(true, Some(&host.factories));
                        }
                    }
                    CMD_HIDE => {
                        if let Ok(mut app) = host.app.try_borrow_mut() {
                            app.hidden_by_user = !app.hidden_by_user;
                            app.pinned_until = None;
                            if app.hidden_by_user {
                                app.set_expanded(false, Some(&host.factories));
                                app.interrupt_hud();
                            }
                        }
                    }
                    CMD_SETTINGS => params = open_settings_params(&mut host),
                    CMD_UPDATES => {
                        if let Ok(mut app) = host.app.try_borrow_mut() {
                            spawn_update_check(&host.bg_tx, host.hwnd, &mut app, true);
                        }
                    }
                    CMD_INSTALL_UPDATE => {
                        if let Ok(mut app) = host.app.try_borrow_mut() {
                            spawn_update_install(
                                &host.bg_tx,
                                host.hwnd,
                                &mut app,
                                Some(&host.factories),
                                true,
                            );
                        }
                    }
                    CMD_DEMO => {
                        if let Ok(mut app) = host.app.try_borrow_mut() {
                            if app.simulated_idle_secs.is_some() || app.force_ambient {
                                app.simulated_idle_secs = None;
                                app.force_ambient = false;
                                app.presence_state = 0;
                            } else {
                                app.set_expanded(false, Some(&host.factories));
                                let idle_secs = (f64::from(
                                    app.store.data.settings.companion_idle_minutes.max(1),
                                ) * 60.0)
                                    .max(180.0);
                                app.simulated_idle_secs = Some(idle_secs);
                                app.presence_state = 1;
                            }
                            app.update_companion();
                            app.update_targets(Some(&host.factories));
                        }
                    }
                    _ => {}
                }
                render_and_present(&mut host);
                params
            };
            if let Some((app_c, fac_c, hwnd_raw)) = settings_params {
                open_settings_detached(app_c, fac_c, hwnd_raw);
            }
            LRESULT(0)
        }
        WM_CLIPBOARDUPDATE => {
            if let Some((seq, payload)) = read_clipboard_payload()
                && let Ok(mut host) = host_rc.try_borrow_mut()
            {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.capture_clipboard_payload(seq, payload, Some(&host.factories));
                }
                render_and_present(&mut host);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            if let Ok(mut host) = host_rc.try_borrow_mut() {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.stop_flag.store(true, Ordering::Relaxed);
                    app.online_sync.1.notify_all();
                    app.media_service = None;
                    app.audio_service = None;
                    app.action_service = None;
                    app.sysinfo_service = None;
                    if app.bench.is_none() {
                        app.store.save_sync();
                    }
                }
                host._watchers.clear();
                host._pipe = None;
                remove_tray_icon(&mut host);
                // SAFETY: Revoking OLE drop target, clipboard listener, session notifications, killing timers, and unregistering hotkeys.
                unsafe {
                    if host.session_notif_reg {
                        unregister_session_notifications(hwnd);
                        host.session_notif_reg = false;
                    }
                    if host.clipboard_listening {
                        let _ = RemoveClipboardFormatListener(hwnd);
                        host.clipboard_listening = false;
                    }
                    if host.drop_registered {
                        let _ = RevokeDragDrop(hwnd);
                        host.drop_registered = false;
                    }
                    let _ = KillTimer(Some(hwnd), TIMER_MAIN);
                    let _ = KillTimer(Some(hwnd), TIMER_HOVER_WATCH);
                    if host.hotkey_reg {
                        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_TOGGLE);
                    }
                    if host.jump_reg {
                        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_JUMP);
                    }
                    if host.mic_reg {
                        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_MIC);
                    }
                }
            }
            // SAFETY: Posting quit message on main window destruction.
            unsafe {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
