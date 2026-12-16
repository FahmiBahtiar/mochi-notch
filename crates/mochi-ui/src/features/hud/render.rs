use chrono::Timelike;

use mochi_winrt::mochi_presence::port::AwayReport;
use mochi_winrt::paths::{Glyphs, HudKind, HudMessage};
use mochi_winrt::strings::{fmt1, fmt2};

use crate::d2d::{D2dFactories, D2dSurface, FontKind, HAlign, RectF, TextStyle, VAlign};
use crate::features::companion::render::draw_companion_sprite;
use crate::features::companion::state::CompanionMode;
use crate::features::widgets::render::{draw_icon_view, rounded_rect_geom, weather_lucide_name};
use crate::state::{NEWS_WIDTH, NotchApp};
use crate::theme::{
    CAMERA_BRUSH, EDGE_STROKE, MICROPHONE_BRUSH, SIGNAL_AMBER, SURFACE_HI, TEXT_PRIMARY,
    TEXT_SECONDARY, WARNING_BRUSH,
};

pub(crate) fn draw_compact_view(
    app: &mut NotchApp,
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    notch_x: f32,
    w: f32,
    h: f32,
) {
    let dots = if !app.privacy_shown() || app.ambient_shown {
        0
    } else {
        usize::from(!app.camera_apps.is_empty()) + usize::from(!app.mic_apps.is_empty())
    };
    let privacy_room = if dots == 0 {
        0.0
    } else {
        (dots as f32) * 6.0 + ((dots - 1) as f32) * 3.0 + 8.0
    };
    let margin_x = 12.0 + privacy_room;
    let inner_x = notch_x + margin_x;
    let inner_w = (w - 2.0 * margin_x).max(10.0);

    let has_media = app.media_state.is_some();
    let has_art = has_media && app.artwork_frame.is_some();
    let show_clock_companion = app.clock_companion.mode != CompanionMode::Still
        && !has_media
        && !app.focus.is_active()
        && app.upcoming_text.is_none();

    let left_w: f32 = if has_media {
        20.0
    } else if show_clock_companion {
        24.0
    } else {
        0.0
    };

    let show_timer = app.focus.is_active() && !has_media;
    let show_weather = app.weather_report.is_some()
        && !has_media
        && !app.focus.is_active()
        && app.upcoming_text.is_none();
    let show_music_companion = app.music_companion.mode != CompanionMode::Still && has_media;
    let show_eq = has_media && !show_music_companion;

    let timer_str = if show_timer {
        let rem = app.focus.remaining();
        format!("{:02}:{:02}", rem.as_secs() / 60, rem.as_secs() % 60)
    } else {
        String::new()
    };
    let weather_str = if show_weather {
        app.weather_report
            .as_ref()
            .map(|r| r.temperature_text.clone())
            .unwrap_or_default()
    } else {
        String::new()
    };

    let right_w = if show_timer {
        let tw = factories
            .measure_text(
                &timer_str,
                100.0,
                TextStyle::measure(FontKind::Num, 12.0).semibold().tabular(),
            )
            .0;
        12.0 + 5.0 + tw
    } else if show_weather {
        let ww = factories
            .measure_text(
                &weather_str,
                100.0,
                TextStyle::measure(FontKind::Num, 12.0).semibold().tabular(),
            )
            .0;
        12.0 + 5.0 + ww
    } else if show_music_companion {
        24.0
    } else if show_eq {
        20.0
    } else {
        0.0
    };

    let side = left_w.max(right_w);
    let gap = if side > 0.0 { 6.0 } else { 0.0 };
    let show_left = left_w > 0.0 && inner_w >= left_w + 16.0;
    let show_right =
        right_w > 0.0 && inner_w >= (if show_left { left_w + 12.0 } else { 16.0 }) + right_w;

    if show_left && has_media {
        let ay = (h - 18.0) / 2.0;
        if has_art
            && let Some(ref frame) = app.artwork_frame
            && let Some(bmp) = surf.get_or_upload_image(app.artwork_id, frame)
            && let Some(rgeom) = rounded_rect_geom(factories, inner_x, ay, 18.0, 18.0, 9.0)
        {
            surf.push_layer(RectF::square(inner_x, ay, 18.0), 1.0, Some(&rgeom), None);
            surf.draw_bitmap(&bmp, inner_x, ay, 18.0, 18.0, 1.0);
            surf.pop_layer();
            surf.draw_ellipse(inner_x + 9.0, ay + 9.0, 8.5, 8.5, EDGE_STROKE, 1.0);
        } else {
            surf.fill_ellipse(inner_x + 9.0, ay + 9.0, 9.0, 9.0, SURFACE_HI);
            surf.draw_svg_icon(
                factories,
                "lucide:disc-3",
                (inner_x + 3.0, ay + 3.0),
                12.0,
                SIGNAL_AMBER,
                1.5,
            );
        }
    } else if show_left && show_clock_companion {
        draw_companion_sprite(
            factories,
            surf,
            &app.clock_companion,
            inner_x,
            (h - 20.0) / 2.0,
            24.0,
        );
    }

    let (text_x, text_w) = if inner_w >= 2.0 * (side + gap) + 24.0 {
        (
            inner_x + side + gap,
            (inner_w - 2.0 * (side + gap)).max(10.0),
        )
    } else {
        let used_l = if show_left { left_w + 6.0 } else { 0.0 };
        let used_r = if show_right { right_w + 6.0 } else { 0.0 };
        (inner_x + used_l, (inner_w - used_l - used_r).max(10.0))
    };
    let (swap_y, swap_op) = if app.compact_swap_phase > 0.0 && app.compact_swap_phase < 1.0 {
        let t = app.compact_swap_phase as f32;
        let ease = t * t * t;
        (-10.0 * ease, 1.0 - ease)
    } else if app.compact_swap_phase >= 1.0 {
        let t = (app.compact_swap_phase - 1.0) as f32;
        let ease = 1.0 - (1.0 - t).powi(3);
        (10.0 * (1.0 - ease), ease)
    } else {
        (0.0, 1.0)
    };
    let is_clock_only = !has_media && app.upcoming_text.is_none();
    let text_kind = if is_clock_only {
        FontKind::Num
    } else {
        FontKind::Ui
    };
    surf.push_clip(text_x, 0.0, text_w, h);
    surf.draw_text(
        factories,
        &app.compact_text,
        RectF::new(
            text_x - app.compact_marquee_offset as f32,
            swap_y,
            text_w,
            h,
        ),
        TextStyle::new(text_kind, 13.0, TEXT_PRIMARY.with_alpha(swap_op))
            .semibold()
            .align(HAlign::Center, VAlign::Center)
            .tabular()
            .ellipsis(),
    );
    surf.pop_clip();

    let rx = inner_x + inner_w - right_w;
    if show_right && show_timer {
        let op = if app.focus.is_paused() { 0.55 } else { 1.0 };
        let icon_name = if app.focus.is_paused() {
            "lucide:pause"
        } else {
            "lucide:timer"
        };
        surf.draw_svg_icon(
            factories,
            icon_name,
            (rx, (h - 12.0) * 0.5),
            12.0,
            SIGNAL_AMBER.with_alpha(op),
            1.6,
        );
        surf.draw_text(
            factories,
            &timer_str,
            RectF::new(rx + 16.0, 0.0, right_w - 16.0, h),
            TextStyle::new(FontKind::Num, 12.0, SIGNAL_AMBER.with_alpha(op))
                .semibold()
                .align(HAlign::Left, VAlign::Center)
                .tabular(),
        );
    } else if show_right
        && show_weather
        && let Some(ref rep) = app.weather_report
    {
        let w_icon = weather_lucide_name(&rep.icon, rep.is_day);
        surf.draw_svg_icon(
            factories,
            w_icon,
            (rx, (h - 12.0) * 0.5),
            12.0,
            SIGNAL_AMBER,
            1.6,
        );
        surf.draw_text(
            factories,
            &weather_str,
            RectF::new(rx + 16.0, 0.0, right_w - 16.0, h),
            TextStyle::new(FontKind::Num, 12.0, TEXT_PRIMARY)
                .semibold()
                .align(HAlign::Left, VAlign::Center)
                .tabular(),
        );
    } else if show_right && show_music_companion {
        draw_companion_sprite(
            factories,
            surf,
            &app.music_companion,
            rx,
            (h - 24.0) / 2.0,
            24.0,
        );
    } else if show_right && show_eq {
        let cy = h * 0.5;
        let bw = 2.4_f32;
        let rad = bw * 0.5;
        for (i, &level) in app.equalizer_bars.iter().enumerate() {
            let bh = (14.0 * (level as f32)).max(bw);
            let bx = rx + (i as f32) * 4.2;
            let by = cy - bh * 0.5;
            surf.fill_rounded_rect(RectF::new(bx, by, bw, bh), rad, SIGNAL_AMBER);
        }
    }

    // Bottom Progress Hairline (2px amber bar along bottom edge when Focus or Media is active)
    let hairline_prog = if app.focus.is_active() {
        Some(app.focus.progress(&app.store.data.settings) as f32)
    } else if let Some(ref m) = app.media_state
        && m.duration_secs > 0.0
    {
        Some((m.current_position_secs() / m.duration_secs).clamp(0.0, 1.0) as f32)
    } else {
        None
    };
    if let Some(prog) = hairline_prog {
        let track_x = notch_x + 14.0;
        let track_w = (w - 28.0).max(12.0);
        let track_y = h - 2.5;
        surf.fill_rounded_rect(RectF::new(track_x, track_y, track_w, 2.0), 1.0, SURFACE_HI);
        let fill_w = (track_w * prog.clamp(0.0, 1.0)).max(2.0);
        surf.fill_rounded_rect(RectF::new(track_x, track_y, fill_w, 2.0), 1.0, SIGNAL_AMBER);
    }
}

