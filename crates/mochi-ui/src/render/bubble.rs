use windows::Win32::Graphics::Direct2D::ID2D1Geometry;
use windows_core::Interface;
use windows_numerics::{Matrix3x2, Vector2};

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::features::widgets::render::draw_icon_view;
use crate::state::{BUBBLE_GAP, BUBBLE_HEIGHT, BUBBLE_WIDTH, EAR, NotchApp};
use crate::theme::{
    GLASS_PANEL_BOTTOM, GLASS_PANEL_TOP, GLASS_RIM, SIGNAL_AMBER, SURFACE_HI, TEXT_PRIMARY,
    TEXT_SECONDARY, WARNING_BRUSH,
};

use super::{RectF, RenderCtx};

pub(super) fn draw_bubble(
    app: &NotchApp,
    ctx: &mut RenderCtx<'_>,
    cx: f32,
    width: f64,
    compact_opacity: f32,
    no_shadow: bool,
) {
    let bubble_shown = app.bubble.value.max(0.0);
    let bubble_op = (bubble_shown.clamp(0.0, 1.0) as f32) * compact_opacity;
    if bubble_op <= 0.001 {
        return;
    }
    let Some(ref bitem) = app.bubble_item else {
        return;
    };

    let shift_x = ((width / 2.0 + BUBBLE_GAP + BUBBLE_WIDTH / 2.0) * bubble_shown) as f32;
    let bx = cx + shift_x - (BUBBLE_WIDTH as f32) / 2.0;
    let bw = BUBBLE_WIDTH as f32;
    let bh = BUBBLE_HEIGHT as f32;
    if bubble_shown > 0.7 && compact_opacity > 0.7 {
        ctx.hits.bubble_rect = Some(RectF {
            x: bx - EAR as f32,
            y: 0.0,
            w: bw + 2.0 * EAR as f32,
            h: bh,
        });
    }
    ctx.surf.push_layer(
        RectF::new(bx - 30.0, 0.0, bw + 60.0, bh + 40.0),
        bubble_op,
        None,
        None,
    );
    if !no_shadow {
        ctx.surf
            .draw_soft_shadow(RectF::new(bx, 0.0, bw, bh), 20.0, 4.0, 0.5);
    }
    if let Some(bgeom) =
        ctx.factories
            .build_notch_geometry(BUBBLE_WIDTH, BUBBLE_HEIGHT, BUBBLE_HEIGHT / 2.0)
        && let Ok(g) = bgeom.cast::<ID2D1Geometry>()
    {
        ctx.surf
            .set_transform(Matrix3x2::translation(bx - EAR as f32, 0.0));
        ctx.surf
            .fill_geometry_gradient(&g, GLASS_PANEL_TOP, GLASS_PANEL_BOTTOM, 0.0, bh);
        ctx.surf.set_transform(Matrix3x2::identity());
        ctx.surf.draw_notch_contour(
            &g,
            RectF::new(bx - EAR as f32, 0.0, bw, bh),
            EAR as f32,
            GLASS_RIM,
            1.0,
        );
        // Specular omitted on the sculpted silhouette (see render/mod.rs).
    }
    let content_op = if bitem.dim { 0.55 } else { 1.0 };
    let fg = if bitem.warning {
        WARNING_BRUSH
    } else {
        TEXT_PRIMARY
    }
    .with_alpha(content_op);
    let live_running = bitem.progress.is_none()
        && bitem.badge.is_none()
        && bitem.label.is_none()
        && bitem.activity_id.is_some()
        && !bitem.warning
        && !bitem.dim;
    let live_col = SIGNAL_AMBER;
    draw_icon_view(
        ctx.factories,
        ctx.surf,
        &bitem.glyph,
        None,
        (bx + 9.5, 5.0 + (22.0 - 13.0) / 2.0),
        13.0,
        fg,
    );
    let rx = bx + bw - 5.0 - 22.0;
    let ry = 5.0;
    if let Some(prog) = bitem.progress {
        ctx.surf.draw_ellipse(
            rx + 11.0,
            ry + 11.0,
            10.0,
            10.0,
            SURFACE_HI.with_alpha(content_op),
            2.0,
        );
        if let Some(arc) = ctx.factories.build_arc_geometry(prog, 22.0, 2.0)
            && let Ok(ag) = arc.cast::<ID2D1Geometry>()
        {
            ctx.surf.set_transform(Matrix3x2::translation(rx, ry));
            ctx.surf.draw_geometry(
                &ag,
                SIGNAL_AMBER.with_alpha(content_op),
                2.0,
                Some(&ctx.factories.round_stroke),
            );
            ctx.surf.set_transform(Matrix3x2::identity());
        }
    }
    if let Some(ref badge) = bitem.badge {
        draw_icon_view(
            ctx.factories,
            ctx.surf,
            badge,
            None,
            (rx + 5.0, ry + 5.0),
            12.0,
            fg,
        );
    } else if let Some(ref lbl) = bitem.label {
        let fsz = if lbl.len() > 2 { 8.0 } else { 10.0 };
        ctx.surf.draw_text(
            ctx.factories,
            lbl,
            RectF::square(rx, ry, 22.0),
            TextStyle::new(FontKind::Num, fsz, fg)
                .semibold()
                .align(HAlign::Center, VAlign::Center)
                .tabular(),
        );
    } else if live_running {
        ctx.surf.draw_ellipse(
            rx + 11.0,
            ry + 11.0,
            9.5,
            9.5,
            SURFACE_HI.with_alpha(content_op),
            1.8,
        );
        if let Some(arc) = ctx.factories.build_arc_geometry(0.34, 22.0, 2.0)
            && let Ok(ag) = arc.cast::<ID2D1Geometry>()
        {
            let deg = (app.agent_pulse_phase.to_degrees() % 360.0) as f32;
            ctx.surf.set_transform(
                Matrix3x2::rotation_around(deg, Vector2::new(11.0, 11.0))
                    * Matrix3x2::translation(rx, ry),
            );
            ctx.surf.draw_geometry(
                &ag,
                live_col.with_alpha(content_op),
                2.0,
                Some(&ctx.factories.round_stroke),
            );
            ctx.surf.set_transform(Matrix3x2::identity());
        }
        let pulse = 0.65 + 0.35 * (app.agent_pulse_phase as f32 * 1.4).sin();
        ctx.surf.fill_ellipse(
            rx + 11.0,
            ry + 11.0,
            2.4,
            2.4,
            live_col.with_alpha(pulse * content_op),
        );
    } else if bitem.progress.is_none() {
        ctx.surf.fill_ellipse(
            rx + 11.0,
            ry + 11.0,
            2.5,
            2.5,
            TEXT_SECONDARY.with_alpha(content_op),
        );
    }
    ctx.surf.pop_layer();
}
