use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GWL_EXSTYLE, GetWindowLongPtrW, IsWindowVisible, KillTimer, PostMessageW, SW_HIDE,
    SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOREDRAW, SWP_NOSIZE,
    SWP_NOZORDER, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, WS_EX_LAYERED,
    WS_EX_TRANSPARENT,
};
use windows_core::PCWSTR;

use mochi_winrt::monitors::Monitors;
use mochi_winrt::native::{get_cursor_pos, to_wide, trim_working_set};

use crate::render::{HitMapOrigin, hits_are_usable, render_notch_into};
use crate::state::{EAR, EXPANDED_WIDE, HoverTarget};

use super::{TIMER_HOVER_WATCH, TIMER_MAIN, WM_SYNC_CLICK_THROUGH, WindowHost};

pub(super) fn refresh_display_cache(host: &mut WindowHost) {
    let Ok(mut app) = host.app.try_borrow_mut() else {
        return;
    };
    let mon = app.store.data.settings.monitor.clone();
    let disp = Monitors::resolve(mon.as_deref(), app.lang);
    let scale = Monitors::scale_at(disp.x + disp.width / 2, disp.y);
    app.display_dip_width = f64::from(disp.width) / scale.max(0.5);
    host.cached_disp = disp;
    host.cached_scale = scale;
    host.last_monitor_setting = mon;
}

pub(super) fn render_and_present(host: &mut WindowHost) {
    if host.rendering {
        return;
    }
    let Ok((win_w, win_h, visible, settled_compact)) = host.app.try_borrow().map(|app| {
        (
            app.window_w,
            app.window_h,
            app.is_visible(),
            !app.animating && !app.expanded,
        )
    }) else {
        return;
    };
    if !visible {
        if host.was_visible {
            host.was_visible = false;
            // SAFETY: Hiding notch window when fullscreen/locked/hidden.
            unsafe {
                let _ = ShowWindow(host.hwnd, SW_HIDE);
            }
            trim_working_set();
        }
        let _ = apply_click_through_from_cursor(host);
        return;
    }
    if !host.was_visible {
        host.was_visible = true;
        // SAFETY: Showing notch window without activating.
        unsafe {
            let _ = ShowWindow(host.hwnd, SW_SHOWNOACTIVATE);
        }
    }

    let disp = &host.cached_disp;
    let scale = host.cached_scale;
    let pw = (win_w * scale).round() as i32;
    let ph = (win_h * scale).round() as i32;
    let px = disp.x + (disp.width - pw) / 2;
    let py = disp.y;

    host.rendering = true;
    let render_start = host.perf_bench.as_ref().map(|_| Instant::now());
    host.last_pos = (px, py, pw, ph);
    host.last_scale = scale;
    host.surface.ensure_size(pw, ph, scale);
    if settled_compact {
        host.surface.shrink_to_fit(pw, ph);
    }
    if host.surface.begin_draw() {
        if let Ok(mut app) = host.app.try_borrow_mut() {
            app.window_screen_origin = (px, py);
            app.window_scale = scale;
            render_notch_into(&mut app, &host.factories, &mut host.surface, &mut host.hits);
            // Record the geometry this map was built at (DIP dimensions matching
            // `hits_are_usable`) so hit-testing outside the render path can tell
            // a live map from a stale one on both 100% and HiDPI displays.
            host.hits_origin = HitMapOrigin::from_window(px, py, win_w, win_h, scale);
            app.dirty = false;
        }
        if !host.surface.end_draw_and_present(host.hwnd, px, py)
            && let Ok(mut app) = host.app.try_borrow_mut()
        {
            // `EndDraw` or swapchain `Present` failed (or recovered from device lost),
            // so re-arm `dirty` to redraw on the next tick.
            app.dirty = true;
        }
        if let Some(ref mut pb) = host.perf_bench {
            pb.renders += 1;
            if let Some(t0) = render_start {
                pb.render_work_us = pb
                    .render_work_us
                    .saturating_add(t0.elapsed().as_micros() as u64);
            }
        }
    }
    host.rendering = false;
    let eval = apply_click_through_from_cursor(host);
    let _ = apply_hover_from_eval(host, eval);
}

pub(super) fn host_cursor_pos(host: &WindowHost) -> Option<(i32, i32)> {
    host.app
        .try_borrow()
        .ok()
        .and_then(|a| a.bench_cursor_px)
        .or_else(get_cursor_pos)
}