pub(crate) fn draw_hud_view(
    app: &NotchApp,
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    msg: &HudMessage,
    notch_x: f32,
    w: f32,
    h: f32,
) {
    let caw = msg.important && !msg.celebrate && msg.kind == HudKind::Reminder;
    let show_companion = msg.celebrate || caw;
    let icon_w = if show_companion { 26.4 } else { 15.0 };
    let dots = if !app.privacy_shown() || app.ambient_shown {
        0
    } else {
        usize::from(!app.camera_apps.is_empty()) + usize::from(!app.mic_apps.is_empty())
    };
    let privacy_room = if dots == 0 {
        0.0
    } else {
        (dots as f32) * 6.0 + ((dots - 1) as f32) * 3.0 + 14.0
    };
    let avail_x = notch_x + privacy_room;
    let avail_w = (w - 2.0 * privacy_room).max(40.0);
    let bar_w = if msg.level.is_some() {
        14.0 + 96.0
    } else {
        0.0
    };
    let val_w = if let Some(ref v) = msg.value {
        10.0 + factories
            .measure_text(v, 200.0, TextStyle::measure(FontKind::Num, 12.0).tabular())
            .0
            .max(22.0)
    } else {
        0.0
    };
    let max_text_w = (avail_w - icon_w - 10.0 - bar_w - val_w - 16.0).clamp(40.0, 320.0);
    let text_w = factories
        .measure_text(
            &msg.text,
            max_text_w,
            TextStyle::measure(FontKind::Ui, 13.0).semibold(),
        )
        .0
        .min(max_text_w);
    let total_w = icon_w + 10.0 + text_w + bar_w + val_w;
    let mut x = avail_x + (avail_w - total_w) / 2.0;

    let fg = if msg.warning {
        WARNING_BRUSH
    } else if msg.kind == HudKind::Privacy {
        if msg.glyph == Glyphs::CAMERA {
            CAMERA_BRUSH
        } else {
            MICROPHONE_BRUSH
        }
    } else {
        TEXT_PRIMARY
    };

    if show_companion {
        draw_companion_sprite(
            factories,
            surf,
            &app.hud_companion,
            x,
            (h - 26.4) / 2.0,
            26.4,
        );
    } else {
        draw_icon_view(
            factories,
            surf,
            &msg.glyph,
            msg.badge.as_deref(),
            (x, (h - 15.0) / 2.0),
            15.0,
            fg,
        );
    }
    x += icon_w + 10.0;

    surf.draw_text(
        factories,
        &msg.text,
        RectF::new(x, 0.0, text_w + 2.0, h),
        TextStyle::new(FontKind::Ui, 13.0, TEXT_PRIMARY)
            .semibold()
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );
    x += text_w;

    if msg.level.is_some() {
        x += 14.0;
        let by = (h - 6.0) / 2.0;
        let fill_w = (app.hud_bar_fill as f32).clamp(0.0, 96.0);
        surf.fill_rounded_rect(RectF::new(x, by, 96.0, 6.0), 3.0, SURFACE_HI);
        surf.fill_rounded_rect(RectF::new(x, by, fill_w, 6.0), 3.0, SIGNAL_AMBER);
        let knob_x = (x + fill_w).clamp(x + 5.0, x + 91.0);
        surf.fill_ellipse(knob_x, h * 0.5, 5.5, 5.5, TEXT_PRIMARY);
        x += 96.0;
    }

    if let Some(ref v) = msg.value {
        x += 10.0;
        surf.draw_text(
            factories,
            v,
            RectF::new(x, 0.0, val_w - 10.0, h),
            TextStyle::new(FontKind::Num, 12.0, TEXT_SECONDARY)
                .align(HAlign::Right, VAlign::Center)
                .tabular(),
        );
    }
}

