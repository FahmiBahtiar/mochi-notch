use windows_numerics::{Matrix3x2, Vector2};

use mochi_winrt::strings::fmt1;

use crate::d2d::{D2dFactories, D2dSurface, FontKind, HAlign, RectF, TextStyle, VAlign};
use crate::features::companion::render::draw_companion_sprite;
use crate::features::companion::state::{CompanionAnimator, CompanionMode};
use crate::state::NotchApp;
use crate::theme::{
    EDGE_STROKE, SIGNAL_AMBER, SIGNAL_INK, SIGNAL_SOFT, SURFACE_HI, SURFACE_STEP, TEXT_PRIMARY,
    TEXT_SECONDARY,
};

pub(super) fn draw_shelf_drop_overlay(
    app: &NotchApp,
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    rect: RectF,
    da: f32,
) {
    let RectF {
        x: sx,
        y: sy,
        w: sw,
        h: sh,
    } = rect;
    let s = app.lang.strings();
    let phase = app.drag_phase as f32;
    let glow_col = SIGNAL_AMBER;
    let spot_x = app.drag_cursor_dip.map_or(sx + sw * 0.5, |(x, _)| {
        (x as f32).clamp(sx + 20.0, sx + sw - 20.0)
    });
    let spot_y = app.drag_cursor_dip.map_or(sy + sh * 0.5, |(_, y)| {
        (y as f32).clamp(sy + 16.0, sy + sh - 16.0)
    });

    surf.push_layer(
        RectF::new(sx - 4.0, sy - 4.0, sw + 8.0, sh + 8.0),
        da,
        None,
        None,
    );

    surf.fill_rounded_rect(rect, 20.0, SIGNAL_SOFT);

    let dash_offset = -(phase * 3.2) % 9.0;
    let dash_style = factories.create_dashed_stroke(dash_offset);
    surf.draw_rounded_rect(
        rect,
        20.0,
        glow_col.with_alpha(0.88),
        2.0,
        dash_style.as_ref().or(Some(&factories.dashed_stroke)),
    );

    let inset = 10.0 + 2.0 * (phase * 1.5).sin();
    let arm = 11.0_f32;
    let bc = TEXT_PRIMARY.with_alpha(0.72);
    let corners = [
        (sx + inset, sy + inset, 1.0_f32, 1.0_f32),
        (sx + sw - inset, sy + inset, -1.0, 1.0),
        (sx + inset, sy + sh - inset, 1.0, -1.0),
        (sx + sw - inset, sy + sh - inset, -1.0, -1.0),
    ];
    for (cx, cy, dx, dy) in corners {
        surf.draw_line(
            (cx, cy),
            (cx + dx * arm, cy),
            bc,
            2.0,
            Some(&factories.round_stroke),
        );
        surf.draw_line(
            (cx, cy),
            (cx, cy + dy * arm),
            bc,
            2.0,
            Some(&factories.round_stroke),
        );
    }

    let raw_sub = if app.drag_file_count <= 1 {
        s.shelf_count_one.to_string()
    } else {
        fmt1(s.shelf_count, &app.drag_file_count.to_string())
    };
    let sub_txt = raw_sub.split(" · ").next().unwrap_or(&raw_sub).to_string();
    let title_w = factories
        .measure_text(
            s.shelf_drop_to_keep,
            260.0,
            TextStyle::measure(FontKind::Ui, 15.0).semibold(),
        )
        .0;
    let sub_w = factories
        .measure_text(&sub_txt, 260.0, TextStyle::measure(FontKind::Ui, 12.0))
        .0;
    let text_w = title_w.max(sub_w).clamp(110.0, 260.0);
    let hero_w = 50.0 + 18.0 + 56.0 + 18.0 + text_w;
    let hero_x = sx + (sw - hero_w) * 0.5;
    let mid_y = sy + sh * 0.5;

    let mut drop_anim = app.drop_companion.clone();
    if drop_anim.mode == CompanionMode::Still {
        drop_anim.perch();
    }
    drop_anim.eye_scale_x = drop_anim.eye_scale_x.max(1.10);
    drop_anim.eye_scale_y = drop_anim.eye_scale_y.max(1.16);
    let cozmo_bob = -(phase * 2.2).sin().abs() * 2.5;
    draw_companion_sprite(
        factories,
        surf,
        &drop_anim,
        hero_x,
        mid_y - 25.0 + cozmo_bob,
        50.0,
    );

    let bob = (phase * 1.4).sin() * 3.0;
    let pull_x = ((spot_x - (sx + sw * 0.5)) / (sw * 0.5)).clamp(-1.0, 1.0) * 10.0;
    let pull_y = ((spot_y - mid_y) / (sh * 0.5)).clamp(-1.0, 1.0) * 5.0;
    let tilt = ((spot_x - (sx + sw * 0.5)) / (sw * 0.5)).clamp(-1.0, 1.0) * 8.0;
    let card_cx = hero_x + 50.0 + 18.0 + 28.0 + pull_x;
    let card_cy = mid_y + bob + pull_y;

    surf.push_clip(sx, sy, sw, sh);
    for k in 0..3 {
        let u = (phase * 0.38 + (k as f32) / 3.0).fract();
        let r = 108.0 - 82.0 * u;
        let ring_a = (u * std::f32::consts::PI).sin() * 0.34;
        surf.draw_ellipse(
            card_cx,
            card_cy,
            r,
            r * 0.62,
            glow_col.with_alpha(ring_a),
            1.4,
        );
    }
    surf.pop_clip();

    for (ox, oy, ang, cw, ch, fill, border) in [
        (
            -9.0_f32,
            -2.0_f32,
            -9.0 + tilt * 0.5,
            36.0_f32,
            44.0_f32,
            SURFACE_HI,
            EDGE_STROKE,
        ),
        (
            9.0,
            -1.0,
            8.0 + tilt * 0.5,
            36.0,
            44.0,
            SURFACE_HI,
            EDGE_STROKE,
        ),
        (
            0.0,
            0.0,
            tilt * 0.35,
            42.0,
            50.0,
            SURFACE_STEP,
            glow_col.with_alpha(0.9),
        ),
    ] {
        let card_rect = RectF::new(card_cx + ox - cw * 0.5, card_cy + oy - ch * 0.5, cw, ch);
        surf.set_transform(Matrix3x2::rotation_around(
            ang,
            Vector2::new(card_cx + ox, card_cy + oy),
        ));
        surf.fill_rounded_rect(card_rect, 10.0, fill);
        surf.draw_rounded_rect(card_rect, 10.0, border, 1.4, None);
        surf.set_transform(Matrix3x2::identity());
    }
    surf.set_transform(Matrix3x2::rotation_around(
        tilt * 0.35,
        Vector2::new(card_cx, card_cy),
    ));
    surf.draw_svg_icon(
        factories,
        "lucide:upload",
        (card_cx - 9.0, card_cy - 9.0),
        18.0,
        glow_col,
        1.8,
    );
    surf.set_transform(Matrix3x2::identity());

    if app.drag_file_count > 1 {
        let badge = format!("+{}", app.drag_file_count);
        let bw = (factories
            .measure_text(
                &badge,
                48.0,
                TextStyle::measure(FontKind::Num, 10.5).semibold().tabular(),
            )
            .0
            + 10.0)
            .max(22.0);
        let badge_rect = RectF::new(card_cx + 10.0, card_cy - 29.0, bw, 18.0);
        surf.fill_rounded_rect(badge_rect, 9.0, glow_col);
        surf.draw_text(
            factories,
            &badge,
            badge_rect,
            TextStyle::new(FontKind::Num, 10.5, SIGNAL_INK)
                .semibold()
                .align(HAlign::Center, VAlign::Center)
                .tabular(),
        );
    }

    let tx = hero_x + 50.0 + 18.0 + 56.0 + 18.0;
    surf.draw_text(
        factories,
        s.shelf_drop_to_keep,
        RectF::new(tx, mid_y - 19.0, text_w + 4.0, 22.0),
        TextStyle::new(FontKind::Ui, 15.0, TEXT_PRIMARY)
            .semibold()
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );
    surf.draw_text(
        factories,
        &sub_txt,
        RectF::new(tx, mid_y + 3.0, text_w + 4.0, 18.0),
        TextStyle::new(FontKind::Ui, 12.0, TEXT_SECONDARY)
            .align(HAlign::Left, VAlign::Center)
            .tabular()
            .ellipsis(),
    );

    surf.pop_layer();
}