struct ClickThroughEval {
    entered: bool,
    target: HoverTarget,
    map_usable: bool,
    dip: Option<(f32, f32)>,
    in_drag_approach: bool,
    drag_proximity: f64,
    clear_drag_approach: bool,
}

fn cursor_dip(host: &WindowHost) -> Option<(f32, f32)> {
    let (sx, sy) = host_cursor_pos(host)?;
    let mut pt = POINT { x: sx, y: sy };
    // SAFETY: Converting screen cursor coordinates to client coordinates.
    unsafe {
        let _ = ScreenToClient(host.hwnd, &raw mut pt);
    }
    let scale = host.last_scale.max(0.5) as f32;
    Some((pt.x as f32 / scale, pt.y as f32 / scale))
}

fn set_click_through(host: &mut WindowHost, transparent: bool) {
    if host.click_through == transparent {
        return;
    }
    host.click_through = transparent;
    let hwnd = host.hwnd;
    // SAFETY: `hwnd` is a valid layered window owned by this UI thread; `WM_NCCALCSIZE`/`WM_WINDOWPOS*` bypass `&mut WindowHost`.
    unsafe {
        let cur = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next = if transparent {
            // `WS_EX_LAYERED` MUST accompany `WS_EX_TRANSPARENT` even on DirectComposition
            // (`WS_EX_NOREDIRECTIONBITMAP`) windows so Windows passes clicks across processes.
            cur | (WS_EX_LAYERED.0 as isize) | (WS_EX_TRANSPARENT.0 as isize)
        } else {
            cur & !(WS_EX_TRANSPARENT.0 as isize)
        };
        if next != cur {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE
                    | SWP_NOSIZE
                    | SWP_NOZORDER
                    | SWP_NOACTIVATE
                    | SWP_FRAMECHANGED
                    | SWP_NOREDRAW,
            );
        }
    }
}

pub(super) fn hover_watch_interval_ms(
    click_through: bool,
    was_visible: bool,
    near_notch: bool,
    cursor_moved: bool,
    recently_moved: bool,
) -> u32 {
    if !click_through || !was_visible {
        return 0;
    }
    if near_notch {
        if cursor_moved {
            16
        } else if recently_moved {
            50
        } else {
            120
        }
    } else if cursor_moved {
        60
    } else if recently_moved {
        120
    } else {
        0
    }
}

pub(super) fn update_hover_watch_timer(
    host: &mut WindowHost,
    near_notch: bool,
    cursor_moved: bool,
) {
    host.last_hover_near = near_notch;
    let recently_moved = host.last_cursor_move_at.elapsed() < Duration::from_secs(2);
    let desired = hover_watch_interval_ms(
        host.click_through,
        host.was_visible,
        near_notch,
        cursor_moved,
        recently_moved,
    );
    if host.hover_watch_ms == desired {
        return;
    }
    host.hover_watch_ms = desired;
    // SAFETY: `host.hwnd` is valid on the UI thread.
    unsafe {
        if desired == 0 {
            let _ = KillTimer(Some(host.hwnd), TIMER_HOVER_WATCH);
        } else {
            let _ = SetTimer(Some(host.hwnd), TIMER_HOVER_WATCH, desired, None);
        }
    }
}

pub(super) fn update_main_timer(host: &mut WindowHost) {
    let desired = host.app.try_borrow().map_or(250, |app| {
        if !app.is_visible() {
            1000
        } else if app.expanded
            || app.hud_active
            || app.news_active
            || app.hover_deadline.is_some()
            || app.pinned_until.is_some()
            || app.focus.state == crate::state::FocusState::Running
            || app.undo.is_some()
            || app.clipboard_copied_until.is_some()
            || app.store_dirty_at.is_some()
            || app.bench.is_some()
        {
            250
        } else {
            500
        }
    });
    if host.main_timer_ms == desired {
        return;
    }
    host.main_timer_ms = desired;
    // SAFETY: `host.hwnd` is valid on the UI thread.
    unsafe {
        let _ = SetTimer(Some(host.hwnd), TIMER_MAIN, desired, None);
    }
}

