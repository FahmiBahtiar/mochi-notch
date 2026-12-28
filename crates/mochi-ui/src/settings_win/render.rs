use std::rc::Rc;

use mochi_winrt::paths::AppPaths;
use mochi_winrt::strings::{Language, fmt1};

use crate::d2d::{FontKind, HAlign, RectF, TextStyle, VAlign};
use crate::theme::{
    HAIRLINE, HOVER_FILL, RECESSED_BG, SIGNAL_AMBER, TEXT_HINT, TEXT_PLACEHOLDER, TEXT_PRIMARY,
    WARNING_BRUSH, WINDOW_BG,
};

use super::SettingsState;
use super::actions::SettingAction;
use super::header::{draw_preview_bento, draw_top_bar, draw_welcome_card};
use super::sections::{begin_section, draw_lower_sections};
use super::widgets::{
    ROW_SINGLE_H, draw_card_frame, draw_pill_btn_at, draw_pill_row, draw_stepper_row,
    draw_switch_row, switch_row_height,
};

pub(super) fn draw_settings(st: &mut SettingsState, w: f32, h: f32) {
    st.hits.clear();
    st.section_ys.clear();
    st.surface.fill_rect(0.0, 0.0, w, h, WINDOW_BG);

    let app_rc = Rc::clone(&st.app);
    let Ok(app) = app_rc.try_borrow() else {
        return;
    };
    let s = app.lang.strings();
    let set = &app.store.data.settings;
    let water = &app.store.data.water;

    // Top Bar (y = 0 .. 56): Brand + Top Pill Navigation Bar
    let top_h = 56.0_f32;
    st.view_top = top_h;
    st.view_bottom = h;
    draw_top_bar(st, s, w, top_h);

    // Scrollable Content Area (x = 24 .. w - 24, y = top_h .. h)
    let cx = 24.0;
    let cw = (w - 48.0).max(320.0);
    st.surface.push_clip(cx, top_h, cw, (h - top_h).max(40.0));
    let mut y = top_h + 18.0 - st.scroll_y;

    draw_preview_bento(st, cx, cw, &mut y);

    if st.show_welcome {
        draw_welcome_card(
            st,
            s,
            water.reminders_enabled,
            set.update_check_enabled,
            cx,
            cw,
            &mut y,
        );
    }

    // 0. General
    begin_section(st, s.settings_general, cx, cw, &mut y);
    let lang_lbl = match set.language.as_deref() {
        Some("en") => "English".to_string(),
        Some("id") | Some("id-ID") => "Bahasa Indonesia".to_string(),
        _ => fmt1(
            s.settings_language_auto,
            if Language::detect_windows() == Language::Id {
                "Bahasa Indonesia"
            } else {
                "English"
            },
        ),
    };
    let mon_lbl = st.cached_monitor_label.clone();
    let autostart_on = st.cached_autostart;
    let gen_rows = [
        ROW_SINGLE_H,
        ROW_SINGLE_H,
        ROW_SINGLE_H,
        switch_row_height(st, cw, Some(s.settings_hotkey_hint)),
        switch_row_height(st, cw, Some(s.settings_jump_hotkey_hint)),
        switch_row_height(st, cw, Some(s.settings_mic_hotkey_hint)),
        ROW_SINGLE_H,
        switch_row_height(st, cw, Some(s.settings_hide_from_capture_hint)),
        ROW_SINGLE_H,
        switch_row_height(st, cw, Some(s.settings_calm_motion_hint)),
    ];
    let gen_h = draw_card_frame(st, cx, y, cw, &gen_rows, 0.0, false);
    let mut ry = y + 6.0;
    draw_pill_row(
        st,
        RectF::new(cx + 18.0, ry, cw - 36.0, gen_rows[0]),
        s.settings_language,
        &lang_lbl,
        SettingAction::CycleLanguage,
    );
    ry += gen_rows[0];
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, ry, cw - 36.0, gen_rows[1]),
        s.settings_start_with_windows,
        None,
        autostart_on,
        SettingAction::ToggleAutostart,
    );
    ry += gen_rows[1];
    draw_pill_row(
        st,
        RectF::new(cx + 18.0, ry, cw - 36.0, gen_rows[2]),
        s.settings_display,
        &mon_lbl,
        SettingAction::CycleMonitor,
    );
    ry += gen_rows[2];
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, ry, cw - 36.0, gen_rows[3]),
        s.settings_hotkey,
        Some(s.settings_hotkey_hint),
        set.hotkey_enabled,
        SettingAction::ToggleHotkey,
    );
    ry += gen_rows[3];
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, ry, cw - 36.0, gen_rows[4]),
        s.settings_jump_hotkey,
        Some(s.settings_jump_hotkey_hint),
        set.jump_hotkey_enabled,
        SettingAction::ToggleJumpHotkey,
    );
    ry += gen_rows[4];
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, ry, cw - 36.0, gen_rows[5]),
        s.settings_mic_hotkey,
        Some(s.settings_mic_hotkey_hint),
        set.mic_hotkey_enabled,
        SettingAction::ToggleMicHotkey,
    );
    ry += gen_rows[5];
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, ry, cw - 36.0, gen_rows[6]),
        s.settings_hide_in_fullscreen,
        None,
        set.hide_in_fullscreen,
        SettingAction::ToggleHideFullscreen,
    );
    ry += gen_rows[6];
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, ry, cw - 36.0, gen_rows[7]),
        s.settings_hide_from_capture,
        Some(s.settings_hide_from_capture_hint),
        set.hide_from_capture,
        SettingAction::ToggleHideCapture,
    );
    ry += gen_rows[7];
    draw_stepper_row(
        st,
        RectF::new(cx + 18.0, ry, cw - 36.0, gen_rows[8]),
        s.settings_hover_delay,
        &format!("{} ms", set.hover_delay_ms),
        SettingAction::StepHoverDelay(-20),
        SettingAction::StepHoverDelay(20),
    );
    ry += gen_rows[8];
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, ry, cw - 36.0, gen_rows[9]),
        s.settings_calm_motion,
        Some(s.settings_calm_motion_hint),
        set.calm_motion,
        SettingAction::ToggleCalmMotion,
    );
    y += gen_h + 8.0;

    // 1. Updates
    begin_section(st, s.settings_updates, cx, cw, &mut y);
    let mut upd_rows = vec![
        switch_row_height(st, cw, Some(s.settings_update_check_hint)),
        switch_row_height(st, cw, Some(s.settings_auto_update_hint)),
        ROW_SINGLE_H,
    ];
    if app.update_available.is_some() {
        upd_rows.push(ROW_SINGLE_H);
    }
    let upd_extra = if app.update_error.is_some() {
        30.0
    } else {
        0.0
    };
    let upd_h = draw_card_frame(st, cx, y, cw, &upd_rows, upd_extra, false);
    let mut uy = y + 6.0;
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, uy, cw - 36.0, upd_rows[0]),
        s.settings_update_check,
        Some(s.settings_update_check_hint),
        set.update_check_enabled,
        SettingAction::ToggleUpdateCheck,
    );
    uy += upd_rows[0];
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, uy, cw - 36.0, upd_rows[1]),
        s.settings_auto_update,
        Some(s.settings_auto_update_hint),
        set.auto_update_enabled,
        SettingAction::ToggleAutoUpdate,
    );
    uy += upd_rows[1];
    draw_pill_row(
        st,
        RectF::new(cx + 18.0, uy, cw - 36.0, upd_rows[2]),
        &fmt1(s.settings_this_version, env!("CARGO_PKG_VERSION")),
        if app.update_checking {
            s.settings_checking
        } else {
            s.settings_check_now
        },
        SettingAction::CheckUpdatesNow,
    );
    uy += upd_rows[2];
    if let Some(ref avail) = app.update_available {
        draw_pill_row(
            st,
            RectF::new(cx + 18.0, uy, cw - 36.0, ROW_SINGLE_H),
            &fmt1(s.settings_update_available, avail),
            if app.update_installing {
                s.settings_updating
            } else {
                s.settings_update_now
            },
            SettingAction::InstallUpdate,
        );
        uy += ROW_SINGLE_H;
    }
    if let Some(ref err) = app.update_error {
        st.surface.draw_text(
            &st.factories,
            err,
            RectF::new(cx + 18.0, uy + 2.0, cw - 36.0, 24.0),
            TextStyle::new(FontKind::Ui, 12.0, WARNING_BRUSH)
                .align(HAlign::Left, VAlign::Center)
                .ellipsis(),
        );
    }
    y += upd_h + 8.0;

    // 2. Media
    begin_section(st, s.settings_media, cx, cw, &mut y);
    let media_rows = [
        switch_row_height(st, cw, Some(s.settings_lyrics_hint)),
        switch_row_height(st, cw, Some(s.settings_accent_hint)),
    ];
    let media_h = draw_card_frame(st, cx, y, cw, &media_rows, 0.0, false);
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, y + 6.0, cw - 36.0, media_rows[0]),
        s.settings_lyrics,
        Some(s.settings_lyrics_hint),
        set.lyrics_enabled,
        SettingAction::ToggleLyrics,
    );
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, y + 6.0 + media_rows[0], cw - 36.0, media_rows[1]),
        s.settings_accent,
        Some(s.settings_accent_hint),
        set.use_artwork_accent,
        SettingAction::ToggleAccent,
    );
    y += media_h + 8.0;

    // 3. Google
    begin_section(st, "Google", cx, cw, &mut y);
    let configured = st.cached_google.configured;
    let signed_in = st.cached_google.signed_in;
    let has_cal = st.cached_google.has_cal;
    let email = st.cached_google.email.clone();
    let connecting = st.google_cancel.is_some();
    let (g_btn, g_act) = if connecting {
        (s.common_cancel, SettingAction::GoogleCancel)
    } else if signed_in {
        (
            s.google_disconnect,
            SettingAction::GoogleConnectOrDisconnect,
        )
    } else {
        (s.google_connect, SettingAction::GoogleConnectOrDisconnect)
    };
    let status_line: Option<(String, bool)> = if connecting {
        Some((s.google_continue_in_browser.to_string(), false))
    } else if let Some((ref msg, is_err)) = st.google_status {
        Some((msg.clone(), is_err))
    } else if !configured {
        Some((
            format!(
                "{} ({})",
                s.google_not_configured,
                AppPaths::data_dir().display()
            ),
            false,
        ))
    } else if signed_in && !email.is_empty() {
        Some((fmt1(s.google_connected_as, &email), false))
    } else {
        Some((s.google_intro.to_string(), false))
    };
    let g_rows = [
        ROW_SINGLE_H,
        ROW_SINGLE_H,
        ROW_SINGLE_H,
        switch_row_height(st, cw, Some(s.settings_next_event_compact_hint)),
        ROW_SINGLE_H,
    ];
    let extra_h = if status_line.is_some() { 52.0 } else { 0.0 };
    let g_h = draw_card_frame(st, cx, y, cw, &g_rows, extra_h, true);
    let mut gy = y + 6.0;
    draw_pill_row(
        st,
        RectF::new(cx + 18.0, gy, cw - 36.0, g_rows[0]),
        s.google_account,
        g_btn,
        g_act,
    );
    gy += g_rows[0];
    let cal_btn = if has_cal { "Allowed" } else { s.settings_allow };
    draw_pill_row(
        st,
        RectF::new(cx + 18.0, gy, cw - 36.0, g_rows[1]),
        s.settings_calendar,
        cal_btn,
        SettingAction::CalendarAllow,
    );
    gy += g_rows[1];
    draw_stepper_row(
        st,
        RectF::new(cx + 18.0, gy, cw - 36.0, g_rows[2]),
        s.settings_remind_before,
        &format!("{} min", set.calendar_reminder_minutes),
        SettingAction::StepCalendarReminder(-1),
        SettingAction::StepCalendarReminder(1),
    );
    gy += g_rows[2];
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, gy, cw - 36.0, g_rows[3]),
        s.settings_next_event_compact,
        Some(s.settings_next_event_compact_hint),
        set.calendar_in_compact,
        SettingAction::ToggleCalendarCompact,
    );
    gy += g_rows[3];
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, gy, cw - 36.0, g_rows[4]),
        s.settings_tasks,
        None,
        set.tasks_sync_enabled,
        SettingAction::TasksAllowOrToggle,
    );
    gy += g_rows[4];
    if let Some((msg, is_err)) = status_line {
        let open_btn_w = if !configured {
            (st.factories
                .measure_text(
                    s.settings_open_data_folder,
                    200.0,
                    TextStyle::measure(FontKind::Ui, 12.0),
                )
                .0
                + 28.0)
                .clamp(96.0, 200.0)
        } else {
            0.0
        };
        let gap = if !configured { 12.0 } else { 0.0 };
        st.surface.draw_text(
            &st.factories,
            &msg,
            RectF::new(
                cx + 18.0,
                gy + 4.0,
                (cw - 36.0 - open_btn_w - gap).max(80.0),
                44.0,
            ),
            TextStyle::new(
                FontKind::Ui,
                12.0,
                if is_err { WARNING_BRUSH } else { TEXT_HINT },
            )
            .align(HAlign::Left, VAlign::Center)
            .wrap(),
        );
        if !configured {
            draw_pill_btn_at(
                st,
                RectF::new(cx + cw - 18.0 - open_btn_w, gy + 12.0, open_btn_w, 28.0),
                s.settings_open_data_folder,
                SettingAction::OpenGoogleDataFolder,
            );
        }
    }
    y += g_h + 8.0;

    // 4. Weather
    begin_section(st, s.settings_weather, cx, cw, &mut y);
    let place_lbl = set.weather_place.as_deref().unwrap_or("—");
    let res_h = (app.weather_places.len().min(4) as f32) * 40.0;
    let w_rows = [
        switch_row_height(st, cw, Some(s.settings_show_weather_hint)),
        ROW_SINGLE_H,
        ROW_SINGLE_H + res_h,
        switch_row_height(st, cw, Some(s.settings_rain_alerts_hint)),
    ];
    let w_h = draw_card_frame(st, cx, y, cw, &w_rows, 0.0, false);
    let mut wy = y + 6.0;
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, wy, cw - 36.0, w_rows[0]),
        s.settings_show_weather,
        Some(s.settings_show_weather_hint),
        set.weather_enabled,
        SettingAction::ToggleWeather,
    );
    wy += w_rows[0];
    draw_pill_row(
        st,
        RectF::new(cx + 18.0, wy, cw - 36.0, w_rows[1]),
        place_lbl,
        s.settings_use_my_location,
        SettingAction::LocateWeather,
    );
    wy += w_rows[1];
    let sbx = cx + 18.0;
    let sby = wy + 8.0;
    let sbw = cw - 130.0;
    let sb_rect = RectF::new(sbx, sby, sbw, 32.0);
    st.surface.fill_rounded_rect(sb_rect, 16.0, RECESSED_BG);
    st.surface.draw_rounded_rect(
        sb_rect,
        16.0,
        if st.weather_focused {
            SIGNAL_AMBER
        } else {
            HAIRLINE
        },
        1.0,
        None,
    );
    st.hits.push((sb_rect, SettingAction::FocusWeatherSearch));
    let q_txt = if st.weather_query.is_empty() {
        s.settings_city_search
    } else {
        &st.weather_query
    };
    st.surface.draw_text(
        &st.factories,
        q_txt,
        RectF::new(sbx + 14.0, sby, sbw - 28.0, 32.0),
        TextStyle::new(
            FontKind::Ui,
            13.0,
            if st.weather_query.is_empty() {
                TEXT_PLACEHOLDER
            } else {
                TEXT_PRIMARY
            },
        )
        .align(HAlign::Left, VAlign::Center)
        .ellipsis(),
    );
    draw_pill_btn_at(
        st,
        RectF::new(sbx + sbw + 8.0, sby + 2.0, 86.0, 28.0),
        if app.weather_searching {
            s.settings_searching
        } else {
            s.settings_search
        },
        SettingAction::SearchWeather,
    );
    for (pi, place) in app.weather_places.iter().take(4).enumerate() {
        let py = wy + 46.0 + (pi as f32) * 40.0;
        let row_rect = RectF::new(sbx, py, cw - 36.0, 36.0);
        let act = SettingAction::PickWeatherPlace(pi);
        if st.hover_action.as_ref() == Some(&act) {
            st.surface.fill_rounded_rect(row_rect, 10.0, HOVER_FILL);
        }
        st.surface.draw_text(
            &st.factories,
            &format!("{} — {}", place.name, place.detail),
            RectF::new(sbx + 10.0, py, cw - 56.0, 36.0),
            TextStyle::new(FontKind::Ui, 12.0, TEXT_PRIMARY)
                .align(HAlign::Left, VAlign::Center)
                .ellipsis(),
        );
        st.hits.push((row_rect, act));
    }
    wy += w_rows[2];
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, wy, cw - 36.0, w_rows[3]),
        s.settings_rain_alerts,
        Some(s.settings_rain_alerts_hint),
        set.weather_rain_alerts,
        SettingAction::ToggleRainAlerts,
    );
    y += w_h + 8.0;

    draw_lower_sections(st, s, set, water, cx, cw, &mut y);

    st.max_scroll = (y + st.scroll_y - h).max(0.0);
    st.hits.retain_mut(|(r, act)| {
        if matches!(act, SettingAction::Nav(_)) {
            return true;
        }
        let top = r.y.max(top_h);
        let bot = (r.y + r.h).min(h);
        if bot <= top {
            false
        } else {
            r.y = top;
            r.h = bot - top;
            true
        }
    });
    st.surface.pop_clip();
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::mpsc;

    use mochi_winrt::agent_setup::AgentStatus;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::HICON;

    use super::*;
    use crate::d2d::{D2dFactories, D2dSurface};
    use crate::settings_win::{CachedAgentStatus, CachedGoogleStatus};
    use crate::state::NotchApp;

    #[test]
    fn offscreen_d2d_renders_settings_window_top_nav_and_sections() {
        // SAFETY: Initializing COM STA for WIC factory in unit test.
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            );
        }
        let factories = Rc::new(D2dFactories::new().expect("D2D factories"));
        let surface = D2dSurface::new(&factories, 940, 780, 1.0).expect("D2D surface");
        let app = Rc::new(RefCell::new(NotchApp::new(None, None, None, None)));
        let (async_tx, async_rx) = mpsc::sync_channel(4);
        let mut st = SettingsState {
            app,
            factories,
            surface,
            hwnd: HWND::default(),
            scroll_y: 0.0,
            max_scroll: 0.0,
            view_top: 56.0,
            view_bottom: 780.0,
            show_welcome: true,
            active_section: 0,
            section_ys: Vec::new(),
            weather_query: String::new(),
            weather_focused: false,
            hover_action: None,
            hits: Vec::new(),
            google_rx: None,
            google_cancel: None,
            google_status: None,
            async_tx,
            async_rx,
            cached_google: CachedGoogleStatus::default(),
            cached_agents: CachedAgentStatus {
                copilot: AgentStatus::Off,
                claude: AgentStatus::Off,
                cursor: AgentStatus::Off,
                codex: AgentStatus::Off,
                antigravity: AgentStatus::Off,
                on_path: false,
            },
            cached_autostart: false,
            cached_monitor_label: "Primary".to_string(),
            icon_big: HICON::default(),
            icon_small: HICON::default(),
            on_changed: Rc::new(|| {}),
        };
        assert!(st.surface.begin_draw());
        draw_settings(&mut st, 940.0, 780.0);
        st.surface.end_draw();
        assert_eq!(st.section_ys.len(), 11);
        assert!(st.max_scroll > 0.0);
        let nav_hits: Vec<RectF> = st
            .hits
            .iter()
            .filter_map(|(r, a)| matches!(a, SettingAction::Nav(_)).then_some(*r))
            .collect();
        assert_eq!(nav_hits.len(), 11);
        for r in &nav_hits {
            assert!(r.x >= 140.0 && r.x + r.w <= 940.0 - 24.0 + 0.5);
        }

        // Narrower window and Indonesian labels must still keep all nav pills inside bounds.
        st.app.borrow_mut().lang = Language::Id;
        st.surface.ensure_size(820, 760, 1.0);
        assert!(st.surface.begin_draw());
        draw_settings(&mut st, 820.0, 760.0);
        st.surface.end_draw();
        for (r, a) in &st.hits {
            if matches!(a, SettingAction::Nav(_)) {
                assert!(r.x + r.w <= 820.0 - 24.0 + 0.5);
            }
        }
    }
}