pub(super) fn draw_shelf_drop_burst(
    app: &NotchApp,
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    rect: RectF,
) {
    let RectF {
        x: sx,
        y: sy,
        w: sw,
        h: sh,
    } = rect;
    if app.drop_burst_t >= 1.0 {
        return;
    }
    let t = app.drop_burst_t.clamp(0.0, 1.0) as f32;
    let ease = 1.0 - (1.0 - t).powi(3);
    let alpha = (1.0 - t).powi(2) * 0.88;
    let (bx, by) = app
        .drop_burst_pos
        .map_or((sx + sw * 0.5, sy + sh * 0.5), |(x, y)| {
            ((x as f32).clamp(sx, sx + sw), (y as f32).clamp(sy, sy + sh))
        });
    let ring_col = SIGNAL_AMBER;
    surf.push_clip(sx, sy, sw, sh);

    surf.draw_ellipse(
        bx,
        by,
        12.0 + 215.0 * ease,
        12.0 + 215.0 * ease,
        ring_col.with_alpha(alpha),
        2.2,
    );
    surf.draw_ellipse(
        bx,
        by,
        6.0 + 135.0 * ease,
        6.0 + 135.0 * ease,
        TEXT_PRIMARY.with_alpha(alpha * 0.55),
        1.4,
    );

    let pill_op = if t < 0.14 {
        t / 0.14
    } else if t > 0.72 {
        ((1.0 - t) / 0.28).clamp(0.0, 1.0)
    } else {
        1.0
    };
    if pill_op > 0.01 {
        let pop = if t < 0.22 {
            let u = t / 0.22;
            0.75 + 0.32 * (1.0 - (1.0 - u).powi(2))
        } else if t < 0.36 {
            let u = (t - 0.22) / 0.14;
            1.07 - 0.07 * u
        } else {
            1.0
        };
        let badge_txt = format!("+{}", app.drop_celebrate_count.max(1));
        let bw = (factories
            .measure_text(
                &badge_txt,
                60.0,
                TextStyle::measure(FontKind::Num, 12.0).semibold().tabular(),
            )
            .0
            + 44.0)
            .max(68.0);
        let bh = 28.0_f32;
        let px = sx + (sw - bw) * 0.5;
        let py = sy + sh - bh - 4.0;
        let pill_rect = RectF::new(px, py, bw, bh);
        surf.set_transform(Matrix3x2::scale_around(
            pop,
            pop,
            Vector2::new(px + bw * 0.5, py + bh * 0.5),
        ));
        surf.fill_rounded_rect(pill_rect, 14.0, SURFACE_STEP.with_alpha(0.96 * pill_op));
        surf.draw_rounded_rect(
            pill_rect,
            14.0,
            ring_col.with_alpha(0.85 * pill_op),
            1.4,
            None,
        );
        let mut happy = CompanionAnimator::default();
        happy.nod();
        happy.frame_index = ((t * 36.0) as usize) % 36;
        draw_companion_sprite(factories, surf, &happy, px + 6.0, py + 3.0, 22.0);
        surf.draw_text(
            factories,
            &badge_txt,
            RectF::new(px + 30.0, py, bw - 38.0, bh),
            TextStyle::new(FontKind::Num, 12.0, TEXT_PRIMARY.with_alpha(pill_op))
                .semibold()
                .align(HAlign::Center, VAlign::Center)
                .tabular(),
        );
        surf.set_transform(Matrix3x2::identity());
    }

    surf.pop_clip();
}
