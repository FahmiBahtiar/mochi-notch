use windows_numerics::{Matrix3x2, Vector2};

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::state::{HoverTarget, NotchApp, TAB_COUNT};
use crate::theme::{
    GLASS_PILL_BOTTOM, GLASS_PILL_HI_BOTTOM, GLASS_PILL_HI_TOP, GLASS_PILL_TOP, GLASS_RIM,
    GLASS_TINT_BOTTOM, GLASS_TINT_TOP, SIGNAL_AMBER, TEXT_HINT, TEXT_PRIMARY,
};

use super::{RectF, RenderCtx};

pub(super) fn draw_flight_nav(
    app: &NotchApp,
    ctx: &mut RenderCtx<'_>,
    center_x: f32,
    x_bounds: (f32, f32),
    y_band: (f32, f32),
    unread_notifs: usize,
) {
    let (min_x, max_x) = x_bounds;
    let (hy, hh) = y_band;
    let tab_icons = [
        "lucide:music",
        "lucide:calendar",
        "lucide:timer",
        "lucide:droplet",
        "lucide:compass",
        "lucide:list-todo",
        "lucide:inbox",
        "lucide:bell",
        "lucide:clipboard",
        "lucide:cloud-sun",
        "lucide:sliders-horizontal",
        "lucide:cpu",
    ];
    let dock_pad = 3.0_f32;
    let mut tab_gap = 2.0_f32;
    let bh = 26.0_f32;
    let by = hy + (hh - bh) * 0.5;
    let slot_h = 20.0_f32;
    let slot_y = by + (bh - slot_h) * 0.5;
    let mut slot_w: [f32; TAB_COUNT] =
        std::array::from_fn(|i| app.tab_slot_w[i].value.max(18.0) as f32);
    let raw_slots_sum: f32 = slot_w.iter().sum();
    let avail_w = (max_x - min_x).max(120.0);
    let mut dock_w = raw_slots_sum + ((TAB_COUNT - 1) as f32) * tab_gap + 2.0 * dock_pad;
    let mut slot_scale = 1.0_f32;
    if dock_w > avail_w {
        tab_gap = 1.0;
        let target_slots =
            (avail_w - ((TAB_COUNT - 1) as f32) * tab_gap - 2.0 * dock_pad).max(100.0);
        if raw_slots_sum > target_slots && raw_slots_sum > 0.0 {
            slot_scale = target_slots / raw_slots_sum;
            for w in &mut slot_w {
                *w = (*w * slot_scale).max(14.0);
            }
        }
        dock_w = slot_w.iter().sum::<f32>() + ((TAB_COUNT - 1) as f32) * tab_gap + 2.0 * dock_pad;
    }
    let dock_x = if dock_w >= avail_w {
        min_x
    } else {
        (center_x - dock_w * 0.5).clamp(min_x, max_x - dock_w)
    };
    let slots_x = dock_x + dock_pad;

    let dock_rect = RectF::new(dock_x, by, dock_w, bh);
    ctx.surf
        .fill_rounded_rect_gradient(dock_rect, bh * 0.5, GLASS_PILL_TOP, GLASS_PILL_BOTTOM);
    ctx.surf
        .draw_rounded_rect(dock_rect, bh * 0.5, GLASS_RIM, 1.0, None);
    ctx.surf
        .fill_glass_specular_rounded(dock_rect, bh * 0.5, 0.45);

    // Active sliding pill inside the unified 12-tab capsule
    let vel = app.tab_pill_x.velocity.abs() as f32;
    let stretch = (vel / 1600.0).min(6.0);
    let squeeze = (stretch * 0.10).min(1.0);
    let active_idx = app.page as usize;
    let (pill_x, pill_w) = if slot_scale < 0.999 {
        let ax: f32 = slot_w[..active_idx].iter().sum::<f32>() + (active_idx as f32) * tab_gap;
        (slots_x + ax, slot_w[active_idx].max(16.0))
    } else {
        (
            slots_x + app.tab_pill_x.value as f32 - stretch * 0.5,
            (app.tab_pill_w.value as f32 + stretch).max(18.0),
        )
    };
    let pill_y = slot_y + squeeze * 0.5;
    let pill_h = slot_h - squeeze;
    let pill_r = pill_h * 0.5;
    let pill_rect = RectF::new(pill_x, pill_y, pill_w, pill_h);
    ctx.surf
        .fill_rounded_rect_gradient(pill_rect, pill_r, GLASS_TINT_TOP, GLASS_TINT_BOTTOM);
    ctx.surf
        .draw_rounded_rect(pill_rect, pill_r, GLASS_RIM, 1.0, None);
    ctx.surf
        .fill_glass_specular_rounded(pill_rect, pill_r, 0.35);

    let mut cur_x = slots_x;
    for i in 0..TAB_COUNT {
        let sw = slot_w[i];
        let tx = cur_x;
        cur_x += sw + tab_gap;
        let active = app.page as usize == i;
        let h_anim = app.tab_hover_anim[i] as f32;

        if !active && h_anim > 0.01 {
            let hover_rect = RectF::new(tx, slot_y, sw, slot_h);
            ctx.surf.fill_rounded_rect_gradient(
                hover_rect,
                slot_h * 0.5,
                GLASS_PILL_HI_TOP.with_alpha(h_anim),
                GLASS_PILL_HI_BOTTOM.with_alpha(h_anim),
            );
        }

        let has_alert = i == 7 && unread_notifs > 0;
        let icon_col = if active || has_alert {
            SIGNAL_AMBER
        } else {
            TEXT_HINT.lerp(TEXT_PRIMARY, h_anim)
        };
        let (icon_cx, icon_cy, icon_scale) = if active {
            let bt = app.tab_bounce_t as f32;
            let bounce = if bt < 1.0 {
                1.0 + 0.18 * (bt * std::f32::consts::PI).sin() * (1.0 - bt)
            } else {
                1.0
            };
            let cx_pos = if sw >= 34.0 { tx + 13.0 } else { tx + sw * 0.5 };
            (cx_pos, slot_y + slot_h * 0.5, bounce)
        } else {
            (tx + sw * 0.5, slot_y + slot_h * 0.5, 1.0 + 0.10 * h_anim)
        };
        if (icon_scale - 1.0).abs() > 0.002 {
            ctx.surf.set_transform(Matrix3x2::scale_around(
                icon_scale,
                icon_scale,
                Vector2::new(icon_cx, icon_cy),
            ));
        }
        ctx.surf.draw_svg_icon(
            ctx.factories,
            tab_icons[i],
            (icon_cx - 6.0, icon_cy - 6.0),
            12.0,
            icon_col,
            1.5,
        );
        if (icon_scale - 1.0).abs() > 0.002 {
            ctx.surf.set_transform(Matrix3x2::identity());
        }

        let target_w = app.tab_active_width(i, Some(ctx.factories)) as f32;
        let label_prog = ((sw - 28.0) / (target_w - 28.0).max(1.0)).clamp(0.0, 1.0);
        if label_prog > 0.05 {
            let label = app.tab_label(i);
            let lx = tx + 23.0;
            let lw = (sw - 29.0).max(1.0);
            let slide = (1.0 - label_prog) * 6.0;
            // Use stable `target_w` as DirectWrite layout box inside `push_clip`
            // so `LayoutCache` hits 100% across tab width spring animations.
            let layout_w = (target_w - 21.0).max(24.0);
            ctx.surf.push_clip(lx, slot_y, lw, slot_h);
            ctx.surf.draw_text(
                ctx.factories,
                label,
                RectF::new(lx + slide, slot_y, layout_w, slot_h),
                TextStyle::new(FontKind::Ui, 11.0, TEXT_PRIMARY.with_alpha(label_prog))
                    .semibold()
                    .align(HAlign::Left, VAlign::Center),
            );
            ctx.surf.pop_clip();
        }

        if ctx.interactive {
            ctx.hits
                .push(RectF::new(tx, slot_y, sw, slot_h), HoverTarget::Tab(i));
        }
    }
}
