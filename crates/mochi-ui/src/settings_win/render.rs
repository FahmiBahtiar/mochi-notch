use std::rc::Rc;

use mochi_winrt::paths::AppPaths;
use mochi_winrt::strings::{Language, fmt1};

use crate::d2d::{FontKind, HAlign, VAlign};
use crate::render::RectF;
use crate::theme::{
    CARD_BG, DIVIDER, SELECTED_FILL, SUBTLE_FILL, TEXT_HINT, TEXT_PLACEHOLDER, TEXT_PRIMARY,
    TEXT_SECONDARY, WARNING_BRUSH, WINDOW_BG,
};

use super::SettingsState;
use super::actions::SettingAction;
use super::sections::{begin_section, draw_lower_sections};
use super::widgets::{draw_pill_btn_at, draw_pill_row, draw_stepper_row, draw_switch_row};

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

    // Sidebar (190px wide)
    st.surface.draw_text(
        &st.factories,
        "Mochi",
        34.0,
        22.0,
        140.0,
        28.0,
        FontKind::Display,
        20.0,
        true,
        TEXT_PRIMARY,
        HAlign::Left,
        VAlign::Center,
        false,
        false,
        false,
        false,
    );
    let ver = fmt1(s.settings_version, env!("CARGO_PKG_VERSION"));
    st.surface.draw_text(
        &st.factories,
        &ver,
        22.0,
        54.0,
        156.0,
        32.0,
        FontKind::Ui,
        11.0,
        false,
        TEXT_HINT,
        HAlign::Left,
        VAlign::Top,
        false,
        true,
        false,
        false,
    );

    let nav_titles = [
        s.settings_general,
        s.settings_updates,
        s.settings_media,
        "Google",
        s.settings_weather,
        s.settings_notices,
        s.settings_activities,
        s.settings_focus,
        s.settings_water,
        "Mochi",
        s.settings_agents,
    ];
    for (i, title) in nav_titles.iter().enumerate() {
        let ny = 104.0 + (i as f32) * 34.0;
        let active = st.active_section == i;
        let hovered = st.hover_action.as_ref() == Some(&SettingAction::Nav(i));
        if active {
            st.surface
                .fill_rounded_rect(18.0, ny, 164.0, 30.0, 8.0, 8.0, SELECTED_FILL);
        } else if hovered {
            st.surface
                .fill_rounded_rect(18.0, ny, 164.0, 30.0, 8.0, 8.0, SUBTLE_FILL);
        }
        st.surface.draw_text(
            &st.factories,
            title,
            30.0,
            ny,
            140.0,
            30.0,
            FontKind::Ui,
            13.0,
            false,
            if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
            HAlign::Left,
            VAlign::Center,
            false,
            false,
            true,
            false,
        );
        st.hits.push((
            RectF {
                x: 18.0,
                y: ny,
                w: 164.0,
                h: 30.0,
            },
            SettingAction::Nav(i),
        ));
    }

    // Content area (x = 202 .. w - 28)
    let cx = 202.0;
    let cw = (w - cx - 28.0).max(200.0);
    st.surface.push_clip(cx, 0.0, cw, h);
    let mut y = 22.0 - st.scroll_y;

    if st.show_welcome {
        let card_y = y;
        let card_h = 260.0;
        st.surface
            .fill_rounded_rect(cx, card_y, cw, card_h, 12.0, 12.0, CARD_BG);
        st.surface.draw_text(
            &st.factories,
            s.welcome_title,
            cx + 18.0,
            card_y + 14.0,
            cw - 36.0,
            24.0,
            FontKind::Display,
            18.0,
            false,
            TEXT_PRIMARY,
            HAlign::Left,
            VAlign::Top,
            false,
            false,
            false,
            false,
        );
        for (ti, tip) in [
            s.welcome_tip1,
            s.welcome_tip2,
            s.welcome_tip3,
            s.welcome_tip4,
        ]
        .iter()
        .enumerate()
        {
            st.surface.draw_text(
                &st.factories,
                tip,
                cx + 18.0,
                card_y + 44.0 + (ti as f32) * 20.0,
                cw - 36.0,
                18.0,
                FontKind::Ui,
                13.0,
                false,
                TEXT_HINT,
                HAlign::Left,
                VAlign::Top,
                false,
                false,
                true,
                false,
            );
        }
        draw_switch_row(
            st,
            cx + 18.0,
            card_y + 130.0,
            cw - 36.0,
            s.welcome_water,
            Some(s.welcome_water_hint),
            water.reminders_enabled,
            SettingAction::ToggleWaterReminders,
        );
        st.surface
            .fill_rect(cx + 18.0, card_y + 180.0, cw - 36.0, 1.0, DIVIDER);
        draw_switch_row(
            st,
            cx + 18.0,
            card_y + 182.0,
            cw - 36.0,
            s.settings_update_check,
            Some(s.welcome_updates_hint),
            set.update_check_enabled,
            SettingAction::ToggleUpdateCheck,
        );
        draw_pill_row(
            st,
            cx + 18.0,
            card_y + 226.0,
            cw - 36.0,
            s.welcome_google,
            s.welcome_done,
            SettingAction::WelcomeDone,
        );
        y += card_h + 12.0;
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
    let gen_h = 10.0 * 52.0 + 12.0;
    st.surface
        .fill_rounded_rect(cx, y, cw, gen_h, 12.0, 12.0, CARD_BG);
    let mut ry = y + 6.0;
    draw_pill_row(
        st,
        cx + 18.0,
        ry,
        cw - 36.0,
        s.settings_language,
        &lang_lbl,
        SettingAction::CycleLanguage,
    );
    ry += 52.0;
    draw_switch_row(
        st,
        cx + 18.0,
        ry,
        cw - 36.0,
        s.settings_start_with_windows,
        None,
        autostart_on,
        SettingAction::ToggleAutostart,
    );
    ry += 52.0;
    draw_pill_row(
        st,
        cx + 18.0,
        ry,
        cw - 36.0,
        s.settings_display,
        &mon_lbl,
        SettingAction::CycleMonitor,
    );
    ry += 52.0;
    draw_switch_row(
        st,
        cx + 18.0,
        ry,
        cw - 36.0,
        s.settings_hotkey,
        Some(s.settings_hotkey_hint),
        set.hotkey_enabled,
        SettingAction::ToggleHotkey,
    );
    ry += 52.0;
    draw_switch_row(
        st,
        cx + 18.0,
        ry,
        cw - 36.0,
        s.settings_jump_hotkey,
        Some(s.settings_jump_hotkey_hint),
        set.jump_hotkey_enabled,
        SettingAction::ToggleJumpHotkey,
    );
    ry += 52.0;
    draw_switch_row(
        st,
        cx + 18.0,
        ry,
        cw - 36.0,
        s.settings_mic_hotkey,
        Some(s.settings_mic_hotkey_hint),
        set.mic_hotkey_enabled,
        SettingAction::ToggleMicHotkey,
    );
    ry += 52.0;
    draw_switch_row(
        st,
        cx + 18.0,
        ry,
        cw - 36.0,
        s.settings_hide_in_fullscreen,
        None,
        set.hide_in_fullscreen,
        SettingAction::ToggleHideFullscreen,
    );
    ry += 52.0;
    draw_switch_row(
        st,
        cx + 18.0,
        ry,
        cw - 36.0,
        s.settings_hide_from_capture,
        Some(s.settings_hide_from_capture_hint),
        set.hide_from_capture,
        SettingAction::ToggleHideCapture,
    );
    ry += 52.0;
    draw_stepper_row(
        st,
        cx + 18.0,
        ry,
        cw - 36.0,
        s.settings_hover_delay,
        &format!("{} ms", set.hover_delay_ms),
        SettingAction::StepHoverDelay(-20),
        SettingAction::StepHoverDelay(20),
    );
    ry += 52.0;
    draw_switch_row(
        st,
        cx + 18.0,
        ry,
        cw - 36.0,
        s.settings_calm_motion,
        Some(s.settings_calm_motion_hint),
        set.calm_motion,
        SettingAction::ToggleCalmMotion,
    );
    y += gen_h + 8.0;

    // 1. Updates
    begin_section(st, s.settings_updates, cx, cw, &mut y);
    let upd_h = 168.0
        + if app.update_available.is_some() {
            52.0
        } else {
            0.0
        }
        + if app.update_error.is_some() {
            28.0
        } else {
            0.0
        };
    st.surface
        .fill_rounded_rect(cx, y, cw, upd_h, 12.0, 12.0, CARD_BG);
    draw_switch_row(
        st,
        cx + 18.0,
        y + 6.0,
        cw - 36.0,
        s.settings_update_check,
        Some(s.settings_update_check_hint),
        set.update_check_enabled,
        SettingAction::ToggleUpdateCheck,
    );
    draw_switch_row(
        st,
        cx + 18.0,
        y + 58.0,
        cw - 36.0,
        s.settings_auto_update,
        Some(s.settings_auto_update_hint),
        set.auto_update_enabled,
        SettingAction::ToggleAutoUpdate,
    );
    draw_pill_row(
        st,
        cx + 18.0,
        y + 110.0,
        cw - 36.0,
        &fmt1(s.settings_this_version, env!("CARGO_PKG_VERSION")),
        if app.update_checking {
            s.settings_checking
        } else {
            s.settings_check_now
        },
        SettingAction::CheckUpdatesNow,
    );
    let mut err_y = y + 162.0;
    if let Some(ref avail) = app.update_available {
        draw_pill_row(
            st,
            cx + 18.0,
            y + 162.0,
            cw - 36.0,
            &fmt1(s.settings_update_available, avail),
            if app.update_installing {
                s.settings_updating
            } else {
                s.settings_update_now
            },
            SettingAction::InstallUpdate,
        );
        err_y += 52.0;
    }
    if let Some(ref err) = app.update_error {
        st.surface.draw_text(
            &st.factories,
            err,
            cx + 18.0,
            err_y,
            cw - 36.0,
            24.0,
            FontKind::Ui,
            12.0,
            false,
            WARNING_BRUSH,
            HAlign::Left,
            VAlign::Center,
            false,
            false,
            true,
            false,
        );
    }
    y += upd_h + 8.0;

    // 2. Media
    begin_section(st, s.settings_media, cx, cw, &mut y);
    st.surface
        .fill_rounded_rect(cx, y, cw, 116.0, 12.0, 12.0, CARD_BG);
    draw_switch_row(
        st,
        cx + 18.0,
        y + 6.0,
        cw - 36.0,
        s.settings_lyrics,
        Some(s.settings_lyrics_hint),
        set.lyrics_enabled,
        SettingAction::ToggleLyrics,
    );
    draw_switch_row(
        st,
        cx + 18.0,
        y + 58.0,
        cw - 36.0,
        s.settings_accent,
        Some(s.settings_accent_hint),
        set.use_artwork_accent,
        SettingAction::ToggleAccent,
    );
    y += 124.0;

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
    let extra_h = if status_line.is_some() { 52.0 } else { 0.0 };
    let g_h = 272.0 + extra_h;
    st.surface
        .fill_rounded_rect(cx, y, cw, g_h, 12.0, 12.0, CARD_BG);
    draw_pill_row(
        st,
        cx + 18.0,
        y + 6.0,
        cw - 36.0,
        s.google_account,
        g_btn,
        g_act,
    );
    let cal_btn = if has_cal { "✓" } else { s.settings_allow };
    draw_pill_row(
        st,
        cx + 18.0,
        y + 58.0,
        cw - 36.0,
        s.settings_calendar,
        cal_btn,
        SettingAction::CalendarAllow,
    );
    draw_stepper_row(
        st,
        cx + 18.0,
        y + 110.0,
        cw - 36.0,
        s.settings_remind_before,
        &format!("{} min", set.calendar_reminder_minutes),
        SettingAction::StepCalendarReminder(-1),
        SettingAction::StepCalendarReminder(1),
    );
    draw_switch_row(
        st,
        cx + 18.0,
        y + 162.0,
        cw - 36.0,
        s.settings_next_event_compact,
        Some(s.settings_next_event_compact_hint),
        set.calendar_in_compact,
        SettingAction::ToggleCalendarCompact,
    );
    draw_switch_row(
        st,
        cx + 18.0,
        y + 214.0,
        cw - 36.0,
        s.settings_tasks,
        None,
        set.tasks_sync_enabled,
        SettingAction::TasksAllowOrToggle,
    );
    if let Some((msg, is_err)) = status_line {
        let sy = y + 266.0;
        let btn_w = if !configured { 144.0 } else { 0.0 };
        st.surface.draw_text(
            &st.factories,
            &msg,
            cx + 18.0,
            sy,
            (cw - 36.0 - btn_w - 8.0).max(80.0),
            44.0,
            FontKind::Ui,
            12.0,
            false,
            if is_err { WARNING_BRUSH } else { TEXT_HINT },
            HAlign::Left,
            VAlign::Center,
            false,
            true,
            false,
            false,
        );
        if !configured {
            draw_pill_btn_at(
                st,
                cx + cw - 18.0 - 136.0,
                sy + 8.0,
                136.0,
                28.0,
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
    let w_h = 220.0 + res_h;
    st.surface
        .fill_rounded_rect(cx, y, cw, w_h, 12.0, 12.0, CARD_BG);
    draw_switch_row(
        st,
        cx + 18.0,
        y + 6.0,
        cw - 36.0,
        s.settings_show_weather,
        Some(s.settings_show_weather_hint),
        set.weather_enabled,
        SettingAction::ToggleWeather,
    );
    draw_pill_row(
        st,
        cx + 18.0,
        y + 58.0,
        cw - 36.0,
        place_lbl,
        s.settings_use_my_location,
        SettingAction::LocateWeather,
    );
    let sbx = cx + 18.0;
    let sby = y + 114.0;
    let sbw = cw - 130.0;
    st.surface
        .fill_rounded_rect(sbx, sby, sbw, 32.0, 10.0, 10.0, SUBTLE_FILL);
    st.hits.push((
        RectF {
            x: sbx,
            y: sby,
            w: sbw,
            h: 32.0,
        },
        SettingAction::FocusWeatherSearch,
    ));
    let q_txt = if st.weather_query.is_empty() {
        s.settings_city_search
    } else {
        &st.weather_query
    };
    st.surface.draw_text(
        &st.factories,
        q_txt,
        sbx + 12.0,
        sby,
        sbw - 24.0,
        32.0,
        FontKind::Ui,
        13.0,
        false,
        if st.weather_query.is_empty() {
            TEXT_PLACEHOLDER
        } else {
            TEXT_PRIMARY
        },
        HAlign::Left,
        VAlign::Center,
        false,
        false,
        true,
        false,
    );
    draw_pill_btn_at(
        st,
        sbx + sbw + 8.0,
        sby + 2.0,
        86.0,
        28.0,
        if app.weather_searching {
            s.settings_searching
        } else {
            s.settings_search
        },
        SettingAction::SearchWeather,
    );
    for (pi, place) in app.weather_places.iter().take(4).enumerate() {
        let py = sby + 38.0 + (pi as f32) * 40.0;
        st.surface.draw_text(
            &st.factories,
            &format!("{} — {}", place.name, place.detail),
            sbx + 8.0,
            py,
            cw - 52.0,
            36.0,
            FontKind::Ui,
            12.0,
            false,
            TEXT_PRIMARY,
            HAlign::Left,
            VAlign::Center,
            false,
            false,
            true,
            false,
        );
        st.hits.push((
            RectF {
                x: sbx,
                y: py,
                w: cw - 36.0,
                h: 36.0,
            },
            SettingAction::PickWeatherPlace(pi),
        ));
    }
    draw_switch_row(
        st,
        cx + 18.0,
        y + 162.0 + res_h,
        cw - 36.0,
        s.settings_rain_alerts,
        Some(s.settings_rain_alerts_hint),
        set.weather_rain_alerts,
        SettingAction::ToggleRainAlerts,
    );
    y += w_h + 8.0;

    draw_lower_sections(st, s, set, water, cx, cw, &mut y);

    st.max_scroll = (y + st.scroll_y - h).max(0.0);
    st.hits.retain_mut(|(r, _)| {
        let top = r.y.max(0.0);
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
