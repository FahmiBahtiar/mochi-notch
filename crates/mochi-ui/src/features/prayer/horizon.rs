use chrono::NaiveDateTime;
use windows_numerics::{Matrix3x2, Vector2};

use mochi_winrt::mochi_prayer::port::{PrayerSchedule, format_countdown, format_hm};

use crate::d2d::{D2dFactories, D2dSurface, FontKind, HAlign, VAlign};
use crate::render::{HitMap, RectF};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{Color, HOVER_FILL, TEXT_PRIMARY, TEXT_SECONDARY};

#[expect(
    clippy::too_many_arguments,
    reason = "renders prayer horizon hero card"
)]
pub(super) fn draw_prayer_hero(
    app: &NotchApp,
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    hits: &mut HitMap,
    sched: &PrayerSchedule,
    now: NaiveDateTime,
    place_name: &str,
    wx: f32,
    wy: f32,
    hero_w: f32,
    wh: f32,
    emerald: Color,
    gold: Color,
    sunset: Color,
    dusk_violet: Color,
    interactive: bool,
) {
    let s = app.lang.strings();
    let next_entry = &sched.prayers[sched.next_idx];
    let countdown = format_countdown(now, sched.next_time);
    let next_hm = format_hm(sched.next_time);
    let total_span = (sched.next_time - sched.prev_time).num_seconds().max(1) as f32;
    let elapsed_span = (now - sched.prev_time)
        .num_seconds()
        .clamp(0, total_span as i64) as f32;
    let prog = (elapsed_span / total_span).clamp(0.05, 0.98);

    let (sky_a, sky_b) = match sched.next_idx {
        0 => (dusk_violet, emerald),
        1 | 2 => (gold, emerald),
        3 => (sunset, dusk_violet),
        _ => (dusk_violet, Color::argb(0xFF, 0x38, 0xBD, 0xF8)),
    };
    surf.fill_rounded_rect_radial_glow(
        wx,
        wy,
        hero_w,
        wh,
        16.0,
        wx + hero_w * 0.5,
        wy + wh * 1.02,
        hero_w * 0.72,
        wh * 0.95,
        sky_a.with_alpha(0.28),
        Color::argb(0, 0, 0, 0),
    );
    surf.fill_rounded_rect_radial_glow(
        wx,
        wy,
        hero_w,
        wh,
        16.0,
        wx + hero_w * 0.22,
        wy + wh * 0.22,
        hero_w * 0.55,
        wh * 0.75,
        sky_b.with_alpha(0.14),
        Color::argb(0, 0, 0, 0),
    );
    surf.fill_rounded_rect(
        wx,
        wy,
        hero_w,
        wh,
        16.0,
        16.0,
        Color::argb(0x0E, 0xFF, 0xFF, 0xFF),
    );
    surf.draw_rounded_rect(
        wx,
        wy,
        hero_w,
        wh,
        16.0,
        16.0,
        sky_a.lerp(TEXT_PRIMARY, 0.2).with_alpha(0.30),
        1.0,
        None,
    );

    let horizon_y = wy + 82.0;
    surf.draw_line(
        wx + 14.0,
        horizon_y,
        wx + hero_w - 14.0,
        horizon_y,
        Color::argb(0x22, 0xFF, 0xFF, 0xFF),
        1.0,
        None,
    );
    let arc_x0 = wx + 24.0;
    let arc_x1 = wx + hero_w - 24.0;
    let arc_cx = (arc_x0 + arc_x1) * 0.5;
    let arc_cy = wy + 18.0;
    let eval_arc = |t: f32| -> (f32, f32) {
        let u = 1.0 - t;
        let x = u * u * arc_x0 + 2.0 * u * t * arc_cx + t * t * arc_x1;
        let y = u * u * horizon_y + 2.0 * u * t * arc_cy + t * t * horizon_y;
        (x, y)
    };
    surf.draw_quad_bezier_styled(
        factories,
        arc_x0,
        horizon_y,
        arc_cx,
        arc_cy,
        arc_x1,
        horizon_y,
        gold.with_alpha(0.24),
        1.4,
        Some(&factories.dashed_stroke),
    );
    let orb = eval_arc(prog);
    let prog_cx = (1.0 - prog) * arc_x0 + prog * arc_cx;
    let prog_cy = (1.0 - prog) * horizon_y + prog * arc_cy;
    surf.draw_quad_bezier_styled(
        factories,
        arc_x0,
        horizon_y,
        prog_cx,
        prog_cy,
        orb.0,
        orb.1,
        gold.with_alpha(0.88),
        2.2,
        Some(&factories.round_stroke),
    );
    let phase = app.pray_anim_phase as f32;
    let orb_pulse = if app.reduce_motion {
        1.0
    } else {
        1.0 + 0.12 * phase.sin()
    };
    surf.set_transform(Matrix3x2::scale_around(
        orb_pulse,
        orb_pulse,
        Vector2::new(orb.0, orb.1),
    ));
    surf.fill_radial_glow(
        orb.0,
        orb.1,
        12.0,
        12.0,
        gold.with_alpha(0.34),
        Color::argb(0, 0, 0, 0),
    );
    surf.set_transform(Matrix3x2::identity());
    surf.fill_ellipse(orb.0, orb.1, 4.8, 4.8, gold);
    surf.fill_ellipse(
        orb.0 - 1.1,
        orb.1 - 1.1,
        1.8,
        1.8,
        TEXT_PRIMARY.with_alpha(0.75),
    );
    if sched.next_idx == 0 || sched.next_idx == 4 {
        let tw = 0.45 + 0.55 * (phase * 1.4).sin().abs();
        surf.fill_sparkle(
            factories,
            wx + 52.0,
            wy + 48.0,
            2.4,
            phase * 10.0,
            TEXT_PRIMARY.with_alpha(tw),
        );
        surf.fill_sparkle(
            factories,
            wx + hero_w - 52.0,
            wy + 50.0,
            2.0,
            -phase * 8.0,
            sky_a.with_alpha(tw),
        );
    }

    let city_w = (22.0
        + factories
            .measure_text(place_name, FontKind::Ui, 11.0, true, false, 136.0, false)
            .0
        + 14.0)
        .min(172.0);
    let city_hov = app.hover == HoverTarget::PrayCityBtn;
    surf.fill_rounded_rect(
        wx + 12.0,
        wy + 10.0,
        city_w,
        22.0,
        11.0,
        11.0,
        if city_hov {
            HOVER_FILL
        } else {
            Color::argb(0x48, 0x00, 0x00, 0x00)
        },
    );
    surf.draw_rounded_rect(
        wx + 12.0,
        wy + 10.0,
        city_w,
        22.0,
        11.0,
        11.0,
        Color::argb(0x1E, 0xFF, 0xFF, 0xFF),
        1.0,
        None,
    );
    surf.draw_text(
        factories,
        "\u{E707}",
        wx + 17.0,
        wy + 10.0,
        12.0,
        22.0,
        FontKind::Icon,
        10.0,
        false,
        emerald,
        HAlign::Center,
        VAlign::Center,
        false,
        false,
        false,
        false,
    );
    surf.draw_text(
        factories,
        place_name,
        wx + 30.0,
        wy + 10.0,
        (city_w - 26.0).max(20.0),
        22.0,
        FontKind::Ui,
        11.0,
        true,
        TEXT_PRIMARY,
        HAlign::Left,
        VAlign::Center,
        false,
        false,
        true,
        false,
    );
    if interactive {
        hits.push(
            RectF {
                x: wx + 12.0,
                y: wy + 10.0,
                w: city_w,
                h: 22.0,
            },
            HoverTarget::PrayCityBtn,
        );
    }

    let alerts_on = app.store.data.settings.pray_alerts_enabled;
    let pre_mins = app.store.data.settings.pray_pre_alert_minutes;
    let pre_lbl = if pre_mins > 0 {
        format!("{pre_mins}m")
    } else {
        "0m".to_string()
    };
    let pre_w = 34.0_f32;
    let pre_x = wx + hero_w - 12.0 - pre_w;
    let pre_hov = app.hover == HoverTarget::PrayPreAlertToggle;
    surf.fill_rounded_rect(
        pre_x,
        wy + 10.0,
        pre_w,
        22.0,
        11.0,
        11.0,
        if pre_hov {
            HOVER_FILL
        } else if alerts_on && pre_mins > 0 {
            emerald.with_alpha(0.18)
        } else {
            Color::argb(0x48, 0x00, 0x00, 0x00)
        },
    );
    surf.draw_rounded_rect(
        pre_x,
        wy + 10.0,
        pre_w,
        22.0,
        11.0,
        11.0,
        if alerts_on && pre_mins > 0 {
            emerald.with_alpha(0.45)
        } else {
            Color::argb(0x1E, 0xFF, 0xFF, 0xFF)
        },
        1.0,
        None,
    );
    surf.draw_text(
        factories,
        &pre_lbl,
        pre_x,
        wy + 10.0,
        pre_w,
        22.0,
        FontKind::Ui,
        10.5,
        true,
        if alerts_on && pre_mins > 0 {
            emerald.lerp(TEXT_PRIMARY, 0.35)
        } else {
            TEXT_SECONDARY
        },
        HAlign::Center,
        VAlign::Center,
        true,
        false,
        false,
        false,
    );
    if interactive {
        hits.push(
            RectF {
                x: pre_x,
                y: wy + 10.0,
                w: pre_w,
                h: 22.0,
            },
            HoverTarget::PrayPreAlertToggle,
        );
    }

    let alert_lbl = if alerts_on {
        s.pray_alert_on
    } else {
        s.pray_alert_off
    };
    let alert_w = (20.0
        + factories
            .measure_text(alert_lbl, FontKind::Ui, 10.5, true, false, 60.0, false)
            .0
        + 10.0)
        .max(46.0);
    let alert_x = pre_x - 5.0 - alert_w;
    let alert_hov = app.hover == HoverTarget::PrayAlertToggle;
    surf.fill_rounded_rect(
        alert_x,
        wy + 10.0,
        alert_w,
        22.0,
        11.0,
        11.0,
        if alert_hov {
            HOVER_FILL
        } else if alerts_on {
            emerald.with_alpha(0.18)
        } else {
            Color::argb(0x48, 0x00, 0x00, 0x00)
        },
    );
    surf.draw_rounded_rect(
        alert_x,
        wy + 10.0,
        alert_w,
        22.0,
        11.0,
        11.0,
        if alerts_on {
            emerald.with_alpha(0.45)
        } else {
            Color::argb(0x1E, 0xFF, 0xFF, 0xFF)
        },
        1.0,
        None,
    );
    surf.draw_text(
        factories,
        if alerts_on { "\u{EA8F}" } else { "\u{E7ED}" },
        alert_x + 6.0,
        wy + 10.0,
        12.0,
        22.0,
        FontKind::Icon,
        10.0,
        false,
        if alerts_on { emerald } else { TEXT_SECONDARY },
        HAlign::Center,
        VAlign::Center,
        false,
        false,
        false,
        false,
    );
    surf.draw_text(
        factories,
        alert_lbl,
        alert_x + 20.0,
        wy + 10.0,
        (alert_w - 26.0).max(16.0),
        22.0,
        FontKind::Ui,
        10.5,
        true,
        if alerts_on {
            emerald.lerp(TEXT_PRIMARY, 0.35)
        } else {
            TEXT_SECONDARY
        },
        HAlign::Left,
        VAlign::Center,
        false,
        false,
        false,
        false,
    );
    if interactive {
        hits.push(
            RectF {
                x: alert_x,
                y: wy + 10.0,
                w: alert_w,
                h: 22.0,
            },
            HoverTarget::PrayAlertToggle,
        );
    }

    let band_y = wy + wh - 40.0;
    let hm_w = factories
        .measure_text(&next_hm, FontKind::Display, 26.0, true, true, 120.0, false)
        .0;
    surf.draw_text(
        factories,
        &next_hm,
        wx + 14.0,
        band_y,
        hm_w + 4.0,
        32.0,
        FontKind::Display,
        26.0,
        true,
        TEXT_PRIMARY,
        HAlign::Left,
        VAlign::Center,
        true,
        false,
        false,
        false,
    );
    let cd_str = format!("-{countdown}");
    let cd_w = (factories
        .measure_text(&cd_str, FontKind::Ui, 11.0, true, true, 96.0, false)
        .0
        + 16.0)
        .max(68.0);
    let cd_x = wx + hero_w - 14.0 - cd_w;
    let cd_y = band_y + 5.0;
    surf.fill_rounded_rect(cd_x, cd_y, cd_w, 22.0, 11.0, 11.0, gold.with_alpha(0.16));
    surf.draw_rounded_rect(
        cd_x,
        cd_y,
        cd_w,
        22.0,
        11.0,
        11.0,
        gold.with_alpha(0.42),
        1.0,
        None,
    );
    surf.draw_text(
        factories,
        &cd_str,
        cd_x,
        cd_y,
        cd_w,
        22.0,
        FontKind::Ui,
        11.0,
        true,
        gold.lerp(TEXT_PRIMARY, 0.35),
        HAlign::Center,
        VAlign::Center,
        true,
        false,
        false,
        false,
    );
    let name_x = wx + 14.0 + hm_w + 10.0;
    let name_w = (cd_x - 8.0 - name_x).max(20.0);
    surf.draw_text(
        factories,
        &next_entry.name,
        name_x,
        band_y + 4.0,
        name_w,
        24.0,
        FontKind::Ui,
        12.5,
        true,
        gold.lerp(TEXT_PRIMARY, 0.30),
        HAlign::Left,
        VAlign::Center,
        false,
        false,
        true,
        false,
    );
}
