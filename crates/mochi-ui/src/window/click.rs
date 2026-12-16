use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use chrono::Local;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW, PostMessageW, SetForegroundWindow,
    SetWindowLongPtrW, WS_EX_NOACTIVATE,
};

use mochi_winrt::google::GoogleAuth;
use mochi_winrt::mochi_system::actions::PowerConfirmAction;
use mochi_winrt::mochi_system::telemetry::SystemSubTab;
use mochi_winrt::native::{
    VsCodeChatAction, focus_host_window, send_terminal_interrupt, trigger_vscode_chat_action,
};

use crate::d2d::D2dFactories;
use crate::settings_win::open_settings_window;
use crate::state::{HoverTarget, NotchApp, NotchPage};

use super::services::{
    post_wake, spawn_calendar_refresh, spawn_pray_locate, spawn_pray_search, spawn_tasks_refresh,
    spawn_update_install, spawn_weather_locate, spawn_weather_refresh, spawn_weather_search,
};
use super::{BgEvent, WM_WAKE, WindowHost};

#[derive(Clone, Copy)]
pub(super) enum KeyboardFocusOp {
    None,
    FocusSelf,
    Restore(isize),
}

pub(super) fn apply_keyboard_focus(hwnd: HWND, op: KeyboardFocusOp) {
    match op {
        KeyboardFocusOp::None => {}
        KeyboardFocusOp::FocusSelf => {
            // SAFETY: `hwnd` is valid and WS_EX_NOACTIVATE was cleared before calling.
            unsafe {
                let _ = SetForegroundWindow(hwnd);
                let _ = SetFocus(Some(hwnd));
            }
        }
        KeyboardFocusOp::Restore(prev) if prev != 0 => {
            // SAFETY: Restoring focus to previous foreground window.
            unsafe {
                let _ = SetForegroundWindow(HWND(prev as *mut _));
            }
        }
        KeyboardFocusOp::Restore(_) => {}
    }
}

pub(super) type SettingsLaunchParams = (Rc<RefCell<NotchApp>>, Rc<D2dFactories>, usize);

