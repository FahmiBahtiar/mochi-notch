use mochi_winrt::agent_setup::AgentStatus;
use mochi_winrt::paths::{SettingsData, WaterData};
use mochi_winrt::strings::Strings;

use crate::d2d::{FontKind, HAlign, VAlign};
use crate::theme::{CARD_BG, TEXT_HINT};

use super::SettingsState;
use super::actions::SettingAction;
use super::widgets::{draw_pill_btn_at, draw_pill_row, draw_stepper_row, draw_switch_row};

pub(super) fn begin_section(st: &mut SettingsState, title: &str, cx: f32, cw: f32, y: &mut f32) {
    st.section_ys.push((*y + st.scroll_y - 12.0).max(0.0));
    st.surface.draw_text(
        &st.factories,
        title,
        cx + 4.0,
        *y + 14.0,
        cw - 8.0,
        18.0,
        FontKind::Ui,
        12.0,
        true,
        TEXT_HINT,
        HAlign::Left,
        VAlign::Top,
        false,
        false,
        false,
        false,
    );
    *y += 38.0;
}

pub(super) fn draw_lower_sections(
    st: &mut SettingsState,
    s: &Strings,
    set: &SettingsData,
    water: &WaterData,
    cx: f32,
    cw: f32,
    y: &mut f32,
) {
    // 5. Notices
    begin_section(st, s.settings_notices, cx, cw, y);
    let not_h = 10.0 * 52.0 + 12.0;
    st.surface
        .fill_rounded_rect(cx, *y, cw, not_h, 12.0, 12.0, CARD_BG);
    let mut ny = *y + 6.0;
    for (lbl, val, act) in [
        (
            s.settings_sounds,
            set.sounds_enabled,
            SettingAction::ToggleSounds,
        ),
        (
            s.settings_quiet_during_calls,
            set.quiet_during_calls,
            SettingAction::ToggleQuietCalls,
        ),
        (
            s.settings_hud_volume,
            set.hud_volume,
            SettingAction::ToggleHudVolume,
        ),
        (
            s.settings_hud_brightness,
            set.hud_brightness,
            SettingAction::ToggleHudBrightness,
        ),
        (
            s.settings_hud_power,
            set.hud_power,
            SettingAction::ToggleHudPower,
        ),
        (
            s.settings_hud_audio_device,
            set.hud_audio_device,
            SettingAction::ToggleHudAudioDevice,
        ),
        (
            s.settings_hud_caps_lock,
            set.hud_caps_lock,
            SettingAction::ToggleHudCapsLock,
        ),
        (
            s.settings_hud_keyboard_layout,
            set.hud_keyboard_layout,
            SettingAction::ToggleHudKeyboard,
        ),
        (
            s.settings_hud_network,
            set.hud_network,
            SettingAction::ToggleHudNetwork,
        ),
        (
            s.settings_hud_privacy,
            set.hud_privacy,
            SettingAction::ToggleHudPrivacy,
        ),
    ] {
        draw_switch_row(st, cx + 18.0, ny, cw - 36.0, lbl, None, val, act);
        ny += 52.0;
    }
    *y += not_h + 8.0;

    // 6. Activities
    begin_section(st, s.settings_activities, cx, cw, y);
    st.surface
        .fill_rounded_rect(cx, *y, cw, 64.0, 12.0, 12.0, CARD_BG);
    draw_switch_row(
        st,
        cx + 18.0,
        *y + 6.0,
        cw - 36.0,
        s.settings_activities_enabled,
        Some(s.settings_activities_hint),
        set.activities_enabled,
        SettingAction::ToggleActivities,
    );
    *y += 72.0;

    // 7. Focus
    begin_section(st, s.settings_focus, cx, cw, y);
    let foc_h = 6.0 * 52.0 + 12.0;
    st.surface
        .fill_rounded_rect(cx, *y, cw, foc_h, 12.0, 12.0, CARD_BG);
    let mut fy = *y + 6.0;
    draw_stepper_row(
        st,
        cx + 18.0,
        fy,
        cw - 36.0,
        s.settings_focus_length,
        &format!("{} min", set.focus_minutes),
        SettingAction::StepFocusMinutes(-5),
        SettingAction::StepFocusMinutes(5),
    );
    fy += 52.0;
    draw_stepper_row(
        st,
        cx + 18.0,
        fy,
        cw - 36.0,
        s.settings_short_break,
        &format!("{} min", set.short_break_minutes),
        SettingAction::StepShortBreak(-1),
        SettingAction::StepShortBreak(1),
    );
    fy += 52.0;
    draw_stepper_row(
        st,
        cx + 18.0,
        fy,
        cw - 36.0,
        s.settings_long_break,
        &format!("{} min", set.long_break_minutes),
        SettingAction::StepLongBreak(-5),
        SettingAction::StepLongBreak(5),
    );
    fy += 52.0;
    draw_stepper_row(
        st,
        cx + 18.0,
        fy,
        cw - 36.0,
        s.settings_sessions_per_cycle,
        &set.sessions_per_cycle.to_string(),
        SettingAction::StepSessionsPerCycle(-1),
        SettingAction::StepSessionsPerCycle(1),
    );
    fy += 52.0;
    draw_stepper_row(
        st,
        cx + 18.0,
        fy,
        cw - 36.0,
        s.settings_focus_goal,
        &format!("{} min", set.focus_goal_minutes),
        SettingAction::StepFocusGoal(-15),
        SettingAction::StepFocusGoal(15),
    );
    fy += 52.0;
    draw_switch_row(
        st,
        cx + 18.0,
        fy,
        cw - 36.0,
        s.settings_pause_when_away,
        Some(s.settings_pause_when_away_hint),
        set.pause_focus_when_away,
        SettingAction::TogglePauseAway,
    );
    *y += foc_h + 8.0;

    // 8. Water
    begin_section(st, s.settings_water, cx, cw, y);
    let wat_h = 4.0 * 52.0 + 12.0;
    st.surface
        .fill_rounded_rect(cx, *y, cw, wat_h, 12.0, 12.0, CARD_BG);
    let mut wy = *y + 6.0;
    draw_switch_row(
        st,
        cx + 18.0,
        wy,
        cw - 36.0,
        s.settings_water_reminders,
        None,
        water.reminders_enabled,
        SettingAction::ToggleWaterReminders,
    );
    wy += 52.0;
    draw_stepper_row(
        st,
        cx + 18.0,
        wy,
        cw - 36.0,
        s.settings_water_goal,
        &format!("{} ml", water.goal_ml),
        SettingAction::StepWaterGoal(-250),
        SettingAction::StepWaterGoal(250),
    );
    wy += 52.0;
    draw_stepper_row(
        st,
        cx + 18.0,
        wy,
        cw - 36.0,
        s.settings_cup_size,
        &format!("{} ml", water.cup_ml),
        SettingAction::StepWaterCup(-50),
        SettingAction::StepWaterCup(50),
    );
    wy += 52.0;
    draw_stepper_row(
        st,
        cx + 18.0,
        wy,
        cw - 36.0,
        s.settings_water_every,
        &format!("{} min", water.reminder_minutes),
        SettingAction::StepWaterReminder(-15),
        SettingAction::StepWaterReminder(15),
    );
    *y += wat_h + 8.0;

    // 9. Mochi companion
    begin_section(st, "Mochi", cx, cw, y);
    let comp_h = 4.0 * 52.0 + 12.0;
    st.surface
        .fill_rounded_rect(cx, *y, cw, comp_h, 12.0, 12.0, CARD_BG);
    let mut cy = *y + 6.0;
    draw_switch_row(
        st,
        cx + 18.0,
        cy,
        cw - 36.0,
        s.settings_companion,
        Some(s.settings_companion_hint),
        set.companion_enabled,
        SettingAction::ToggleCompanion,
    );
    cy += 52.0;
    draw_stepper_row(
        st,
        cx + 18.0,
        cy,
        cw - 36.0,
        s.settings_companion_after,
        &format!("{} min", set.companion_idle_minutes),
        SettingAction::StepCompanionIdle(-1),
        SettingAction::StepCompanionIdle(1),
    );
    cy += 52.0;
    draw_stepper_row(
        st,
        cx + 18.0,
        cy,
        cw - 36.0,
        s.settings_companion_sleep,
        &format!("{} min", set.companion_sleep_minutes),
        SettingAction::StepCompanionSleep(-2),
        SettingAction::StepCompanionSleep(2),
    );
    cy += 52.0;
    draw_switch_row(
        st,
        cx + 18.0,
        cy,
        cw - 36.0,
        s.settings_away_summary,
        None,
        set.away_summary_enabled,
        SettingAction::ToggleAwaySummary,
    );
    *y += comp_h + 8.0;

    // 10. AI agents
    begin_section(st, s.settings_agents, cx, cw, y);
    let on_path = st.cached_agents.on_path;
    let ag_h = 5.0 * 52.0 + 12.0;
    st.surface
        .fill_rounded_rect(cx, *y, cw, ag_h, 12.0, 12.0, CARD_BG);
    let mut ay = *y + 6.0;
    for (label, id, status) in [
        ("VS Code (Copilot)", "copilot", st.cached_agents.copilot),
        ("Claude Code", "claude", st.cached_agents.claude),
        ("Cursor", "cursor", st.cached_agents.cursor),
        ("Codex", "codex", st.cached_agents.codex),
    ] {
        let on = matches!(status, AgentStatus::On | AgentStatus::OnByPlugin);
        let hint = match status {
            AgentStatus::NotFound => Some(s.agents_not_found),
            AgentStatus::OnByPlugin => Some(s.agents_by_plugin),
            _ => None,
        };
        draw_switch_row(
            st,
            cx + 18.0,
            ay,
            cw - 36.0,
            label,
            hint,
            on,
            SettingAction::ToggleAgent(id),
        );
        ay += 52.0;
    }
    draw_switch_row(
        st,
        cx + 18.0,
        ay,
        cw - 36.0,
        s.agents_path,
        Some(s.agents_path_hint),
        on_path,
        SettingAction::ToggleCliPath,
    );
    *y += ag_h + 18.0;

    // Footer: Data folder, Log folder, Copy diagnostics
    draw_pill_row(
        st,
        cx + 4.0,
        *y,
        cw - 4.0,
        s.settings_data_local,
        s.settings_open_data_folder,
        SettingAction::OpenDataFolder,
    );
    *y += 48.0;
    st.surface.draw_text(
        &st.factories,
        s.settings_log_local,
        cx + 4.0,
        *y,
        (cw - 260.0).max(80.0),
        36.0,
        FontKind::Ui,
        12.0,
        false,
        TEXT_HINT,
        HAlign::Left,
        VAlign::Center,
        false,
        true,
        false,
        false,
    );
    let diag_w = (st
        .factories
        .measure_text(
            s.settings_copy_diagnostics,
            FontKind::Ui,
            12.0,
            false,
            false,
            180.0,
            false,
        )
        .0
        + 24.0)
        .clamp(80.0, 180.0);
    let log_w = (st
        .factories
        .measure_text(
            s.settings_open_log,
            FontKind::Ui,
            12.0,
            false,
            false,
            140.0,
            false,
        )
        .0
        + 24.0)
        .clamp(70.0, 140.0);
    draw_pill_btn_at(
        st,
        cx + cw - diag_w,
        *y + 4.0,
        diag_w,
        28.0,
        s.settings_copy_diagnostics,
        SettingAction::CopyDiagnostics,
    );
    draw_pill_btn_at(
        st,
        cx + cw - diag_w - 8.0 - log_w,
        *y + 4.0,
        log_w,
        28.0,
        s.settings_open_log,
        SettingAction::OpenLogsFolder,
    );
    *y += 56.0;
}
