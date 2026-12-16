use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::Shell::{DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;

use mochi_winrt::native::{
    VsCodeChatAction, get_cursor_pos, keep_topmost, trigger_vscode_chat_action, trim_working_set,
};
use mochi_winrt::watchers::{detect_fullscreen, is_session_locked};

use crate::state::{ActionSlider, HoverTarget, NotchApp, NotchPage};

use super::click::{
    KeyboardFocusOp, apply_keyboard_focus, exit_keyboard_mode, handle_click, open_settings_detached,
};
use super::present::{
    hit_target_at, host_cursor_pos, is_mouse_button_down, render_and_present, sync_click_through,
    sync_drag_approach, update_hover_watch_timer, update_main_timer,
};
use super::services::{spawn_pray_search, spawn_weather_search};
use super::{TIMER_HOVER_WATCH, WindowHost};

pub(super) fn handle_wm_timer(
    host_rc: &Rc<RefCell<WindowHost>>,
    hwnd: HWND,
    wparam: WPARAM,
) -> LRESULT {
    let Ok(mut host) = host_rc.try_borrow_mut() else {
        return LRESULT(0);
    };
    if wparam.0 == TIMER_HOVER_WATCH {
        if let Some(ref mut pb) = host.perf_bench {
            pb.timer_hover += 1;
        }
        let cursor = host_cursor_pos(&host);
        let btn_down = is_mouse_button_down();
        if cursor == host.last_hover_cursor && btn_down == host.last_hover_btn_down {
            let near = host.last_hover_near;
            update_hover_watch_timer(&mut host, near, false);
            return LRESULT(0);
        }
        host.last_hover_cursor = cursor;
        host.last_hover_btn_down = btn_down;
        sync_click_through(&mut host);
        if let Ok(mut app) = host.app.try_borrow_mut()
            && !app.needs_continuous_frames()
            && (app.expanded || host.last_hover_near)
        {
            let cursor_px = cursor.map(|(x, y)| (f64::from(x), f64::from(y)));
            app.poll_idle_gaze(cursor_px);
        }
        return LRESULT(0);
    }
    if let Some(ref mut pb) = host.perf_bench {
        pb.timer_main += 1;
    }
    sync_drag_approach(&mut host);
    let raw_cursor = host_cursor_pos(&host);
    let disp_rect = (
        host.cached_disp.x,
        host.cached_disp.y,
        host.cached_disp.width,
        host.cached_disp.height,
    );
    let Ok(mut app) = host.app.try_borrow_mut() else {
        return LRESULT(0);
    };
    if app.session_locked && !is_session_locked() {
        app.session_locked = false;
        app.sync_sysinfo_active();
        app.dirty = true;
    }
    let fs = if app.bench.is_some() {
        false
    } else {
        detect_fullscreen(hwnd, disp_rect)
    };
    if fs != app.fullscreen_app {
        app.fullscreen_app = fs;
        app.dirty = true;
        if fs && app.store.data.settings.hide_in_fullscreen {
            app.set_expanded(false, Some(&host.factories));
            app.interrupt_hud();
        }
        app.sync_sysinfo_active();
    }
    if !fs && app.is_visible() {
        keep_topmost(hwnd);
    }
    app.poll_periodic(Some(&host.factories));
    app.update_clock(Some(&host.factories));
    let continuous = app.needs_continuous_frames();
    if !continuous {
        let gaze_cursor = raw_cursor
            .filter(|&p| app.expanded || app.is_cursor_near_notch(p))
            .map(|(x, y)| (f64::from(x), f64::from(y)));
        app.poll_idle_gaze(gaze_cursor);
    }
    if app.expanded
        && app.page == NotchPage::Media
        && app.media_state.as_ref().is_some_and(|m| m.is_playing)
    {
        app.dirty = true;
    }
    let dirty = app.dirty;
    drop(app);
    if dirty && !continuous {
        render_and_present(&mut host);
    } else if !dirty {
        let btn_down = is_mouse_button_down();
        if raw_cursor != host.last_hover_cursor || btn_down != host.last_hover_btn_down {
            host.last_hover_cursor = raw_cursor;
            host.last_hover_btn_down = btn_down;
            sync_click_through(&mut host);
        }
    }
    update_main_timer(&mut host);
    if !host.startup_trimmed && host.last_trim_at.elapsed() >= Duration::from_secs(5) {
        host.startup_trimmed = true;
        host.last_trim_at = Instant::now();
        trim_working_set();
    }
    LRESULT(0)
}

pub(super) fn handle_wm_mousemove(
    host_rc: &Rc<RefCell<WindowHost>>,
    hwnd: HWND,
    lparam: LPARAM,
) -> LRESULT {
    let Ok(mut host) = host_rc.try_borrow_mut() else {
        return LRESULT(0);
    };
    if !host.tracking_mouse {
        let mut tme = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        // SAFETY: `tme` has `cbSize` initialized.
        unsafe {
            let _ = TrackMouseEvent(&raw mut tme);
        }
        host.tracking_mouse = true;
    }
    let scale = host.last_scale.max(0.5) as f32;
    let x = ((lparam.0 & 0xFFFF) as i16) as f32 / scale;
    let y = (((lparam.0 >> 16) & 0xFFFF) as i16) as f32 / scale;
    // Read the hit before borrowing `app` mutably: `hit_target_at` tries a
    // shared borrow internally, which always fails under the mutable one and
    // would report HoverTarget::None for every mouse move.
    let map_usable = super::present::hits_current(&host);
    let hover_target = if map_usable {
        host.hits.hit_test(x, y)
    } else {
        HoverTarget::None
    };
    let Ok(mut app) = host.app.try_borrow_mut() else {
        return LRESULT(0);
    };
    app.cursor_dip = (f64::from(x), f64::from(y));
    if !app.needs_continuous_frames() {
        let cursor_px = get_cursor_pos().map(|(cx, cy)| (f64::from(cx), f64::from(cy)));
        app.poll_idle_gaze(cursor_px);
    }
    if app.seeking
        && let Some(pr) = host.hits.progress_rect
    {
        app.seek_fraction = f64::from(((x - pr.x) / pr.w.max(1.0)).clamp(0.0, 1.0));
        app.dirty = true;
    } else if let Some(slider) = app.action_slider_drag {
        match slider {
            ActionSlider::Volume => {
                if let Some(vr) = host.hits.action_vol_rect {
                    let frac = f64::from(((x - vr.x) / vr.w.max(1.0)).clamp(0.0, 1.0));
                    app.set_action_volume_fraction(frac);
                }
            }
            ActionSlider::Brightness => {
                if let Some(br) = host.hits.action_bright_rect {
                    let frac = f64::from(((x - br.x) / br.w.max(1.0)).clamp(0.0, 1.0));
                    app.set_action_brightness_fraction(frac);
                }
            }
        }
    } else {
        let prev = app.hover;
        match crate::state::HoverTransition::from(
            app.expanded,
            prev,
            hover_target,
            false,
            map_usable,
        ) {
            crate::state::HoverTransition::Hold => {}
            crate::state::HoverTransition::EnterCollapsed => {
                app.hover = hover_target;
                if hover_target == HoverTarget::Bubble {
                    if app.pending_expand {
                        app.hover_deadline = None;
                        app.pending_expand = false;
                    }
                } else {
                    app.pinned_until = None;
                    app.pending_expand = true;
                    app.hover_from = get_cursor_pos().unwrap_or((0, 0));
                    app.hover_deadline = Some(
                        Instant::now()
                            + Duration::from_millis(
                                app.store.data.settings.hover_delay_ms.max(0) as u64
                            ),
                    );
                }
            }
            crate::state::HoverTransition::HoverInside => {
                app.hover = hover_target;
                app.hover_deadline = None;
                app.pending_expand = false;
            }
            crate::state::HoverTransition::LeaveExpanded => {
                app.hover = HoverTarget::None;
                app.peeking = false;
                if !app.is_dragging_slider()
                    && app.task_input.is_empty()
                    && !app.agent_prompt_focused
                    && app.agent_prompt_input.is_empty()
                {
                    app.pending_expand = false;
                    app.hover_deadline = Some(Instant::now() + Duration::from_millis(350));
                }
            }
        }
        if app.hover != prev {
            app.dirty = true;
        }
    }
    let continuous = app.needs_continuous_frames();
    let dirty = app.dirty;
    drop(app);
    if dirty && !continuous {
        render_and_present(&mut host);
    }
    LRESULT(0)
}

pub(super) fn handle_wm_mouseleave(host_rc: &Rc<RefCell<WindowHost>>) -> LRESULT {
    let Ok(mut host) = host_rc.try_borrow_mut() else {
        return LRESULT(0);
    };
    host.tracking_mouse = false;
    let Ok(mut app) = host.app.try_borrow_mut() else {
        return LRESULT(0);
    };
    app.hover = HoverTarget::None;
    app.peeking = false;
    if app.expanded
        && !app.is_dragging_slider()
        && app.task_input.is_empty()
        && !app.agent_prompt_focused
        && app.agent_prompt_input.is_empty()
    {
        app.pending_expand = false;
        app.hover_deadline = Some(Instant::now() + Duration::from_millis(350));
    } else if !app.expanded {
        app.hover_deadline = None;
    }
    app.dirty = true;
    drop(app);
    render_and_present(&mut host);
    sync_click_through(&mut host);
    LRESULT(0)
}

pub(super) fn handle_wm_lbuttondown(host_rc: &Rc<RefCell<WindowHost>>, lparam: LPARAM) -> LRESULT {
    let Ok(mut host) = host_rc.try_borrow_mut() else {
        return LRESULT(0);
    };
    let scale = host.last_scale.max(0.5) as f32;
    let x = ((lparam.0 & 0xFFFF) as i16) as f32 / scale;
    let y = (((lparam.0 >> 16) & 0xFFFF) as i16) as f32 / scale;
    let target = hit_target_at(&host, x, y);
    let Ok(mut app) = host.app.try_borrow_mut() else {
        return LRESULT(0);
    };
    app.pressed = target;
    if target == HoverTarget::ProgressTrack
        && let Some(pr) = host.hits.progress_rect
    {
        app.seeking = true;
        app.seek_fraction = f64::from(((x - pr.x) / pr.w.max(1.0)).clamp(0.0, 1.0));
    } else if target == HoverTarget::ActionVolumeSlider
        && let Some(vr) = host.hits.action_vol_rect
    {
        app.action_slider_drag = Some(ActionSlider::Volume);
        let frac = f64::from(((x - vr.x) / vr.w.max(1.0)).clamp(0.0, 1.0));
        app.set_action_volume_fraction(frac);
    } else if target == HoverTarget::ActionBrightnessSlider
        && let Some(br) = host.hits.action_bright_rect
    {
        app.action_slider_drag = Some(ActionSlider::Brightness);
        let frac = f64::from(((x - br.x) / br.w.max(1.0)).clamp(0.0, 1.0));
        app.set_action_brightness_fraction(frac);
    }
    app.dirty = true;
    drop(app);
    render_and_present(&mut host);
    LRESULT(0)
}

pub(super) fn handle_wm_lbuttonup(
    host_rc: &Rc<RefCell<WindowHost>>,
    hwnd: HWND,
    lparam: LPARAM,
) -> LRESULT {
    let (focus_op, settings_params) = {
        let Ok(mut host) = host_rc.try_borrow_mut() else {
            return LRESULT(0);
        };
        let scale = host.last_scale.max(0.5) as f32;
        let x = ((lparam.0 & 0xFFFF) as i16) as f32 / scale;
        let y = (((lparam.0 >> 16) & 0xFFFF) as i16) as f32 / scale;
        let mut target = hit_target_at(&host, x, y);
        if target != HoverTarget::SettingsBtn
            && host
                .app
                .try_borrow()
                .is_ok_and(|a| a.pressed == HoverTarget::SettingsBtn)
            && host.hits.items.iter().any(|(r, t)| {
                *t == HoverTarget::SettingsBtn
                    && crate::d2d::RectF::new(r.x - 4.0, r.y - 4.0, r.w + 8.0, r.h + 8.0)
                        .contains(x, y)
            })
        {
            target = HoverTarget::SettingsBtn;
        }
        let (was_seeking, was_action_slider) = host
            .app
            .try_borrow()
            .map_or((false, None), |a| (a.seeking, a.action_slider_drag));
        let res = if was_seeking {
            if let Ok(mut app) = host.app.try_borrow_mut() {
                app.seeking = false;
                let frac = app.seek_fraction;
                if let Some(ref m) = app.media_state
                    && let Some(ref svc) = app.media_service
                {
                    svc.seek(m.duration_secs * frac);
                }
                app.pressed = HoverTarget::None;
                app.dirty = true;
            }
            (KeyboardFocusOp::None, None)
        } else if let Some(slider) = was_action_slider {
            if let Ok(mut app) = host.app.try_borrow_mut() {
                app.action_slider_drag = None;
                match slider {
                    ActionSlider::Volume => {
                        if let Some(vr) = host.hits.action_vol_rect {
                            let frac = f64::from(((x - vr.x) / vr.w.max(1.0)).clamp(0.0, 1.0));
                            app.set_action_volume_fraction(frac);
                        }
                    }
                    ActionSlider::Brightness => {
                        if let Some(br) = host.hits.action_bright_rect {
                            let frac = f64::from(((x - br.x) / br.w.max(1.0)).clamp(0.0, 1.0));
                            app.set_action_brightness_fraction(frac);
                        }
                    }
                }
                app.pressed = HoverTarget::None;
                app.dirty = true;
            }
            (KeyboardFocusOp::None, None)
        } else {
            handle_click(&mut host, target)
        };
        render_and_present(&mut host);
        res
    };
    apply_keyboard_focus(hwnd, focus_op);
    if let Some((app_c, fac_c, hwnd_raw)) = settings_params {
        open_settings_detached(app_c, fac_c, hwnd_raw);
    }
    LRESULT(0)
}

pub(super) fn handle_wm_mousewheel(host_rc: &Rc<RefCell<WindowHost>>, wparam: WPARAM) -> LRESULT {
    let Ok(mut host) = host_rc.try_borrow_mut() else {
        return LRESULT(0);
    };
    let delta = ((wparam.0 >> 16) as i16) as f64 / 120.0;
    let Ok(mut app) = host.app.try_borrow_mut() else {
        return LRESULT(0);
    };
    let cy = app.cursor_dip.1;
    if app.expanded && cy <= 42.0 {
        let step = if delta > 0.0 { -1 } else { 1 };
        app.step_page(step, Some(&host.factories));
        drop(app);
        render_and_present(&mut host);
        return LRESULT(0);
    }
    match app.page {
        NotchPage::Agenda => app.agenda_scroll = (app.agenda_scroll - delta * 36.0).max(0.0),
        NotchPage::Tasks => app.tasks_scroll = (app.tasks_scroll - delta * 36.0).max(0.0),
        NotchPage::Shelf => app.shelf_scroll = (app.shelf_scroll - delta * 48.0).max(0.0),
        NotchPage::Notifications => {
            app.notifications_scroll = (app.notifications_scroll - delta * 42.0).max(0.0);
        }
        NotchPage::Clipboard => {
            app.clipboard_scroll = (app.clipboard_scroll - delta * 40.0).max(0.0);
        }
        NotchPage::Focus if app.focus_picker_open => {
            app.focus_picker_scroll = (app.focus_picker_scroll - delta * 28.0).max(0.0);
        }
        _ => {}
    }
    app.dirty = true;
    drop(app);
    render_and_present(&mut host);
    LRESULT(0)
}

pub(super) fn handle_wm_char(
    host_rc: &Rc<RefCell<WindowHost>>,
    hwnd: HWND,
    wparam: WPARAM,
) -> LRESULT {
    let Ok(mut host) = host_rc.try_borrow_mut() else {
        return LRESULT(0);
    };
    let Ok(mut app) = host.app.try_borrow_mut() else {
        return LRESULT(0);
    };
    if app.task_input_focused {
        let ch = char::from_u32((wparam.0 & 0xFFFF) as u32);
        match ch {
            Some('\x08') => {
                app.task_input.pop();
            }
            Some('\r') => {
                let txt = std::mem::take(&mut app.task_input);
                app.add_task(&txt);
            }
            Some(c) if !c.is_control() && app.task_input.chars().count() < 200 => {
                app.task_input.push(c);
            }
            _ => {}
        }
        app.dirty = true;
        drop(app);
        render_and_present(&mut host);
    } else if app.agent_prompt_focused {
        let ch = char::from_u32((wparam.0 & 0xFFFF) as u32);
        match ch {
            Some('\x08') => {
                app.agent_prompt_input.pop();
            }
            Some('\r') => {
                let prompt = std::mem::take(&mut app.agent_prompt_input);
                app.agent_prompt_focused = false;
                let _ = exit_keyboard_mode(hwnd, &mut app, false);
                if !prompt.trim().is_empty() {
                    let win = app
                        .activities
                        .iter()
                        .find(|a| a.icon.eq_ignore_ascii_case("copilot"))
                        .and_then(|a| a.window);
                    trigger_vscode_chat_action(win, VsCodeChatAction::SendPrompt(prompt));
                }
            }
            Some(c) if !c.is_control() && app.agent_prompt_input.chars().count() < 400 => {
                app.agent_prompt_input.push(c);
            }
            _ => {}
        }
        app.dirty = true;
        drop(app);
        render_and_present(&mut host);
    } else if app.weather_search_focused {
        let ch = char::from_u32((wparam.0 & 0xFFFF) as u32);
        match ch {
            Some('\x08') => {
                app.weather_search_input.pop();
            }
            Some('\r') => {
                let q = app.weather_search_input.clone();
                if !q.trim().is_empty() {
                    spawn_weather_search(&host.bg_tx, hwnd, &mut app, q);
                }
            }
            Some(c) if !c.is_control() && app.weather_search_input.chars().count() < 80 => {
                app.weather_search_input.push(c);
            }
            _ => {}
        }
        app.dirty = true;
        drop(app);
        render_and_present(&mut host);
    } else if app.pray_search_focused {
        let ch = char::from_u32((wparam.0 & 0xFFFF) as u32);
        match ch {
            Some('\x08') => {
                app.pray_search_input.pop();
            }
            Some('\r') => {
                let q = app.pray_search_input.clone();
                if !q.trim().is_empty() {
                    spawn_pray_search(&host.bg_tx, hwnd, &mut app, q);
                }
            }
            Some(c) if !c.is_control() && app.pray_search_input.chars().count() < 80 => {
                app.pray_search_input.push(c);
            }
            _ => {}
        }
        app.dirty = true;
        drop(app);
        render_and_present(&mut host);
    }
    LRESULT(0)
}

pub(super) fn handle_wm_keydown(
    host_rc: &Rc<RefCell<WindowHost>>,
    hwnd: HWND,
    wparam: WPARAM,
) -> LRESULT {
    let (close_bench, focus_op) = {
        let Ok(mut host) = host_rc.try_borrow_mut() else {
            return LRESULT(0);
        };
        let mut close_bench = false;
        let mut focus_op = KeyboardFocusOp::None;
        if wparam.0 == 0x1B
            && let Ok(mut app) = host.app.try_borrow_mut()
        {
            if app.task_input_focused {
                app.task_input.clear();
                app.task_input_focused = false;
                focus_op = exit_keyboard_mode(hwnd, &mut app, true);
                app.dirty = true;
            } else if app.agent_prompt_focused {
                app.agent_prompt_input.clear();
                app.agent_prompt_focused = false;
                focus_op = exit_keyboard_mode(hwnd, &mut app, true);
                app.dirty = true;
            } else if app.weather_search_focused {
                app.weather_search_focused = false;
                focus_op = exit_keyboard_mode(hwnd, &mut app, true);
                app.dirty = true;
            } else if app.pray_search_focused {
                app.pray_search_focused = false;
                focus_op = exit_keyboard_mode(hwnd, &mut app, true);
                app.dirty = true;
            } else if app.bench.is_some() {
                close_bench = true;
            }
        }
        if !close_bench && host.app.try_borrow().is_ok_and(|a| a.dirty) {
            render_and_present(&mut host);
        }
        (close_bench, focus_op)
    };
    apply_keyboard_focus(hwnd, focus_op);
    if close_bench {
        // SAFETY: Closing bench window on Escape without holding any borrow.
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
    LRESULT(0)
}

pub(super) fn handle_wm_dropfiles(host_rc: &Rc<RefCell<WindowHost>>, wparam: WPARAM) -> LRESULT {
    let hdrop = HDROP(wparam.0 as *mut _);
    // SAFETY: Querying dropped file count.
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
    // SAFETY: Releasing HDROP.
    unsafe {
        DragFinish(hdrop);
    }
    if let Ok(mut host) = host_rc.try_borrow_mut() {
        let entries = NotchApp::prepare_shelf_entries(&paths, Some(&host.factories));
        if let Ok(mut app) = host.app.try_borrow_mut() {
            app.on_drag_drop_entries(entries, None, Some(&host.factories));
        }
        render_and_present(&mut host);
    }
    LRESULT(0)
}