pub(super) fn schedule_click_through_sync(host: &mut WindowHost) {
    if !host.click_through && !host.sync_pending {
        host.sync_pending = true;
        // SAFETY: Posting deferred sync avoids re-entrant `SetWindowPos` inside `WM_NCHITTEST`.
        unsafe {
            let _ = PostMessageW(Some(host.hwnd), WM_SYNC_CLICK_THROUGH, WPARAM(0), LPARAM(0));
        }
    }
}

/// True when `(x, y)` (client DIPs) falls inside the live notch silhouette derived
/// from the current spring dimensions. Used as a geometry fallback while the hit map
/// is mid-animation so in-flight springs never turn on click-through under the cursor
/// or swallow clicks on the collapsed notch.
pub(super) fn cursor_in_live_notch_bounds(
    x: f32,
    y: f32,
    win_w: f32,
    notch_w: f32,
    notch_h: f32,
) -> bool {
    let cx = win_w * 0.5;
    let half_w = notch_w * 0.5 + EAR as f32;
    (x - cx).abs() <= half_w && (0.0..=notch_h).contains(&y)
}

/// Hit test against the current hit map, or None when it is stale.
pub(super) fn hit_target_at(host: &WindowHost, x: f32, y: f32) -> HoverTarget {
    if hits_current(host) {
        host.hits.hit_test(x, y)
    } else {
        HoverTarget::None
    }
}

/// Hit test for click events: uses the rendered hit map when settled, and falls back
/// to the live collapsed notch silhouette while a compact animation is in flight so
/// clicking the collapsed notch is never silently ignored.
pub(super) fn hit_target_for_click(host: &WindowHost, x: f32, y: f32) -> HoverTarget {
    if hits_current(host) {
        return host.hits.hit_test(x, y);
    }
    if let Ok(app) = host.app.try_borrow()
        && !app.expanded
        && cursor_in_live_notch_bounds(
            x,
            y,
            app.window_w as f32,
            app.width.value.max(120.0) as f32,
            app.height.value.max(30.0) as f32,
        )
    {
        return HoverTarget::Notch;
    }
    HoverTarget::None
}
/// True when host.hits still describes the frame currently on screen.
///
/// hit_test callers run outside the render path (OS WM_NCHITTEST, timer-driven
/// click-through sync, mouse handlers), so a map left over from a previous window
/// size or an in-flight spring would report targets that are not where the cursor is.
pub(super) fn hits_current(host: &WindowHost) -> bool {
    let app = match host.app.try_borrow() {
        Ok(a) => a,
        Err(_) => return false,
    };
    hits_are_usable(
        &host.hits_origin,
        app.window_w,
        app.window_h,
        app.window_screen_origin,
        host.last_scale,
        app.animating,
    )
}
fn apply_click_through_from_cursor(host: &mut WindowHost) -> ClickThroughEval {
    if !host.was_visible {
        set_click_through(host, true);
        update_hover_watch_timer(host, false, false);
        return ClickThroughEval {
            entered: false,
            target: HoverTarget::None,
            map_usable: false,
            dip: None,
            in_drag_approach: false,
            drag_proximity: 0.0,
            clear_drag_approach: false,
        };
    }

    let Some((x, y)) = cursor_dip(host) else {
        set_click_through(host, true);
        update_hover_watch_timer(host, false, false);
        return ClickThroughEval {
            entered: false,
            target: HoverTarget::None,
            map_usable: false,
            dip: None,
            in_drag_approach: false,
            drag_proximity: 0.0,
            clear_drag_approach: false,
        };
    };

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
        return ClickThroughEval {
            entered: false,
            target: HoverTarget::None,
            map_usable: false,
            dip: Some((x, y)),
            in_drag_approach: false,
            drag_proximity: 0.0,
            clear_drag_approach: false,
        };
    };

    let cx = win_w * 0.5;
    let ole_drag = is_ole_drag_active();
    let catch_half_w = notch_w * 0.5 + 36.0;
    let catch_h = notch_h + 44.0;
    let in_drag_catch = ole_drag && (x - cx).abs() <= catch_half_w && (0.0..=catch_h).contains(&y);
    let in_drag_approach =
        ole_drag && !in_drag_catch && (x - cx).abs() <= 280.0 && (0.0..=120.0).contains(&y);
    let drag_proximity = if in_drag_approach {
        let dx = ((x - cx).abs() - catch_half_w).max(0.0);
        let dy = (y - catch_h).max(0.0);
        let dist = (dx * dx + dy * dy).sqrt();
        (1.0 - f64::from(dist) / 140.0).clamp(0.18, 1.0)
    } else {
        0.0
    };
    let clear_drag_approach = was_approaching && !in_drag_approach && !in_drag_catch;

    let map_usable = hits_current(host);
    let target = if map_usable {
        host.hits.hit_test(x, y)
    } else {
        HoverTarget::None
    };

    let in_drop_target =
        drop_hinting && ((x - cx).abs() <= 380.0 && (0.0..=EXPANDED_WIDE.1 as f32).contains(&y));
    let in_live_notch = !map_usable && cursor_in_live_notch_bounds(x, y, win_w, notch_w, notch_h);
    let should_capture =
        seeking || in_drop_target || in_drag_catch || target != HoverTarget::None || in_live_notch;
    let near_notch = ole_drag
        || ((x - cx).abs() <= notch_w * 0.5 + 110.0 && (-8.0..=notch_h + 96.0).contains(&y));

    let prev = host.click_through;
    set_click_through(host, !should_capture);
    update_hover_watch_timer(host, near_notch, true);

    ClickThroughEval {
        entered: prev && !host.click_through,
        target,
        map_usable,
        dip: Some((x, y)),
        in_drag_approach,
        drag_proximity,
        clear_drag_approach,
    }
}

