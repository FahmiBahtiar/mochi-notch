use std::rc::Rc;
use std::sync::atomic::Ordering;

use windows::Win32::UI::WindowsAndMessaging::SetWindowTextW;
use windows_core::PCWSTR;

use mochi_winrt::agent_setup::{
    AgentSetup, AgentStatus, UserPath, copy_text_to_clipboard, diagnostics_summary,
};
use mochi_winrt::google::GoogleAuth;
use mochi_winrt::monitors::Monitors;
use mochi_winrt::native::{Autostart, to_wide};
use mochi_winrt::paths::AppPaths;

use crate::d2d::D2dFactories;
use crate::state::NotchApp;

use super::async_ops::{
    spawn_settings_tasks_refresh, spawn_settings_update_check, spawn_settings_update_install,
    spawn_settings_weather_locate, spawn_settings_weather_refresh, spawn_settings_weather_search,
    start_google_oauth,
};
use super::{CachedAgentStatus, SettingsState, load_google_status};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SettingAction {
    Nav(usize),
    WelcomeDone,
    ToggleWaterReminders,
    ToggleUpdateCheck,
    ToggleAutoUpdate,
    CycleLanguage,
    ToggleAutostart,
    CycleMonitor,
    ToggleHotkey,
    ToggleJumpHotkey,
    ToggleMicHotkey,
    ToggleHideFullscreen,
    ToggleHideCapture,
    StepHoverDelay(i32),
    ToggleCalmMotion,
    ToggleAccent,
    CheckUpdatesNow,
    InstallUpdate,
    ToggleLyrics,
    GoogleConnectOrDisconnect,
    GoogleCancel,
    CalendarAllow,
    StepCalendarReminder(i32),
    ToggleCalendarCompact,
    TasksAllowOrToggle,
    ToggleWeather,
    FocusWeatherSearch,
    SearchWeather,
    LocateWeather,
    PickWeatherPlace(usize),
    ToggleRainAlerts,
    ToggleSounds,
    ToggleQuietCalls,
    ToggleHudVolume,
    ToggleHudBrightness,
    ToggleHudPower,
    ToggleHudAudioDevice,
    ToggleHudCapsLock,
    ToggleHudKeyboard,
    ToggleHudNetwork,
    ToggleHudPrivacy,
    ToggleActivities,
    StepFocusMinutes(i32),
    StepShortBreak(i32),
    StepLongBreak(i32),
    StepSessionsPerCycle(i32),
    StepFocusGoal(i32),
    TogglePauseAway,
    StepWaterGoal(i32),
    StepWaterCup(i32),
    StepWaterReminder(i32),
    ToggleCompanion,
    StepCompanionIdle(i32),
    StepCompanionSleep(i32),
    ToggleAwaySummary,
    ToggleAgent(&'static str),
    ToggleCliPath,
    OpenGoogleDataFolder,
    OpenDataFolder,
    OpenLogsFolder,
    CopyDiagnostics,
}

pub(super) fn apply_copilot_hooks_state(
    app: &mut NotchApp,
    enabled: bool,
    factories: Option<&D2dFactories>,
) {
    app.store.data.settings.copilot_hooks_initialized = true;
    app.store.save_now();
    app.copilot_hooks_on = enabled;
    app.dirty = true;
    app.update_targets(factories);
}

pub(super) fn handle_setting_action(
    st: &mut SettingsState,
    act: SettingAction,
) -> Option<Rc<dyn Fn()>> {
    st.weather_focused = matches!(act, SettingAction::FocusWeatherSearch);
    let mut changed = true;
    let mut notify_host = false;
    {
        let Ok(mut app) = st.app.try_borrow_mut() else {
            return None;
        };
        match act {
            SettingAction::Nav(idx) => {
                if let Some(&y) = st.section_ys.get(idx) {
                    st.scroll_y = y.clamp(0.0, st.max_scroll);
                    st.active_section = idx;
                }
                changed = false;
            }
            SettingAction::WelcomeDone => {
                st.show_welcome = false;
                changed = false;
            }
            SettingAction::ToggleWaterReminders => {
                app.store.data.water.reminders_enabled = !app.store.data.water.reminders_enabled;
            }
            SettingAction::ToggleUpdateCheck => {
                app.store.data.settings.update_check_enabled =
                    !app.store.data.settings.update_check_enabled;
            }
            SettingAction::ToggleAutoUpdate => {
                app.store.data.settings.auto_update_enabled =
                    !app.store.data.settings.auto_update_enabled;
                if app.store.data.settings.auto_update_enabled {
                    app.store.data.settings.update_check_enabled = true;
                }
            }
            SettingAction::CycleLanguage => {
                app.store.data.settings.language = match app.store.data.settings.language.as_deref()
                {
                    None => Some("en".to_string()),
                    Some("en") => Some("id".to_string()),
                    _ => None,
                };
                let fac = Rc::clone(&st.factories);
                app.apply_language_setting(Some(&fac));
                st.cached_monitor_label =
                    Monitors::resolve(app.store.data.settings.monitor.as_deref(), app.lang).label;
                let title = to_wide(app.lang.strings().settings_title);
                // SAFETY: `st.hwnd` is valid and `title` is NUL-terminated UTF-16.
                unsafe {
                    let _ = SetWindowTextW(st.hwnd, PCWSTR(title.as_ptr()));
                }
            }
            SettingAction::ToggleAutostart => {
                Autostart::set(!Autostart::is_enabled());
                st.cached_autostart = Autostart::is_enabled();
                changed = false;
            }
            SettingAction::CycleMonitor => {
                let all = Monitors::all(app.lang);
                if !all.is_empty() {
                    let cur = app
                        .store
                        .data
                        .settings
                        .monitor
                        .as_deref()
                        .and_then(|m| all.iter().position(|d| d.device_name == m))
                        .unwrap_or(0);
                    let next = (cur + 1) % all.len();
                    app.store.data.settings.monitor = Some(all[next].device_name.clone());
                    st.cached_monitor_label = all[next].label.clone();
                }
            }
            SettingAction::ToggleHotkey => {
                app.store.data.settings.hotkey_enabled = !app.store.data.settings.hotkey_enabled;
            }
            SettingAction::ToggleJumpHotkey => {
                app.store.data.settings.jump_hotkey_enabled =
                    !app.store.data.settings.jump_hotkey_enabled;
            }
            SettingAction::ToggleMicHotkey => {
                app.store.data.settings.mic_hotkey_enabled =
                    !app.store.data.settings.mic_hotkey_enabled;
            }
            SettingAction::ToggleHideFullscreen => {
                app.store.data.settings.hide_in_fullscreen =
                    !app.store.data.settings.hide_in_fullscreen;
            }
            SettingAction::ToggleHideCapture => {
                app.store.data.settings.hide_from_capture =
                    !app.store.data.settings.hide_from_capture;
            }
            SettingAction::StepHoverDelay(d) => {
                app.store.data.settings.hover_delay_ms =
                    (app.store.data.settings.hover_delay_ms + d).clamp(0, 1000);
            }
            SettingAction::ToggleCalmMotion => {
                app.store.data.settings.calm_motion = !app.store.data.settings.calm_motion;
            }
            SettingAction::ToggleAccent => {
                app.store.data.settings.use_artwork_accent =
                    !app.store.data.settings.use_artwork_accent;
            }
            SettingAction::CheckUpdatesNow => {
                drop(app);
                spawn_settings_update_check(st);
                return None;
            }
            SettingAction::InstallUpdate => {
                drop(app);
                spawn_settings_update_install(st);
                return None;
            }
            SettingAction::ToggleLyrics => {
                app.store.data.settings.lyrics_enabled = !app.store.data.settings.lyrics_enabled;
            }
            SettingAction::GoogleConnectOrDisconnect => {
                let signed_in = st.cached_google.signed_in;
                if signed_in {
                    let revoke_tok = app
                        .google_auth
                        .lock()
                        .ok()
                        .and_then(|mut g| g.sign_out_local());
                    if let Some(tok) = revoke_tok {
                        let _ = std::thread::Builder::new()
                            .name("mochi-revoke".to_string())
                            .spawn(move || GoogleAuth::revoke_refresh_token(&tok));
                    }
                    app.calendars.clear();
                    app.calendar_events.clear();
                    app.store.data.settings.tasks_sync_enabled = false;
                    st.google_status = None;
                    st.cached_google = load_google_status(&app, false);
                } else {
                    drop(app);
                    start_google_oauth(
                        st,
                        vec![GoogleAuth::CALENDAR_LIST_SCOPE, GoogleAuth::EVENTS_SCOPE],
                        false,
                    );
                    return None;
                }
            }
            SettingAction::GoogleCancel => {
                if let Some(ref cancel) = st.google_cancel {
                    cancel.store(true, Ordering::Relaxed);
                }
                st.google_cancel = None;
                st.google_rx = None;
                st.google_status = None;
                changed = false;
            }
            SettingAction::CalendarAllow => {
                drop(app);
                start_google_oauth(
                    st,
                    vec![GoogleAuth::CALENDAR_LIST_SCOPE, GoogleAuth::EVENTS_SCOPE],
                    false,
                );
                return None;
            }
            SettingAction::StepCalendarReminder(d) => {
                app.store.data.settings.calendar_reminder_minutes =
                    (app.store.data.settings.calendar_reminder_minutes + d).clamp(0, 30);
            }
            SettingAction::ToggleCalendarCompact => {
                app.store.data.settings.calendar_in_compact =
                    !app.store.data.settings.calendar_in_compact;
            }
            SettingAction::TasksAllowOrToggle => {
                let has_tasks = st.cached_google.has_tasks;
                if !has_tasks {
                    drop(app);
                    start_google_oauth(st, vec![GoogleAuth::TASKS_SCOPE], true);
                    return None;
                }
                app.store.data.settings.tasks_sync_enabled =
                    !app.store.data.settings.tasks_sync_enabled;
                let should_sync = app.store.data.settings.tasks_sync_enabled;
                app.store.save_now();
                drop(app);
                if should_sync {
                    spawn_settings_tasks_refresh(st);
                }
                return Some(Rc::clone(&st.on_changed));
            }
            SettingAction::ToggleWeather => {
                app.store.data.settings.weather_enabled = !app.store.data.settings.weather_enabled;
                let should_fetch = app.store.data.settings.weather_enabled;
                app.store.save_now();
                drop(app);
                if should_fetch {
                    spawn_settings_weather_refresh(st);
                }
                return Some(Rc::clone(&st.on_changed));
            }
            SettingAction::FocusWeatherSearch => changed = false,
            SettingAction::SearchWeather => {
                let q = st.weather_query.clone();
                drop(app);
                spawn_settings_weather_search(st, q);
                return None;
            }
            SettingAction::LocateWeather => {
                drop(app);
                spawn_settings_weather_locate(st);
                return None;
            }
            SettingAction::PickWeatherPlace(idx) => {
                if let Some(p) = app.weather_places.get(idx).cloned() {
                    app.store.data.settings.weather_latitude = Some(p.latitude);
                    app.store.data.settings.weather_longitude = Some(p.longitude);
                    app.store.data.settings.weather_place = Some(if p.detail.is_empty() {
                        p.name
                    } else {
                        format!("{}, {}", p.name, p.detail)
                    });
                    app.store.data.settings.weather_enabled = true;
                    app.weather_places.clear();
                    app.store.save_now();
                    drop(app);
                    spawn_settings_weather_refresh(st);
                    return Some(Rc::clone(&st.on_changed));
                }
            }
            SettingAction::ToggleRainAlerts => {
                app.store.data.settings.weather_rain_alerts =
                    !app.store.data.settings.weather_rain_alerts;
            }
            SettingAction::ToggleSounds => {
                app.store.data.settings.sounds_enabled = !app.store.data.settings.sounds_enabled;
            }
            SettingAction::ToggleQuietCalls => {
                app.store.data.settings.quiet_during_calls =
                    !app.store.data.settings.quiet_during_calls;
            }
            SettingAction::ToggleHudVolume => {
                app.store.data.settings.hud_volume = !app.store.data.settings.hud_volume;
            }
            SettingAction::ToggleHudBrightness => {
                app.store.data.settings.hud_brightness = !app.store.data.settings.hud_brightness;
            }
            SettingAction::ToggleHudPower => {
                app.store.data.settings.hud_power = !app.store.data.settings.hud_power;
            }
            SettingAction::ToggleHudAudioDevice => {
                app.store.data.settings.hud_audio_device =
                    !app.store.data.settings.hud_audio_device;
            }
            SettingAction::ToggleHudCapsLock => {
                app.store.data.settings.hud_caps_lock = !app.store.data.settings.hud_caps_lock;
            }
            SettingAction::ToggleHudKeyboard => {
                app.store.data.settings.hud_keyboard_layout =
                    !app.store.data.settings.hud_keyboard_layout;
            }
            SettingAction::ToggleHudNetwork => {
                app.store.data.settings.hud_network = !app.store.data.settings.hud_network;
            }
            SettingAction::ToggleHudPrivacy => {
                app.store.data.settings.hud_privacy = !app.store.data.settings.hud_privacy;
            }
            SettingAction::ToggleActivities => {
                app.store.data.settings.activities_enabled =
                    !app.store.data.settings.activities_enabled;
            }
            SettingAction::StepFocusMinutes(d) => {
                app.store.data.settings.focus_minutes =
                    (app.store.data.settings.focus_minutes + d).clamp(5, 120);
            }
            SettingAction::StepShortBreak(d) => {
                app.store.data.settings.short_break_minutes =
                    (app.store.data.settings.short_break_minutes + d).clamp(1, 30);
            }
            SettingAction::StepLongBreak(d) => {
                app.store.data.settings.long_break_minutes =
                    (app.store.data.settings.long_break_minutes + d).clamp(5, 60);
            }
            SettingAction::StepSessionsPerCycle(d) => {
                app.store.data.settings.sessions_per_cycle =
                    (app.store.data.settings.sessions_per_cycle + d).clamp(2, 8);
            }
            SettingAction::StepFocusGoal(d) => {
                app.store.data.settings.focus_goal_minutes =
                    (app.store.data.settings.focus_goal_minutes + d).clamp(15, 600);
            }
            SettingAction::TogglePauseAway => {
                app.store.data.settings.pause_focus_when_away =
                    !app.store.data.settings.pause_focus_when_away;
            }
            SettingAction::StepWaterGoal(d) => {
                app.store.data.water.goal_ml = (app.store.data.water.goal_ml + d).clamp(500, 5000);
            }
            SettingAction::StepWaterCup(d) => {
                app.store.data.water.cup_ml = (app.store.data.water.cup_ml + d).clamp(50, 1000);
            }
            SettingAction::StepWaterReminder(d) => {
                app.store.data.water.reminder_minutes =
                    (app.store.data.water.reminder_minutes + d).clamp(15, 240);
            }
            SettingAction::ToggleCompanion => {
                app.store.data.settings.companion_enabled =
                    !app.store.data.settings.companion_enabled;
            }
            SettingAction::StepCompanionIdle(d) => {
                app.store.data.settings.companion_idle_minutes =
                    (app.store.data.settings.companion_idle_minutes + d).clamp(1, 30);
            }
            SettingAction::StepCompanionSleep(d) => {
                app.store.data.settings.companion_sleep_minutes =
                    (app.store.data.settings.companion_sleep_minutes + d).clamp(2, 120);
            }
            SettingAction::ToggleAwaySummary => {
                app.store.data.settings.away_summary_enabled =
                    !app.store.data.settings.away_summary_enabled;
            }
            SettingAction::ToggleAgent(agent) => {
                let setup = AgentSetup::for_this_user();
                let cur = setup.status(agent);
                if cur != AgentStatus::OnByPlugin {
                    let next = cur != AgentStatus::On;
                    if setup.set(agent, next).is_ok()
                        && matches!(agent, "codex" | "claude")
                        && next
                        && AgentSetup::has_cli()
                    {
                        let dir = AgentSetup::cli_dir();
                        if !UserPath::contains(&dir) {
                            UserPath::set(&dir, true);
                        }
                    }
                    if agent == "copilot" {
                        let enabled = setup.status("copilot") == AgentStatus::On;
                        apply_copilot_hooks_state(&mut app, enabled, Some(&st.factories));
                        notify_host = true;
                    }
                }
                st.cached_agents = CachedAgentStatus::load();
                changed = false;
            }
            SettingAction::ToggleCliPath => {
                if AgentSetup::has_cli() {
                    let dir = AgentSetup::cli_dir();
                    UserPath::set(&dir, !UserPath::contains(&dir));
                }
                st.cached_agents = CachedAgentStatus::load();
                changed = false;
            }
            SettingAction::OpenGoogleDataFolder | SettingAction::OpenDataFolder => {
                let dir = AppPaths::data_dir();
                let _ = std::fs::create_dir_all(&dir);
                NotchApp::open_local_path(&dir.to_string_lossy());
                changed = false;
            }
            SettingAction::OpenLogsFolder => {
                let dir = AppPaths::logs_dir();
                let _ = std::fs::create_dir_all(&dir);
                NotchApp::open_local_path(&dir.to_string_lossy());
                changed = false;
            }
            SettingAction::CopyDiagnostics => {
                let g_status = if st.cached_google.signed_in {
                    "connected"
                } else {
                    "disconnected"
                };
                let txt = diagnostics_summary(&app.store.data.settings, g_status);
                copy_text_to_clipboard(&txt);
                changed = false;
            }
        }
        if changed {
            app.store.save_now();
            let settings_copy = app.store.data.settings.clone();
            app.focus.apply_settings(&settings_copy);
            app.update_companion();
            app.update_targets(Some(&st.factories));
            notify_host = true;
        }
    }
    if notify_host {
        Some(Rc::clone(&st.on_changed))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_copilot_hooks_state_marks_dirty_and_updates_flag() {
        let mut app = NotchApp::new(None, None, None, None);
        app.dirty = false;
        app.copilot_hooks_on = false;
        app.store.data.settings.copilot_hooks_initialized = false;

        apply_copilot_hooks_state(&mut app, true, None);
        assert!(app.copilot_hooks_on);
        assert!(app.store.data.settings.copilot_hooks_initialized);
        assert!(app.dirty);

        app.dirty = false;
        apply_copilot_hooks_state(&mut app, false, None);
        assert!(!app.copilot_hooks_on);
        assert!(app.dirty);
    }
}