pub(super) fn handle_click(
    host: &mut WindowHost,
    target: HoverTarget,
) -> (KeyboardFocusOp, Option<SettingsLaunchParams>) {
    let mut open_settings = false;
    let mut focus_op = KeyboardFocusOp::None;
    if let Ok(mut app) = host.app.try_borrow_mut() {
        app.pressed = HoverTarget::None;
        if target != HoverTarget::TaskInput && app.task_input_focused {
            app.task_input_focused = false;
            focus_op = exit_keyboard_mode(host.hwnd, &mut app, true);
        }
        if target != HoverTarget::AgentPromptInput && app.agent_prompt_focused {
            app.agent_prompt_focused = false;
            let restore = !matches!(
                target,
                HoverTarget::AgentPromptSend | HoverTarget::AgentNewChat
            );
            focus_op = exit_keyboard_mode(host.hwnd, &mut app, restore);
        }
        if target != HoverTarget::WeatherSearchInput && app.weather_search_focused {
            app.weather_search_focused = false;
            focus_op = exit_keyboard_mode(host.hwnd, &mut app, true);
        }
        if target != HoverTarget::PraySearchInput && app.pray_search_focused {
            app.pray_search_focused = false;
            focus_op = exit_keyboard_mode(host.hwnd, &mut app, true);
        }
        match target {
            HoverTarget::Notch => {
                if !app.expanded {
                    app.hover_deadline = None;
                    let update_hud = app.hud_active
                        && app
                            .hud_queue
                            .current
                            .as_ref()
                            .is_some_and(|c| c.tag.as_deref() == Some("update-available"));
                    if update_hud {
                        app.hide_hud(Some(&host.factories));
                        spawn_update_install(
                            &host.bg_tx,
                            host.hwnd,
                            &mut app,
                            Some(&host.factories),
                            true,
                        );
                    } else if !app.go_to_activity_window() {
                        app.set_expanded(true, Some(&host.factories));
                    }
                }
            }
            HoverTarget::Bubble => {
                if let Some(ref b) = app.bubble_item.clone()
                    && let Some(win) = b.window
                    && let Some(ref id) = b.activity_id
                    && !focus_host_window(win.0, win.1)
                    && let Some(a) = app.activities.iter_mut().find(|x| x.id == *id)
                {
                    a.window = None;
                    app.update_bubble();
                }
            }
            HoverTarget::Tab(i) => {
                app.select_page(NotchPage::from_index(i), Some(&host.factories));
            }
            HoverTarget::SettingsBtn => open_settings = true,
            HoverTarget::RefreshBtn => {
                if app.page == NotchPage::Agenda {
                    spawn_calendar_refresh(&host.bg_tx, host.hwnd, &mut app);
                } else if app.page == NotchPage::Tasks {
                    spawn_tasks_refresh(&host.bg_tx, host.hwnd, &mut app);
                } else if app.page == NotchPage::Weather {
                    spawn_weather_refresh(&host.bg_tx, host.hwnd, &mut app);
                }
            }
            HoverTarget::SwitchPlayerBtn => {
                if let Some(ref svc) = app.media_service {
                    svc.switch_to_next();
                }
            }
            HoverTarget::RemovePlayerBtn => {
                if let Some(ref svc) = app.media_service {
                    svc.remove_current();
                }
            }
            HoverTarget::PrevBtn => {
                if let Some(ref svc) = app.media_service {
                    svc.previous();
                }
            }
            HoverTarget::PlayPauseBtn => {
                if let Some(ref svc) = app.media_service {
                    svc.toggle_play_pause();
                }
            }
            HoverTarget::NextBtn => {
                if let Some(ref svc) = app.media_service {
                    svc.next();
                }
            }
            HoverTarget::LyricLine(i) => {
                if let Some(ref lyr) = app.lyrics
                    && let Some(line) = lyr.lines.get(i)
                    && let Some(ref svc) = app.media_service
                {
                    svc.seek(line.time_seconds);
                }
            }
            HoverTarget::AgendaEmptyBtn => {
                if app.calendar_connecting {
                    if let Some(ref cancel) = app.calendar_cancel {
                        cancel.store(true, Ordering::Relaxed);
                    }
                    app.calendar_connecting = false;
                    app.calendar_cancel = None;
                } else {
                    let signed_in = app.google_auth.lock().is_ok_and(|g| g.is_signed_in());
                    if !signed_in {
                        let lang = app.lang;
                        let configured =
                            app.google_auth.lock().is_ok_and(|mut g| g.reload_client());
                        if !configured {
                            open_settings = true;
                        } else {
                            let session_res = app
                                .google_auth
                                .lock()
                                .map_err(|_| mochi_winrt::error::GoogleError::LockPoisoned)
                                .and_then(|mut g| {
                                    g.begin_oauth(
                                        &[
                                            GoogleAuth::CALENDAR_LIST_SCOPE,
                                            GoogleAuth::EVENTS_SCOPE,
                                        ],
                                        lang,
                                    )
                                });
                            match session_res {
                                Ok(session) => {
                                    let cancel = Arc::new(AtomicBool::new(false));
                                    app.calendar_connecting = true;
                                    app.calendar_cancel = Some(Arc::clone(&cancel));
                                    app.calendar_error = None;
                                    let tx = host.bg_tx.clone();
                                    let hwnd_raw = host.hwnd.0 as usize;
                                    let _ = std::thread::Builder::new()
                                        .name("mochi-oauth-wait".to_string())
                                        .spawn(move || {
                                            let res = session.wait_and_exchange(cancel, lang);
                                            let _ = tx.send(BgEvent::GoogleAuthDone(res));
                                            post_wake(hwnd_raw);
                                        });
                                }
                                Err(e) => app.calendar_error = Some(e.to_string()),
                            }
                        }
                    }
                }
            }
            HoverTarget::AgendaJoin(i) => {
                let rows = app.build_agenda_rows_for_selected();
                if let Some(row) = rows.get(i)
                    && let Some(ref url) = row.meeting_url
                {
                    NotchApp::open_external_url(url);
                }
            }
            HoverTarget::CalendarPrevMonth => app.step_calendar_month(-1),
            HoverTarget::CalendarNextMonth => app.step_calendar_month(1),
            HoverTarget::CalendarToday => app.select_calendar_today(),
            HoverTarget::CalendarDay(y, m, d) => {
                if let Some(date) = chrono::NaiveDate::from_ymd_opt(y, m, d) {
                    app.calendar_view_year = y;
                    app.calendar_view_month = m;
                    app.calendar_selected_date = date;
                    app.agenda_scroll = 0.0;
                }
            }
            HoverTarget::FocusPrimary => {
                let st = app.focus.state;
                match st {
                    crate::state::FocusState::Ready => app.focus.start(),
                    crate::state::FocusState::Running => {
                        if let Some(dur) = app.focus.pause() {
                            let key = Local::now().format("%Y-%m-%d").to_string();
                            *app.store.data.focus.days.entry(key).or_insert(0) +=
                                dur.as_secs_f64().round() as i32;
                            app.store_dirty_at = Some(Instant::now() + Duration::from_millis(500));
                        }
                    }
                    crate::state::FocusState::Paused => app.focus.resume(),
                }
                app.update_companion();
                app.update_targets(Some(&host.factories));
            }
            HoverTarget::FocusSecondary => {
                let settings = app.store.data.settings.clone();
                if app.focus.is_break() {
                    let (_, notice) = app.focus.skip_break(&settings);
                    if let Some(n) = notice {
                        let m = crate::state::focus_notice_to_hud(n, &settings, app.lang);
                        app.show_hud(m, Some(&host.factories));
                    }
                } else if let Some(dur) = app.focus.stop(&settings) {
                    let key = Local::now().format("%Y-%m-%d").to_string();
                    *app.store.data.focus.days.entry(key).or_insert(0) +=
                        dur.as_secs_f64().round() as i32;
                    app.store_dirty_at = Some(Instant::now() + Duration::from_millis(500));
                }
                app.update_companion();
                app.update_targets(Some(&host.factories));
            }
            HoverTarget::FocusTaskCheck => {
                if let Some(tid) = app.store.data.focus.task_id.clone()
                    && let Some(pos) = app.store.data.tasks.iter().position(|t| t.id == tid)
                {
                    app.toggle_task(pos);
                    app.store.data.focus.task_id = None;
                }
            }
            HoverTarget::FocusTaskPick => {
                app.focus_picker_open = true;
                app.focus_picker_scroll = 0.0;
            }
            HoverTarget::FocusPickClose => app.focus_picker_open = false,
            HoverTarget::FocusPickRow(row_idx) => {
                let has_cur = app.store.data.focus.task_id.is_some();
                if has_cur && row_idx == 0 {
                    app.store.data.focus.task_id = None;
                } else {
                    let open_idx = if has_cur { row_idx - 1 } else { row_idx };
                    let picked_id = app
                        .store
                        .data
                        .tasks
                        .iter()
                        .filter(|t| !t.done)
                        .nth(open_idx)
                        .map(|t| t.id.clone());
                    app.store.data.focus.task_id = picked_id;
                }
                app.focus_picker_open = false;
                app.store_dirty_at = Some(Instant::now() + Duration::from_millis(500));
            }
            HoverTarget::WaterDrink => app.water_drink(Some(&host.factories)),
            HoverTarget::WaterUndo => app.water_undo(Some(&host.factories)),
            HoverTarget::TaskToggle(i) => app.toggle_task(i),
            HoverTarget::TaskRemove(i) => app.remove_task(i),
            HoverTarget::TaskInput => {
                app.task_input_focused = true;
                focus_op = enter_keyboard_mode(host.hwnd, &mut app);
            }
            HoverTarget::TaskAddBtn => {
                let txt = std::mem::take(&mut app.task_input);
                app.add_task(&txt);
            }
            HoverTarget::ShelfTile(i) => {
                if let Some(item) = app.shelf_items.get(i)
                    && item.available
                {
                    NotchApp::open_local_path(&item.path);
                }
            }
            HoverTarget::ShelfRemove(i) => app.remove_shelf_item(i),
            HoverTarget::ShelfClear => app.clear_shelf(),
            HoverTarget::UndoBtn => app.apply_undo(),
            HoverTarget::StripGo(i) => {
                if let Some(act) = app.activities.get(i).cloned()
                    && let Some(win) = act.window
                    && !focus_host_window(win.0, win.1)
                    && let Some(a) = app.activities.iter_mut().find(|x| x.id == act.id)
                {
                    a.window = None;
                }
            }
            HoverTarget::StripChat(i) => {
                let win = app.activities.get(i).and_then(|a| a.window);
                trigger_vscode_chat_action(win, VsCodeChatAction::OpenChat);
            }
            HoverTarget::StripStop(i) => {
                if let Some(act) = app.activities.get(i).cloned() {
                    if act.icon.eq_ignore_ascii_case("copilot") {
                        trigger_vscode_chat_action(act.window, VsCodeChatAction::StopAgent);
                    } else if let Some(win) = act.window {
                        send_terminal_interrupt(win.0, win.1);
                    }
                    if let Some(a) = app.activities.get_mut(i) {
                        a.state = "Done".to_string();
                        a.badge = Some("\u{E73E}".to_string());
                        a.line = format!("{} · Stopped", a.title);
                    }
                    app.update_bubble();
                }
            }
            HoverTarget::StripDismiss(i) if i < app.activities.len() => {
                app.activities.remove(i);
                app.update_bubble();
                app.update_targets(Some(&host.factories));
            }
            HoverTarget::AgentPromptInput => {
                app.agent_prompt_focused = true;
                focus_op = enter_keyboard_mode(host.hwnd, &mut app);
            }
            HoverTarget::AgentPromptSend => {
                let prompt = std::mem::take(&mut app.agent_prompt_input);
                if !prompt.trim().is_empty() {
                    let win = app
                        .activities
                        .iter()
                        .find(|a| a.icon.eq_ignore_ascii_case("copilot"))
                        .and_then(|a| a.window);
                    trigger_vscode_chat_action(win, VsCodeChatAction::SendPrompt(prompt));
                }
            }
            HoverTarget::AgentNewChat => {
                let win = app
                    .activities
                    .iter()
                    .find(|a| a.icon.eq_ignore_ascii_case("copilot"))
                    .and_then(|a| a.window);
                trigger_vscode_chat_action(win, VsCodeChatAction::NewChat);
            }
            HoverTarget::HeaderCopilotBtn => {
                let win = app
                    .activities
                    .iter()
                    .find(|a| a.icon.eq_ignore_ascii_case("copilot"))
                    .and_then(|a| a.window);
                trigger_vscode_chat_action(win, VsCodeChatAction::OpenChat);
            }
            HoverTarget::HeaderNotifBtn => {
                app.select_page(NotchPage::Notifications, Some(&host.factories));
            }
            HoverTarget::NotifItem(i) => {
                if let Some(item) = app.notifications.items.get_mut(i) {
                    item.unread = false;
                }
            }
            HoverTarget::NotifDismiss(i) => app.dismiss_notification(i),
            HoverTarget::NotifMarkAllRead => app.mark_all_notifications_read(),
            HoverTarget::NotifClearAll => app.clear_notifications(),
            HoverTarget::NotifOpenWinSettings => {
                NotchApp::open_external_url("ms-settings:notifications");
            }
            HoverTarget::ClipItem(i) => app.copy_clipboard_item(i),
            HoverTarget::ClipPin(i) => app.toggle_pin_clipboard_item(i),
            HoverTarget::ClipRemove(i) => app.remove_clipboard_item(i),
            HoverTarget::ClipClear => app.clear_clipboard_history(),
            HoverTarget::WeatherCityBtn => {
                app.weather_picker_open = true;
                app.weather_search_focused = true;
                focus_op = enter_keyboard_mode(host.hwnd, &mut app);
            }
            HoverTarget::WeatherSearchInput => {
                app.weather_search_focused = true;
                focus_op = enter_keyboard_mode(host.hwnd, &mut app);
            }
            HoverTarget::WeatherSearchBtn => {
                let q = app.weather_search_input.clone();
                if !q.trim().is_empty() {
                    spawn_weather_search(&host.bg_tx, host.hwnd, &mut app, q);
                }
            }
            HoverTarget::WeatherLocateBtn => {
                spawn_weather_locate(&host.bg_tx, host.hwnd);
            }
            HoverTarget::WeatherPickPlace(i) => {
                if let Some(p) = app.weather_places.get(i).cloned() {
                    app.store.data.settings.weather_latitude = Some(p.latitude);
                    app.store.data.settings.weather_longitude = Some(p.longitude);
                    app.store.data.settings.weather_place = Some(if p.detail.is_empty() {
                        p.name
                    } else {
                        format!("{}, {}", p.name, p.detail)
                    });
                    app.store.data.settings.weather_enabled = true;
                    app.weather_picker_open = false;
                    app.weather_places.clear();
                    app.weather_search_input.clear();
                    app.store.save_now();
                    app.sync_online_config();
                    spawn_weather_refresh(&host.bg_tx, host.hwnd, &mut app);
                }
            }
            HoverTarget::WeatherClosePicker => {
                app.weather_picker_open = false;
                app.weather_places.clear();
            }
            HoverTarget::PrayCityBtn => {
                app.pray_picker_open = true;
                app.pray_search_focused = true;
                focus_op = enter_keyboard_mode(host.hwnd, &mut app);
            }
            HoverTarget::PrayAlertToggle => app.toggle_pray_alerts(),
            HoverTarget::PrayPreAlertToggle => app.toggle_pray_pre_alert(),
            HoverTarget::PrayMethodCycle => app.cycle_pray_method(),
            HoverTarget::PrayMuteToggle(i) => app.toggle_pray_mute(i),
            HoverTarget::PraySearchInput => {
                app.pray_search_focused = true;
                focus_op = enter_keyboard_mode(host.hwnd, &mut app);
            }
            HoverTarget::PraySearchBtn => {
                let q = app.pray_search_input.clone();
                if !q.trim().is_empty() {
                    spawn_pray_search(&host.bg_tx, host.hwnd, &mut app, q);
                }
            }
            HoverTarget::PrayLocateBtn => {
                spawn_pray_locate(&host.bg_tx, host.hwnd);
            }
            HoverTarget::PrayPickPlace(i) => {
                if let Some(p) = app.pray_places.get(i).cloned() {
                    app.store.data.settings.pray_latitude = Some(p.latitude);
                    app.store.data.settings.pray_longitude = Some(p.longitude);
                    app.store.data.settings.pray_place = Some(if p.detail.is_empty() {
                        p.name
                    } else {
                        format!("{}, {}", p.name, p.detail)
                    });
                    app.pray_picker_open = false;
                    app.pray_places.clear();
                    app.pray_search_input.clear();
                    app.store.save_now();
                    app.recompute_prayer_schedule();
                }
            }
            HoverTarget::PrayClosePicker => {
                app.pray_picker_open = false;
                app.pray_places.clear();
            }
            HoverTarget::ActionVolumeMute => {
                if let Some(ref svc) = app.audio_service {
                    svc.toggle_master_mute();
                }
            }
            HoverTarget::ActionOutputCycle => {
                if let Some(ref svc) = app.audio_service {
                    svc.cycle_render_device();
                }
            }
            HoverTarget::ActionWifi => {
                if let Some(ref svc) = app.action_service {
                    svc.toggle_wifi();
                }
            }
            HoverTarget::ActionBluetooth => {
                if let Some(ref svc) = app.action_service {
                    svc.toggle_bluetooth();
                }
            }
            HoverTarget::ActionMic => {
                if let Some(ref svc) = app.audio_service {
                    svc.toggle_mic_mute();
                }
            }
            HoverTarget::ActionKeepAwake => {
                if let Some(ref svc) = app.action_service {
                    svc.toggle_keep_awake();
                }
            }
            HoverTarget::ActionDarkMode => {
                if let Some(ref svc) = app.action_service {
                    svc.toggle_dark_mode();
                }
            }
            HoverTarget::ActionPowerPlan => {
                if let Some(ref svc) = app.action_service {
                    svc.cycle_power_plan();
                }
            }
            HoverTarget::ActionLock => {
                if let Some(ref svc) = app.action_service {
                    svc.lock_screen();
                }
            }
            HoverTarget::ActionDisplayOff => {
                if app.trigger_power_confirm(PowerConfirmAction::DisplayOff)
                    && let Some(ref svc) = app.action_service
                {
                    svc.display_off();
                }
            }
            HoverTarget::ActionSleep => {
                if app.trigger_power_confirm(PowerConfirmAction::Sleep)
                    && let Some(ref svc) = app.action_service
                {
                    svc.sleep();
                }
            }
            HoverTarget::ActionWinSettings => {
                NotchApp::open_external_url("ms-settings:");
            }
            HoverTarget::SystemSubTab(idx) => {
                app.system_subtab = SystemSubTab::from_index(idx);
            }
            HoverTarget::SystemOverviewCard(idx) => {
                app.system_subtab = SystemSubTab::from_index(idx);
            }
            _ => {}
        }
        app.dirty = true;
    }
    let settings_params = if open_settings {
        open_settings_params(host)
    } else {
        None
    };
    (focus_op, settings_params)
}