fn apply_hover_from_eval(host: &mut WindowHost, eval: ClickThroughEval) -> bool {
    let mut need_render = false;
    if let Ok(mut app) = host.app.try_borrow_mut() {
        // Always refresh the last known cursor position: geometric leave
        // evidence in poll_periodic depends on it, and entry-only updates
        // left it frozen inside the panel after the cursor had moved away.
        if let Some((x, y)) = eval.dip {
            app.cursor_dip = (f64::from(x), f64::from(y));
        }
        if eval.in_drag_approach
            && let Some((x, y)) = eval.dip
        {
            app.on_drag_approach(
                (f64::from(x), f64::from(y)),
                eval.drag_proximity,
                Some(&host.factories),
            );
        } else if eval.clear_drag_approach {
            app.clear_drag_approach(Some(&host.factories));
        }

        // One transition decision for every path. `entered` is the
        // click-through true->false edge; if the window was already capturing,
        // that edge never fires while the cursor sits on the notch, so a
        // collapsed target with no recorded hover also counts as entry. A
        // stale map (`map_usable == false`) holds the previous hover instead
        // of inventing a leave.
        let prev_hover = app.hover;
        let transition = crate::state::HoverTransition::from(
            app.expanded,
            prev_hover,
            eval.target,
            eval.entered
                || (!app.expanded
                    && eval.target != HoverTarget::None
                    && prev_hover == HoverTarget::None),
            eval.map_usable,
        );
        match transition {
            crate::state::HoverTransition::Hold => {}
            crate::state::HoverTransition::EnterCollapsed => {
                app.hover = eval.target;
                if eval.target == HoverTarget::Bubble {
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
                if app.hover != prev_hover {
                    app.dirty = true;
                }
            }
            crate::state::HoverTransition::HoverInside => {
                app.hover = eval.target;
                app.hover_deadline = None;
                app.pending_expand = false;
                if app.hover != prev_hover {
                    app.dirty = true;
                }
            }
            crate::state::HoverTransition::LeaveExpanded => {
                app.hover = HoverTarget::None;
                app.peeking = false;
                if !app.is_dragging_slider()
                    && app.task_input.is_empty()
                    && !app.agent_prompt_focused
                    && app.agent_prompt_input.is_empty()
                {
                    // Re-arm on every encounter with a non-interactive region,
                    // matching `handle_wm_mousemove`/`handle_wm_mouseleave`; a
                    // one-shot timer here collapsed the panel while the cursor
                    // was still inside it.
                    app.hover_deadline = Some(Instant::now() + Duration::from_millis(350));
                }
                app.dirty = true;
            }
        }
        need_render = app.dirty;
    }
    need_render
}

pub(super) fn sync_click_through(host: &mut WindowHost) {
    let eval = apply_click_through_from_cursor(host);
    if apply_hover_from_eval(host, eval) {
        render_and_present(host);
    }
}

pub(super) fn is_mouse_button_down() -> bool {
    // SAFETY: GetAsyncKeyState has no preconditions.
    unsafe {
        GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 || GetAsyncKeyState(VK_RBUTTON.0 as i32) < 0
    }
}

pub(super) fn is_ole_drag_active() -> bool {
    static SYS_DRAG_IMAGE: OnceLock<Vec<u16>> = OnceLock::new();
    if !is_mouse_button_down() {
        return false;
    }
    let cls = SYS_DRAG_IMAGE.get_or_init(|| to_wide("SysDragImage"));
    // SAFETY: Checking `SysDragImage` window visibility with static NUL-terminated UTF-16 class name.
    unsafe {
        let Ok(drag_hwnd) = FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) else {
            return false;
        };
        !drag_hwnd.is_invalid() && IsWindowVisible(drag_hwnd).as_bool()
    }
}

