use mochi_winrt::mochi_system::actions::{PowerConfirmAction, PowerPlan, ToggleState};

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::render::{RectF, RenderCtx};
use crate::state::{ActionSlider, HoverTarget, NotchApp};
use crate::theme::{
    HAIRLINE, HOVER_FILL, PRESSED_FILL, RECESSED_BG, SIGNAL_AMBER, SIGNAL_INK, SIGNAL_SOFT,
    SURFACE_HI, SURFACE_STEP, TEXT_HINT, TEXT_PRIMARY, TEXT_SECONDARY,
};

pub(crate) fn draw_action_page(app: &mut NotchApp, ctx: &mut RenderCtx<'_>, rect: RectF) {
    let ax = rect.x + 20.0;
    let ay = rect.y + 4.0;
    let aw = rect.w - 40.0;
    let ah = (rect.h - 10.0).max(120.0);
    let s = app.lang.strings();
    let qa = &app.quick_actions;

    // Left column: Volume + Brightness sliders + Output switcher (310 px)
    let left_w = 304.0_f32;
    let div_x = ax + left_w + 12.0;
    let right_x = div_x + 14.0;
    let right_w = (ax + aw - right_x).max(260.0);

    // 1. Master Volume Slider Card
    let vol_rect = RectF::new(ax, ay, left_w, 46.0);
    ctx.surf.fill_rounded_rect(vol_rect, 14.0, SURFACE_STEP);
    ctx.surf
        .draw_rounded_rect(vol_rect, 14.0, HAIRLINE, 1.0, None);

    let vol_pct = (qa.master_volume * 100.0).round() as i32;
    let vol_icon = if qa.master_muted || vol_pct == 0 {
        "lucide:volume-x"
    } else if vol_pct < 34 {
        "lucide:volume-1"
    } else {
        "lucide:volume-2"
    };
    let mute_btn = RectF::square(ax + 8.0, ay + 11.0, 24.0);
    let mute_hov = app.hover == HoverTarget::ActionVolumeMute;
    let mute_prs = app.pressed == HoverTarget::ActionVolumeMute;
    ctx.surf.fill_ellipse(
        mute_btn.x + 12.0,
        mute_btn.y + 12.0,
        12.0,
        12.0,
        if mute_prs {
            PRESSED_FILL
        } else if mute_hov {
            HOVER_FILL
        } else if qa.master_muted {
            SIGNAL_SOFT
        } else {
            SURFACE_HI
        },
    );
    ctx.surf.draw_svg_icon(
        ctx.factories,
        vol_icon,
        (mute_btn.x + 6.0, mute_btn.y + 6.0),
        12.0,
        if qa.master_muted {
            SIGNAL_AMBER
        } else {
            TEXT_PRIMARY
        },
        1.6,
    );
    if ctx.interactive {
        ctx.hits.push(mute_btn, HoverTarget::ActionVolumeMute);
    }

    let slider_x = ax + 40.0;
    let slider_w = left_w - 52.0;
    ctx.surf.draw_text(
        ctx.factories,
        s.action_volume,
        RectF::new(slider_x, ay + 6.0, slider_w - 44.0, 14.0),
        TextStyle::new(FontKind::Ui, 11.0, TEXT_SECONDARY)
            .semibold()
            .align(HAlign::Left, VAlign::Center),
    );
    let vol_val_str = if qa.master_muted {
        s.hud_muted.to_string()
    } else {
        format!("{vol_pct}%")
    };
    ctx.surf.draw_text(
        ctx.factories,
        &vol_val_str,
        RectF::new(slider_x + slider_w - 56.0, ay + 6.0, 56.0, 14.0),
        TextStyle::new(
            FontKind::Num,
            11.0,
            if qa.master_muted {
                SIGNAL_AMBER
            } else {
                TEXT_PRIMARY
            },
        )
        .semibold()
        .align(HAlign::Right, VAlign::Center)
        .tabular(),
    );

    let vol_track = RectF::new(slider_x, ay + 24.0, slider_w, 14.0);
    let vol_frac = if qa.master_muted {
        0.0
    } else {
        qa.master_volume.clamp(0.0, 1.0)
    };
    draw_slider_bar(
        ctx,
        vol_track,
        vol_frac,
        true,
        app.hover == HoverTarget::ActionVolumeSlider
            || app.action_slider_drag == Some(ActionSlider::Volume),
    );
    if ctx.interactive {
        ctx.hits.action_vol_rect = Some(vol_track);
        ctx.hits.push(vol_track, HoverTarget::ActionVolumeSlider);
    }

    // 2. Brightness Slider Card
    let br_y = ay + 52.0;
    let br_rect = RectF::new(ax, br_y, left_w, 46.0);
    ctx.surf.fill_rounded_rect(br_rect, 14.0, SURFACE_STEP);
    ctx.surf
        .draw_rounded_rect(br_rect, 14.0, HAIRLINE, 1.0, None);

    let br_avail = qa.brightness.is_some();
    let br_val = qa.brightness.unwrap_or(0);
    ctx.surf.fill_ellipse(
        ax + 20.0,
        br_y + 23.0,
        12.0,
        12.0,
        if br_avail { SURFACE_HI } else { RECESSED_BG },
    );
    ctx.surf.draw_svg_icon(
        ctx.factories,
        "lucide:sun",
        (ax + 14.0, br_y + 17.0),
        12.0,
        if br_avail { SIGNAL_AMBER } else { TEXT_HINT },
        1.6,
    );
    ctx.surf.draw_text(
        ctx.factories,
        s.action_brightness,
        RectF::new(slider_x, br_y + 6.0, slider_w - 64.0, 14.0),
        TextStyle::new(FontKind::Ui, 11.0, TEXT_SECONDARY)
            .semibold()
            .align(HAlign::Left, VAlign::Center),
    );
    let br_str = if let Some(v) = qa.brightness {
        format!("{v}%")
    } else {
        s.action_brightness_unavailable.to_string()
    };
    ctx.surf.draw_text(
        ctx.factories,
        &br_str,
        RectF::new(slider_x + slider_w - 96.0, br_y + 6.0, 96.0, 14.0),
        TextStyle::new(
            FontKind::Num,
            11.0,
            if br_avail { TEXT_PRIMARY } else { TEXT_HINT },
        )
        .with_semibold(br_avail)
        .align(HAlign::Right, VAlign::Center)
        .tabular()
        .ellipsis(),
    );
    let br_track = RectF::new(slider_x, br_y + 24.0, slider_w, 14.0);
    draw_slider_bar(
        ctx,
        br_track,
        f32::from(br_val) / 100.0,
        br_avail,
        br_avail
            && (app.hover == HoverTarget::ActionBrightnessSlider
                || app.action_slider_drag == Some(ActionSlider::Brightness)),
    );
    if ctx.interactive && br_avail {
        ctx.hits.action_bright_rect = Some(br_track);
        ctx.hits.push(br_track, HoverTarget::ActionBrightnessSlider);
    }

    // 3. Audio Output Switcher Pill
    let out_y = br_y + 52.0;
    let out_rect = RectF::new(ax, out_y, left_w, 30.0);
    let out_hov = app.hover == HoverTarget::ActionOutputCycle;
    let out_prs = app.pressed == HoverTarget::ActionOutputCycle;
    let can_cycle_out = qa.audio_outputs.len() > 1;
    ctx.surf.fill_rounded_rect(
        out_rect,
        12.0,
        if out_prs {
            PRESSED_FILL
        } else if out_hov && can_cycle_out {
            HOVER_FILL
        } else {
            SURFACE_STEP
        },
    );
    ctx.surf
        .draw_rounded_rect(out_rect, 12.0, HAIRLINE, 1.0, None);
    ctx.surf.draw_svg_icon(
        ctx.factories,
        if qa.active_output_headphones {
            "lucide:headphones"
        } else {
            "lucide:speaker"
        },
        (ax + 10.0, out_y + 8.5),
        13.0,
        SIGNAL_AMBER,
        1.6,
    );
    let out_name = if qa.active_output_name.is_empty() {
        s.hud_audio_output
    } else {
        qa.active_output_name.as_str()
    };
    let count_badge = if qa.audio_outputs.len() > 1 {
        let idx = qa
            .audio_outputs
            .iter()
            .position(|d| d.is_default)
            .map_or(1, |i| i + 1);
        format!("{idx}/{}", qa.audio_outputs.len())
    } else {
        s.action_output.to_string()
    };
    let badge_w = ctx
        .factories
        .measure_text(
            &count_badge,
            64.0,
            TextStyle::measure(FontKind::Num, 10.5).tabular(),
        )
        .0
        + 8.0;
    ctx.surf.draw_text(
        ctx.factories,
        out_name,
        RectF::new(ax + 30.0, out_y, (left_w - 44.0 - badge_w).max(60.0), 30.0),
        TextStyle::new(FontKind::Ui, 11.5, TEXT_PRIMARY)
            .semibold()
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );
    ctx.surf.draw_text(
        ctx.factories,
        &count_badge,
        RectF::new(ax + left_w - badge_w - 10.0, out_y, badge_w, 30.0),
        TextStyle::new(FontKind::Num, 10.5, TEXT_HINT)
            .align(HAlign::Right, VAlign::Center)
            .tabular(),
    );
    if ctx.interactive && can_cycle_out {
        ctx.hits.push(out_rect, HoverTarget::ActionOutputCycle);
    }

    // 4. Bottom Left: Error banner or quick status hint
    let foot_y = out_y + 34.0;
    if let Some((ref err, _)) = app.action_error {
        ctx.surf.draw_text(
            ctx.factories,
            err,
            RectF::new(ax + 2.0, foot_y, left_w - 4.0, 18.0),
            TextStyle::new(FontKind::Ui, 10.5, SIGNAL_AMBER)
                .align(HAlign::Left, VAlign::Center)
                .ellipsis(),
        );
    }

    // Vertical Hairline Divider
    ctx.surf
        .fill_rect(div_x, ay + 4.0, 1.0, (ah - 8.0).max(20.0), HAIRLINE);

    // Right Column: 2x3 Quick Toggle Grid + Power Action Bar
    let gap = 8.0_f32;
    let cols = 3usize;
    let tile_w = ((right_w - gap * ((cols - 1) as f32)) / (cols as f32)).max(80.0);
    let tile_h = 54.0_f32;

    let wifi_sub = match qa.wifi {
        ToggleState::On => qa
            .wifi_ssid
            .clone()
            .unwrap_or_else(|| s.action_on.to_string()),
        ToggleState::Off => s.action_off.to_string(),
        ToggleState::Busy => s.action_busy.to_string(),
        ToggleState::Unavailable => s.action_unavailable.to_string(),
    };
    let bt_sub = match qa.bluetooth {
        ToggleState::On => s.action_on,
        ToggleState::Off => s.action_off,
        ToggleState::Busy => s.action_busy,
        ToggleState::Unavailable => s.action_unavailable,
    };
    let mic_sub = if qa.mic_muted {
        s.action_mic_muted
    } else {
        s.action_mic_on
    };
    let awake_sub = if qa.keep_awake {
        s.action_on
    } else {
        s.action_off
    };
    let theme_sub = if qa.dark_mode {
        s.action_dark
    } else {
        s.action_light
    };
    let plan_sub = if !qa.power_plan_supported {
        s.action_unavailable
    } else {
        match qa.power_plan {
            PowerPlan::PowerSaver => s.action_plan_saver,
            PowerPlan::Balanced => s.action_plan_balanced,
            PowerPlan::HighPerformance => s.action_plan_perf,
            PowerPlan::Custom(_) => s.action_plan_custom,
        }
    };

    let tiles = [
        (
            HoverTarget::ActionWifi,
            if qa.wifi.is_on() {
                "lucide:wifi"
            } else {
                "lucide:wifi-off"
            },
            s.action_wifi,
            wifi_sub.as_str(),
            qa.wifi.is_on(),
            qa.wifi.is_available(),
        ),
        (
            HoverTarget::ActionBluetooth,
            if qa.bluetooth.is_on() {
                "lucide:bluetooth"
            } else {
                "lucide:bluetooth-off"
            },
            s.action_bluetooth,
            bt_sub,
            qa.bluetooth.is_on(),
            qa.bluetooth.is_available(),
        ),
        (
            HoverTarget::ActionMic,
            if qa.mic_muted {
                "lucide:mic-off"
            } else {
                "lucide:mic"
            },
            s.action_mic,
            mic_sub,
            !qa.mic_muted,
            true,
        ),
        (
            HoverTarget::ActionKeepAwake,
            "lucide:zap",
            s.action_awake,
            awake_sub,
            qa.keep_awake,
            true,
        ),
        (
            HoverTarget::ActionDarkMode,
            if qa.dark_mode {
                "lucide:moon"
            } else {
                "lucide:sun"
            },
            s.action_theme,
            theme_sub,
            qa.dark_mode,
            true,
        ),
        (
            HoverTarget::ActionPowerPlan,
            "lucide:gauge",
            s.action_power_plan,
            plan_sub,
            matches!(qa.power_plan, PowerPlan::HighPerformance),
            qa.power_plan_supported,
        ),
    ];

    for (idx, (target, icon, title, sub, active, enabled)) in tiles.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let tx = right_x + (col as f32) * (tile_w + gap);
        let ty = ay + (row as f32) * (tile_h + gap);
        let trect = RectF::new(tx, ty, tile_w, tile_h);
        let hov = *enabled && app.hover == *target;
        let prs = *enabled && app.pressed == *target;

        let bg = if !*enabled {
            RECESSED_BG
        } else if prs {
            PRESSED_FILL
        } else if *active {
            if hov {
                SIGNAL_AMBER.with_alpha(0.24)
            } else {
                SIGNAL_SOFT
            }
        } else if hov {
            HOVER_FILL
        } else {
            SURFACE_STEP
        };
        let border = if *active && *enabled {
            SIGNAL_AMBER.with_alpha(0.55)
        } else {
            HAIRLINE
        };
        ctx.surf.fill_rounded_rect(trect, 14.0, bg);
        ctx.surf.draw_rounded_rect(trect, 14.0, border, 1.0, None);

        let icon_col = if !*enabled {
            TEXT_HINT
        } else if *active {
            SIGNAL_AMBER
        } else {
            TEXT_SECONDARY
        };
        ctx.surf.draw_svg_icon(
            ctx.factories,
            icon,
            (tx + 10.0, ty + 10.0),
            14.0,
            icon_col,
            1.6,
        );
        ctx.surf.draw_text(
            ctx.factories,
            title,
            RectF::new(tx + 10.0, ty + 26.0, tile_w - 20.0, 14.0),
            TextStyle::new(
                FontKind::Ui,
                11.0,
                if *enabled { TEXT_PRIMARY } else { TEXT_HINT },
            )
            .semibold()
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
        );
        ctx.surf.draw_text(
            ctx.factories,
            sub,
            RectF::new(tx + 10.0, ty + 39.0, tile_w - 20.0, 12.0),
            TextStyle::new(
                FontKind::Ui,
                10.0,
                if *active && *enabled {
                    SIGNAL_AMBER
                } else {
                    TEXT_HINT
                },
            )
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
        );
        if ctx.interactive && *enabled {
            ctx.hits.push(trect, *target);
        }
    }

    // Bottom Right: Power & Settings Action Strip
    let bar_y = ay + 2.0 * (tile_h + gap) + 2.0;
    let bar_h = 28.0_f32;
    let btn_gap = 6.0_f32;
    let btn_w = ((right_w - btn_gap * 3.0) / 4.0).max(60.0);

    let confirm_disp = app
        .action_confirm
        .is_some_and(|(a, _)| a == PowerConfirmAction::DisplayOff);
    let confirm_sleep = app
        .action_confirm
        .is_some_and(|(a, _)| a == PowerConfirmAction::Sleep);

    let power_btns = [
        (HoverTarget::ActionLock, "lucide:lock", s.action_lock, false),
        (
            HoverTarget::ActionDisplayOff,
            "lucide:monitor",
            if confirm_disp {
                s.action_confirm
            } else {
                s.action_screen_off
            },
            confirm_disp,
        ),
        (
            HoverTarget::ActionSleep,
            "lucide:power",
            if confirm_sleep {
                s.action_confirm
            } else {
                s.action_sleep
            },
            confirm_sleep,
        ),
        (
            HoverTarget::ActionWinSettings,
            "lucide:settings",
            s.action_win_settings,
            false,
        ),
    ];

    for (i, (target, icon, label, armed)) in power_btns.iter().enumerate() {
        let bx = right_x + (i as f32) * (btn_w + btn_gap);
        let brect = RectF::new(bx, bar_y, btn_w, bar_h);
        let hov = app.hover == *target;
        let prs = app.pressed == *target;
        let bg = if *armed {
            SIGNAL_AMBER
        } else if prs {
            PRESSED_FILL
        } else if hov {
            HOVER_FILL
        } else {
            SURFACE_STEP
        };
        let fg = if *armed { SIGNAL_INK } else { TEXT_PRIMARY };
        ctx.surf.fill_rounded_rect(brect, 14.0, bg);
        if !*armed {
            ctx.surf.draw_rounded_rect(brect, 14.0, HAIRLINE, 1.0, None);
        }
        ctx.surf.draw_svg_icon(
            ctx.factories,
            icon,
            (bx + 9.0, bar_y + 8.0),
            12.0,
            if *armed { SIGNAL_INK } else { TEXT_SECONDARY },
            1.6,
        );
        ctx.surf.draw_text(
            ctx.factories,
            label,
            RectF::new(bx + 24.0, bar_y, (btn_w - 30.0).max(20.0), bar_h),
            TextStyle::new(FontKind::Ui, 10.5, fg)
                .with_semibold(*armed)
                .align(HAlign::Left, VAlign::Center)
                .ellipsis(),
        );
        if ctx.interactive {
            ctx.hits.push(brect, *target);
        }
    }
}

fn draw_slider_bar(
    ctx: &mut RenderCtx<'_>,
    rect: RectF,
    fraction: f32,
    enabled: bool,
    active: bool,
) {
    let track_h = if active { 6.0 } else { 4.0 };
    let ty = rect.y + (rect.h - track_h) * 0.5;
    let track_rect = RectF::new(rect.x, ty, rect.w, track_h);
    ctx.surf
        .fill_rounded_rect(track_rect, track_h * 0.5, RECESSED_BG);
    if !enabled {
        return;
    }
    let frac = fraction.clamp(0.0, 1.0);
    let fill_w = (rect.w * frac).max(if frac > 0.0 { track_h } else { 0.0 });
    if fill_w > 0.0 {
        ctx.surf.fill_rounded_rect(
            RectF::new(rect.x, ty, fill_w, track_h),
            track_h * 0.5,
            SIGNAL_AMBER,
        );
    }
    let knob_r = if active { 5.5 } else { 4.5 };
    let kx = (rect.x + rect.w * frac).clamp(rect.x + knob_r, rect.x + rect.w - knob_r);
    let ky = rect.y + rect.h * 0.5;
    ctx.surf.fill_ellipse(kx, ky, knob_r, knob_r, TEXT_PRIMARY);
}