fn enter_keyboard_mode(hwnd: HWND, app: &mut NotchApp) -> KeyboardFocusOp {
    if app.keyboard_mode {
        return KeyboardFocusOp::None;
    }
    app.keyboard_mode = true;
    // SAFETY: Saving previous foreground window and removing WS_EX_NOACTIVATE to accept typing.
    unsafe {
        app.previous_foreground = GetForegroundWindow().0 as isize;
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !(WS_EX_NOACTIVATE.0 as isize));
    }
    KeyboardFocusOp::FocusSelf
}

pub(super) fn exit_keyboard_mode(
    hwnd: HWND,
    app: &mut NotchApp,
    restore_focus: bool,
) -> KeyboardFocusOp {
    if !app.keyboard_mode {
        return KeyboardFocusOp::None;
    }
    app.keyboard_mode = false;
    // SAFETY: Restoring WS_EX_NOACTIVATE.
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | (WS_EX_NOACTIVATE.0 as isize));
    }
    let prev = app.previous_foreground;
    app.previous_foreground = 0;
    if restore_focus && prev != 0 {
        KeyboardFocusOp::Restore(prev)
    } else {
        KeyboardFocusOp::None
    }
}

pub(super) fn open_settings_params(host: &mut WindowHost) -> Option<SettingsLaunchParams> {
    if let Ok(mut app) = host.app.try_borrow_mut() {
        app.set_expanded(false, Some(&host.factories));
    }
    Some((
        Rc::clone(&host.app),
        Rc::clone(&host.factories),
        host.hwnd.0 as usize,
    ))
}

pub(super) fn open_settings_detached(
    app_c: Rc<RefCell<NotchApp>>,
    fac_c: Rc<D2dFactories>,
    hwnd_raw: usize,
) {
    open_settings_window(
        app_c,
        fac_c,
        false,
        Rc::new(move || {
            // SAFETY: Posting wake message to notch window.
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd_raw as *mut _)),
                    WM_WAKE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }),
    );
}
