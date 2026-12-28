use mochi_winrt::agent_setup::AgentStatus;
use mochi_winrt::paths::{SettingsData, WaterData};
use mochi_winrt::strings::Strings;

use crate::d2d::{FontKind, HAlign, RectF, TextStyle, VAlign};
use crate::theme::{TEXT_HINT, TEXT_SECONDARY};

use super::SettingsState;
use super::actions::SettingAction;
use super::widgets::{
    ROW_SINGLE_H, draw_card_frame, draw_pill_btn_at, draw_pill_row, draw_stepper_row,
    draw_switch_row, switch_row_height,
};

pub(super) fn begin_section(st: &mut SettingsState, title: &str, cx: f32, cw: f32, y: &mut f32) {
    st.section_ys.push((*y + st.scroll_y - 68.0).max(0.0));
    st.surface.draw_text(
        &st.factories,
        title,
        RectF::new(cx + 4.0, *y + 12.0, cw - 8.0, 18.0),
        TextStyle::new(FontKind::Ui, 12.5, TEXT_SECONDARY)
            .semibold()
            .align(HAlign::Left, VAlign::Top),
    );
    *y += 36.0;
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
    let not_rows = [ROW_SINGLE_H; 10];
    let not_h = draw_card_frame(st, cx, *y, cw, &not_rows, 0.0, false);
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
        draw_switch_row(
            st,
            RectF::new(cx + 18.0, ny, cw - 36.0, ROW_SINGLE_H),
            lbl,
            None,
            val,
            act,
        );
        ny += ROW_SINGLE_H;
    }
    *y += not_h + 8.0;

    // 6. Activities
    begin_section(st, s.settings_activities, cx, cw, y);
    let act_row_h = switch_row_height(st, cw, Some(s.settings_activities_hint));
    let act_h = draw_card_frame(st, cx, *y, cw, &[act_row_h], 0.0, false);
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, *y + 6.0, cw - 36.0, act_row_h),
        s.settings_activities_enabled,
        Some(s.settings_activities_hint),
        set.activities_enabled,
        SettingAction::ToggleActivities,
    );
    *y += act_h + 8.0;

    // 7. Focus
    begin_section(st, s.settings_focus, cx, cw, y);
    let foc_rows = [
        ROW_SINGLE_H,
        ROW_SINGLE_H,
        ROW_SINGLE_H,
        ROW_SINGLE_H,
        ROW_SINGLE_H,
        switch_row_height(st, cw, Some(s.settings_pause_when_away_hint)),
    ];
    let foc_h = draw_card_frame(st, cx, *y, cw, &foc_rows, 0.0, false);
    let mut fy = *y + 6.0;
    draw_stepper_row(
        st,
        RectF::new(cx + 18.0, fy, cw - 36.0, foc_rows[0]),
        s.settings_focus_length,
        &format!("{} min", set.focus_minutes),
        SettingAction::StepFocusMinutes(-5),
        SettingAction::StepFocusMinutes(5),
    );
    fy += foc_rows[0];
    draw_stepper_row(
        st,
        RectF::new(cx + 18.0, fy, cw - 36.0, foc_rows[1]),
        s.settings_short_break,
        &format!("{} min", set.short_break_minutes),
        SettingAction::StepShortBreak(-1),
        SettingAction::StepShortBreak(1),
    );
    fy += foc_rows[1];
    draw_stepper_row(
        st,
        RectF::new(cx + 18.0, fy, cw - 36.0, foc_rows[2]),
        s.settings_long_break,
        &format!("{} min", set.long_break_minutes),
        SettingAction::StepLongBreak(-5),
        SettingAction::StepLongBreak(5),
    );
    fy += foc_rows[2];
    draw_stepper_row(
        st,
        RectF::new(cx + 18.0, fy, cw - 36.0, foc_rows[3]),
        s.settings_sessions_per_cycle,
        &set.sessions_per_cycle.to_string(),
        SettingAction::StepSessionsPerCycle(-1),
        SettingAction::StepSessionsPerCycle(1),
    );
    fy += foc_rows[3];
    draw_stepper_row(
        st,
        RectF::new(cx + 18.0, fy, cw - 36.0, foc_rows[4]),
        s.settings_focus_goal,
        &format!("{} min", set.focus_goal_minutes),
        SettingAction::StepFocusGoal(-15),
        SettingAction::StepFocusGoal(15),
    );
    fy += foc_rows[4];
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, fy, cw - 36.0, foc_rows[5]),
        s.settings_pause_when_away,
        Some(s.settings_pause_when_away_hint),
        set.pause_focus_when_away,
        SettingAction::TogglePauseAway,
    );
    *y += foc_h + 8.0;

    // 8. Water
    begin_section(st, s.settings_water, cx, cw, y);
    let wat_rows = [ROW_SINGLE_H; 4];
    let wat_h = draw_card_frame(st, cx, *y, cw, &wat_rows, 0.0, false);
    let mut wy = *y + 6.0;
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, wy, cw - 36.0, ROW_SINGLE_H),
        s.settings_water_reminders,
        None,
        water.reminders_enabled,
        SettingAction::ToggleWaterReminders,
    );
    wy += ROW_SINGLE_H;
    draw_stepper_row(
        st,
        RectF::new(cx + 18.0, wy, cw - 36.0, ROW_SINGLE_H),
        s.settings_water_goal,
        &format!("{} ml", water.goal_ml),
        SettingAction::StepWaterGoal(-250),
        SettingAction::StepWaterGoal(250),
    );
    wy += ROW_SINGLE_H;
    draw_stepper_row(
        st,
        RectF::new(cx + 18.0, wy, cw - 36.0, ROW_SINGLE_H),
        s.settings_cup_size,
        &format!("{} ml", water.cup_ml),
        SettingAction::StepWaterCup(-50),
        SettingAction::StepWaterCup(50),
    );
    wy += ROW_SINGLE_H;
    draw_stepper_row(
        st,
        RectF::new(cx + 18.0, wy, cw - 36.0, ROW_SINGLE_H),
        s.settings_water_every,
        &format!("{} min", water.reminder_minutes),
        SettingAction::StepWaterReminder(-15),
        SettingAction::StepWaterReminder(15),
    );
    *y += wat_h + 8.0;

    // 9. Mochi companion
    begin_section(st, "Mochi", cx, cw, y);
    let comp_rows = [
        switch_row_height(st, cw, Some(s.settings_companion_hint)),
        ROW_SINGLE_H,
        ROW_SINGLE_H,
        ROW_SINGLE_H,
    ];
    let comp_h = draw_card_frame(st, cx, *y, cw, &comp_rows, 0.0, false);
    let mut cy = *y + 6.0;
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, cy, cw - 36.0, comp_rows[0]),
        s.settings_companion,
        Some(s.settings_companion_hint),
        set.companion_enabled,
        SettingAction::ToggleCompanion,
    );
    cy += comp_rows[0];
    draw_stepper_row(
        st,
        RectF::new(cx + 18.0, cy, cw - 36.0, comp_rows[1]),
        s.settings_companion_after,
        &format!("{} min", set.companion_idle_minutes),
        SettingAction::StepCompanionIdle(-1),
        SettingAction::StepCompanionIdle(1),
    );
    cy += comp_rows[1];
    draw_stepper_row(
        st,
        RectF::new(cx + 18.0, cy, cw - 36.0, comp_rows[2]),
        s.settings_companion_sleep,
        &format!("{} min", set.companion_sleep_minutes),
        SettingAction::StepCompanionSleep(-2),
        SettingAction::StepCompanionSleep(2),
    );
    cy += comp_rows[2];
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, cy, cw - 36.0, comp_rows[3]),
        s.settings_away_summary,
        None,
        set.away_summary_enabled,
        SettingAction::ToggleAwaySummary,
    );
    *y += comp_h + 8.0;

    // 10. AI agents
    begin_section(st, s.settings_agents, cx, cw, y);
    let on_path = st.cached_agents.on_path;
    let agents = [
        ("VS Code (Copilot)", "copilot", st.cached_agents.copilot),
        ("Claude Code", "claude", st.cached_agents.claude),
        ("Cursor", "cursor", st.cached_agents.cursor),
        ("Codex", "codex", st.cached_agents.codex),
        ("Antigravity", "antigravity", st.cached_agents.antigravity),
    ];
    let agent_hints: [Option<&str>; 5] = agents.map(|(_, _, status)| match status {
        AgentStatus::NotFound => Some(s.agents_not_found),
        AgentStatus::OnByPlugin => Some(s.agents_by_plugin),
        _ => None,
    });
    let ag_rows = [
        switch_row_height(st, cw, agent_hints[0]),
        switch_row_height(st, cw, agent_hints[1]),
        switch_row_height(st, cw, agent_hints[2]),
        switch_row_height(st, cw, agent_hints[3]),
        switch_row_height(st, cw, agent_hints[4]),
        switch_row_height(st, cw, Some(s.agents_path_hint)),
    ];
    let ag_h = draw_card_frame(st, cx, *y, cw, &ag_rows, 0.0, false);
    let mut ay = *y + 6.0;
    for (idx, (label, id, status)) in agents.iter().enumerate() {
        let on = matches!(status, AgentStatus::On | AgentStatus::OnByPlugin);
        draw_switch_row(
            st,
            RectF::new(cx + 18.0, ay, cw - 36.0, ag_rows[idx]),
            label,
            agent_hints[idx],
            on,
            SettingAction::ToggleAgent(id),
        );
        ay += ag_rows[idx];
    }
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, ay, cw - 36.0, ag_rows[5]),
        s.agents_path,
        Some(s.agents_path_hint),
        on_path,
        SettingAction::ToggleCliPath,
    );
    *y += ag_h + 16.0;

    // Footer: Data folder, Log folder, Copy diagnostics
    let foot_rows = [ROW_SINGLE_H, ROW_SINGLE_H];
    let foot_h = draw_card_frame(st, cx, *y, cw, &foot_rows, 0.0, false);
    let fy0 = *y + 6.0;
    draw_pill_row(
        st,
        RectF::new(cx + 18.0, fy0, cw - 36.0, ROW_SINGLE_H),
        s.settings_data_local,
        s.settings_open_data_folder,
        SettingAction::OpenDataFolder,
    );
    let fy1 = fy0 + ROW_SINGLE_H;
    let diag_w = (st
        .factories
        .measure_text(
            s.settings_copy_diagnostics,
            180.0,
            TextStyle::measure(FontKind::Ui, 12.0),
        )
        .0
        + 28.0)
        .clamp(84.0, 184.0);
    let log_w = (st
        .factories
        .measure_text(
            s.settings_open_log,
            140.0,
            TextStyle::measure(FontKind::Ui, 12.0),
        )
        .0
        + 28.0)
        .clamp(74.0, 144.0);
    st.surface.draw_text(
        &st.factories,
        s.settings_log_local,
        RectF::new(
            cx + 18.0,
            fy1,
            (cw - 36.0 - diag_w - log_w - 20.0).max(80.0),
            ROW_SINGLE_H,
        ),
        TextStyle::new(FontKind::Ui, 12.5, TEXT_HINT)
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );
    let btn_y = fy1 + (ROW_SINGLE_H - 28.0) * 0.5;
    draw_pill_btn_at(
        st,
        RectF::new(cx + cw - 18.0 - diag_w, btn_y, diag_w, 28.0),
        s.settings_copy_diagnostics,
        SettingAction::CopyDiagnostics,
    );
    draw_pill_btn_at(
        st,
        RectF::new(cx + cw - 18.0 - diag_w - 8.0 - log_w, btn_y, log_w, 28.0),
        s.settings_open_log,
        SettingAction::OpenLogsFolder,
    );
    *y += foot_h + 20.0;
}
