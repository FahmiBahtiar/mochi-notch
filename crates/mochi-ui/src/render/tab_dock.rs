use windows_numerics::{Matrix3x2, Vector2};

use crate::d2d::{D2dFactories, D2dSurface, FontKind, HAlign, VAlign};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{Color, SUBTLE_FILL, TEXT_PRIMARY, TEXT_SECONDARY, WARNING_BRUSH};

use super::{HitMap, RectF};

#[expect(clippy::too_many_arguments, reason = "renders bottom tab dock")]
pub(super) fn draw_bottom_tab_dock(
    app: &NotchApp,
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    hits: &mut HitMap,
    ex: f32,
    ew: f32,
    eh: f32,
    accent_glow: Color,
    interactive: bool,
) {
    let tab_glyphs = [
        "\u{E8D6}", "\u{E787}", "\u{E916}", "\u{EB42}", "\u{E708}", "\u{E9D5}", "\u{E7B8}",
        "\u{EA8F}", "\u{E77F}", "\u{E753}",
    ];
    let dock_pad = 3.0_f32;
    let tab_gap = 2.0_f32;
    let bh = 26.0_f32;
    let by = eh - 34.0;
    let slot_h = 20.0_f32;
    let slot_y = by + (bh - slot_h) * 0.5;
    let slot_w: [f32; 10] = std::array::from_fn(|i| app.tab_slot_w[i].value.max(22.0) as f32);
    let left_dock_w = slot_w[0..5].iter().sum::<f32>() + 4.0 * tab_gap + 2.0 * dock_pad;
    let right_dock_w = slot_w[5..10].iter().sum::<f32>() + 4.0 * tab_gap + 2.0 * dock_pad;
    let left_dock_x = ex + 16.0;
    let right_dock_x = ex + ew - 16.0 - right_dock_w;

    draw_corner_tab_capsule(
        app,
        factories,
        surf,
        hits,
        &tab_glyphs,
        &slot_w,
        0,
        5,
        left_dock_x,
        by,
        left_dock_w,
        bh,
        slot_y,
        slot_h,
        dock_pad,
        tab_gap,
        accent_glow,
        interactive,
    );
    draw_corner_tab_capsule(
        app,
        factories,
        surf,
        hits,
        &tab_glyphs,
        &slot_w,
        5,
        5,
        right_dock_x,
        by,
        right_dock_w,
        bh,
        slot_y,
        slot_h,
        dock_pad,
        tab_gap,
        accent_glow,
        interactive,
    );

    // Bottom-Center: Hover preview pill when hovering an inactive tab, else subtle constellation dots
    let center_left = left_dock_x + left_dock_w + 8.0;
    let center_right = right_dock_x - 8.0;
    let center_avail = (center_right - center_left).max(0.0);
    let hovered_inactive = match app.hover {
        HoverTarget::Tab(i) if i < 10 && i != app.page as usize => Some(i),
        _ => None,
    };
    if let Some(hi) = hovered_inactive
        && center_avail >= 64.0
    {
        let h_op = (app.tab_hover_anim[hi] as f32).max(0.35);
        let lbl = app.tab_label(hi);
        let lw = factories
            .measure_text(lbl, FontKind::Ui, 11.0, true, false, 120.0, false)
            .0;
        let pw = (24.0 + lw + 10.0).min(center_avail);
        let px_c = ex + (ew - pw) * 0.5;
        let py_c = by + 2.0;
        let ph_c = bh - 4.0;
        surf.fill_rounded_rect(
            px_c,
            py_c,
            pw,
            ph_c,
            ph_c * 0.5,
            ph_c * 0.5,
            Color::argb(0x16, 0xFF, 0xFF, 0xFF).with_alpha(h_op),
        );
        surf.draw_rounded_rect(
            px_c,
            py_c,
            pw,
            ph_c,
            ph_c * 0.5,
            ph_c * 0.5,
            accent_glow.with_alpha(0.35 * h_op),
            1.0,
            None,
        );
        surf.draw_text(
            factories,
            tab_glyphs[hi],
            px_c + 7.0,
            py_c,
            14.0,
            ph_c,
            FontKind::Icon,
            11.0,
            false,
            accent_glow.with_alpha(h_op),
            HAlign::Center,
            VAlign::Center,
            false,
            false,
            false,
            false,
        );
        surf.draw_text(
            factories,
            lbl,
            px_c + 23.0,
            py_c,
            (pw - 30.0).max(10.0),
            ph_c,
            FontKind::Ui,
            11.0,
            true,
            TEXT_PRIMARY.with_alpha(0.92 * h_op),
            HAlign::Left,
            VAlign::Center,
            false,
            false,
            true,
            false,
        );
    } else if center_avail >= 64.0 {
        let active_idx = app.page as usize;
        let unread_notifs = app.unread_notifications_count();
        let total_dots_w = 9.0 * 3.0 + 10.0 + 9.0 * 5.0;
        let mut dx = ex + (ew - total_dots_w) * 0.5;
        let dy = by + bh * 0.5;
        for i in 0..10 {
            let is_act = i == active_idx;
            let w = if is_act { 10.0 } else { 3.0 };
            let col = if is_act {
                accent_glow
            } else if i == 7 && unread_notifs > 0 {
                WARNING_BRUSH
            } else {
                Color::argb(0x38, 0xFF, 0xFF, 0xFF)
            };
            surf.fill_rounded_rect(dx, dy - 1.5, w, 3.0, 1.5, 1.5, col);
            dx += w + 5.0;
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "renders bottom corner tab capsule"
)]
fn draw_corner_tab_capsule(
    app: &NotchApp,
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    hits: &mut HitMap,
    tab_glyphs: &[&str; 10],
    slot_w: &[f32; 10],
    start_idx: usize,
    count: usize,
    dock_x: f32,
    by: f32,
    dock_w: f32,
    bh: f32,
    slot_y: f32,
    slot_h: f32,
    dock_pad: f32,
    tab_gap: f32,
    accent_glow: Color,
    interactive: bool,
) {
    let slots_x = dock_x + dock_pad;
    surf.fill_rounded_rect(
        dock_x,
        by,
        dock_w,
        bh,
        bh * 0.5,
        bh * 0.5,
        Color::argb(0x14, 0xFF, 0xFF, 0xFF),
    );
    surf.draw_rounded_rect(
        dock_x,
        by,
        dock_w,
        bh,
        bh * 0.5,
        bh * 0.5,
        Color::argb(0x1F, 0xFF, 0xFF, 0xFF),
        1.0,
        None,
    );

    let active_group = usize::from((app.page as usize) >= 5);
    let this_group = usize::from(start_idx >= 5);
    if active_group == this_group {
        let vel = app.tab_pill_x.velocity.abs() as f32;
        let stretch = (vel / 1600.0).min(7.0);
        let squeeze = (stretch * 0.12).min(1.0);
        let pill_x = slots_x + app.tab_pill_x.value as f32 - stretch * 0.5;
        let pill_w = (app.tab_pill_w.value as f32 + stretch).max(22.0);
        let pill_y = slot_y + squeeze * 0.5;
        let pill_h = slot_h - squeeze;
        let pill_r = pill_h * 0.5;
        surf.fill_rounded_rect_radial_glow(
            pill_x,
            pill_y,
            pill_w,
            pill_h,
            pill_r,
            pill_x + pill_w * 0.5,
            pill_y + pill_h * 0.5,
            pill_w * 0.65,
            pill_h * 0.95,
            accent_glow.with_alpha(0.30),
            Color::argb(0, 0, 0, 0),
        );
        surf.fill_rounded_rect(
            pill_x,
            pill_y,
            pill_w,
            pill_h,
            pill_r,
            pill_r,
            accent_glow.with_alpha(0.22),
        );
        surf.draw_rounded_rect(
            pill_x,
            pill_y,
            pill_w,
            pill_h,
            pill_r,
            pill_r,
            accent_glow.lerp(TEXT_PRIMARY, 0.35).with_alpha(0.55),
            1.0,
            None,
        );
    }

    let unread_notifs = app.unread_notifications_count();
    let mut cur_x = slots_x;
    for i in start_idx..(start_idx + count) {
        let sw = slot_w[i];
        let tx = cur_x;
        cur_x += sw + tab_gap;
        let active = app.page as usize == i;
        let h_anim = app.tab_hover_anim[i] as f32;

        if !active && h_anim > 0.01 {
            surf.fill_rounded_rect(
                tx,
                slot_y,
                sw,
                slot_h,
                slot_h * 0.5,
                slot_h * 0.5,
                SUBTLE_FILL.with_alpha(h_anim),
            );
            surf.fill_ellipse(
                tx + sw * 0.5,
                slot_y + slot_h - 2.0,
                1.4,
                1.4,
                accent_glow.with_alpha(0.85 * h_anim),
            );
        }

        let icon_col = if active {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY.lerp(TEXT_PRIMARY, h_anim)
        };
        let (icon_cx, icon_cy, icon_scale) = if active {
            let bt = app.tab_bounce_t as f32;
            let bounce = if bt < 1.0 {
                1.0 + 0.22 * (bt * std::f32::consts::PI).sin() * (1.0 - bt)
            } else {
                1.0
            };
            (tx + 13.0, slot_y + slot_h * 0.5, bounce)
        } else {
            let lift = -1.2 * h_anim;
            (
                tx + sw * 0.5,
                slot_y + slot_h * 0.5 + lift,
                1.0 + 0.14 * h_anim,
            )
        };
        if (icon_scale - 1.0).abs() > 0.002 {
            surf.set_transform(Matrix3x2::scale_around(
                icon_scale,
                icon_scale,
                Vector2::new(icon_cx, icon_cy),
            ));
        }
        surf.draw_text(
            factories,
            tab_glyphs[i],
            icon_cx - 9.0,
            icon_cy - 9.0,
            18.0,
            18.0,
            FontKind::Icon,
            12.0,
            false,
            icon_col,
            HAlign::Center,
            VAlign::Center,
            false,
            false,
            false,
            false,
        );
        if (icon_scale - 1.0).abs() > 0.002 {
            surf.set_transform(Matrix3x2::identity());
        }
        if i == 7 && unread_notifs > 0 && !active {
            let pulse = 1.0 + 0.35 * (app.notif_pulse_t as f32);
            surf.fill_ellipse(
                icon_cx + 5.0,
                icon_cy - 4.5,
                2.4 * pulse,
                2.4 * pulse,
                WARNING_BRUSH,
            );
        }

        let target_w = app.tab_active_width(i, Some(factories)) as f32;
        let label_prog = ((sw - 28.0) / (target_w - 28.0).max(1.0)).clamp(0.0, 1.0);
        if label_prog > 0.05 {
            let label = app.tab_label(i);
            let lx = tx + 22.0;
            let lw = (sw - 28.0).max(1.0);
            let slide = (1.0 - label_prog) * 6.0;
            surf.push_clip(lx, slot_y, lw, slot_h);
            surf.draw_text(
                factories,
                label,
                lx + slide,
                slot_y,
                lw + 8.0,
                slot_h,
                FontKind::Ui,
                11.0,
                true,
                TEXT_PRIMARY.with_alpha(label_prog),
                HAlign::Left,
                VAlign::Center,
                false,
                false,
                false,
                false,
            );
            surf.pop_clip();
        }

        if interactive {
            hits.push(
                RectF {
                    x: tx,
                    y: slot_y,
                    w: sw,
                    h: slot_h,
                },
                HoverTarget::Tab(i),
            );
        }
    }
}