pub(super) fn sync_drag_approach(host: &mut WindowHost) {
    let approaching = host.app.try_borrow().is_ok_and(|a| a.drag_approaching);
    if !approaching {
        return;
    }
    let still_inside = if is_ole_drag_active() {
        if let Some((sx, sy)) = get_cursor_pos() {
            let mut pt = POINT { x: sx, y: sy };
            // SAFETY: Converting screen cursor position to client coordinates.
            unsafe {
                let _ = ScreenToClient(host.hwnd, &raw mut pt);
            }
            let scale = host.last_scale.max(0.5);
            let x = f64::from(pt.x) / scale;
            let y = f64::from(pt.y) / scale;
            let cx = host.app.try_borrow().map_or(322.0, |a| a.window_w * 0.5);
            (x - cx).abs() <= 290.0 && (-4.0..=125.0).contains(&y)
        } else {
            false
        }
    } else {
        false
    };
    if !still_inside && let Ok(mut app) = host.app.try_borrow_mut() {
        app.clear_drag_approach(Some(&host.factories));
    }
}

#[cfg(test)]
mod tests {
    use super::{cursor_in_live_notch_bounds, hover_watch_interval_ms};

    #[test]
    fn hover_watch_cadence_stays_responsive_near_notch_and_zero_when_idle_away() {
        // Capturing or hidden never needs polling.
        assert_eq!(hover_watch_interval_ms(false, true, true, true, true), 0);
        assert_eq!(hover_watch_interval_ms(true, false, true, true, true), 0);

        // Near the notch: 16ms moving, 50ms recently paused, 120ms long-paused.
        assert_eq!(hover_watch_interval_ms(true, true, true, true, true), 16);
        assert_eq!(hover_watch_interval_ms(true, true, true, false, true), 50);
        assert_eq!(hover_watch_interval_ms(true, true, true, false, false), 120);

        // Away from notch: 60ms moving, 120ms brief pause, 0ms when truly idle.
        assert_eq!(hover_watch_interval_ms(true, true, false, true, true), 60);
        assert_eq!(hover_watch_interval_ms(true, true, false, false, true), 120);
        assert_eq!(hover_watch_interval_ms(true, true, false, false, false), 0);
    }

    #[test]
    fn live_notch_bounds_exclude_shadow_padding_below_and_beside_notch() {
        // Compact notch: 200x32 centered in a 300x68 window (36 DIP shadow below).
        assert!(cursor_in_live_notch_bounds(150.0, 16.0, 300.0, 200.0, 32.0));
        assert!(cursor_in_live_notch_bounds(150.0, 32.0, 300.0, 200.0, 32.0));
        // Sculpted ear shoulders (+8 DIP) stay inside.
        assert!(cursor_in_live_notch_bounds(42.0, 10.0, 300.0, 200.0, 32.0));
        assert!(cursor_in_live_notch_bounds(258.0, 10.0, 300.0, 200.0, 32.0));

        // Shadow area directly below the notch MUST remain click-through.
        assert!(!cursor_in_live_notch_bounds(
            150.0, 33.0, 300.0, 200.0, 32.0
        ));
        assert!(!cursor_in_live_notch_bounds(
            150.0, 50.0, 300.0, 200.0, 32.0
        ));
        // Shadow area outside horizontal shoulders MUST remain click-through.
        assert!(!cursor_in_live_notch_bounds(35.0, 16.0, 300.0, 200.0, 32.0));
        assert!(!cursor_in_live_notch_bounds(
            265.0, 16.0, 300.0, 200.0, 32.0
        ));
    }
}