pub(crate) fn draw_news_view(
    app: &NotchApp,
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    report: &AwayReport,
    notch_x: f32,
    w: f32,
) {
    let x = notch_x + 20.0;
    let y = 12.0;
    let ease = 1.0 - (1.0 - app.news_flight_t as f32).powi(3);
    let shift_x = (NEWS_WIDTH as f32) * (1.0 - ease);
    let companion_s = 48.0;
    draw_companion_sprite(
        factories,
        surf,
        &app.news_companion,
        x + shift_x,
        y + 4.0,
        companion_s,
    );

    let body_op = ((app.news_flight_t as f32 - 0.6) / 0.4).clamp(0.0, 1.0);
    if body_op <= 0.001 {
        return;
    }
    let bx = x + companion_s + 16.0;
    let bw = (w - 40.0 - companion_s - 16.0).max(40.0);
    let mins = (report.duration.as_secs() / 60).max(1);
    let dur_str = if mins >= 60 {
        format!("{}h{:02}", mins / 60, mins % 60)
    } else {
        format!("{mins} min")
    };
    let s = app.lang.strings();
    let title = if report.items.len() > 4 {
        fmt2(
            s.away_title_count,
            &dur_str,
            &report.items.len().to_string(),
        )
    } else {
        fmt1(s.away_title, &dur_str)
    };
    surf.draw_text(
        factories,
        &title,
        RectF::new(bx, y, bw, 18.0),
        TextStyle::new(FontKind::Ui, 12.0, TEXT_SECONDARY.with_alpha(body_op))
            .align(HAlign::Left, VAlign::Top)
            .ellipsis(),
    );

    let start = report.items.len().saturating_sub(4);
    for (i, item) in report.items[start..].iter().enumerate() {
        let ry = y + 22.0 + (i as f32) * 22.0;
        draw_icon_view(
            factories,
            surf,
            &item.glyph,
            None,
            (bx, ry + 5.0),
            12.0,
            TEXT_PRIMARY.with_alpha(body_op),
        );
        let time_s = format!("{:02}:{:02}", item.at.hour(), item.at.minute());
        let tw = factories
            .measure_text(
                &time_s,
                60.0,
                TextStyle::measure(FontKind::Num, 11.0).tabular(),
            )
            .0;
        surf.draw_text(
            factories,
            &item.text,
            RectF::new(bx + 22.0, ry, (bw - 22.0 - tw - 10.0).max(20.0), 22.0),
            TextStyle::new(FontKind::Ui, 13.0, TEXT_PRIMARY.with_alpha(body_op))
                .align(HAlign::Left, VAlign::Center)
                .ellipsis(),
        );
        surf.draw_text(
            factories,
            &time_s,
            RectF::new(bx + bw - tw, ry, tw, 22.0),
            TextStyle::new(
                FontKind::Num,
                11.0,
                if i + 1 == report.items[start..].len() {
                    SIGNAL_AMBER.with_alpha(body_op)
                } else {
                    TEXT_SECONDARY.with_alpha(body_op)
                },
            )
            .align(HAlign::Right, VAlign::Center)
            .tabular(),
        );
    }
}
