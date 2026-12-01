use windows::Win32::Graphics::Direct2D::ID2D1Geometry;
use windows_core::Interface;
use windows_numerics::{Matrix3x2, Vector2};

use crate::d2d::{D2dFactories, D2dSurface, FontKind, HAlign, VAlign};
use crate::features::widgets::render::draw_icon_view;
use crate::state::{BUBBLE_GAP, BUBBLE_HEIGHT, BUBBLE_WIDTH, EAR, NotchApp};
use crate::theme::{
    CLAUDE_ORANGE, COPILOT_BLUE, Color, NOTCH_BLACK, TEXT_PRIMARY, TEXT_SECONDARY, TRACK,
    WARNING_BRUSH,
};

use super::{HitMap, RectF};

#[expect(clippy::too_many_arguments, reason = "renders side bubble pill")]
pub(super) fn draw_bubble(
    app: &NotchApp,
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    hits: &mut HitMap,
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
        hits.bubble_rect = Some(RectF {
            x: bx - EAR as f32,
            y: 0.0,
            w: bw + 2.0 * EAR as f32,
            h: bh,
        });
    }
    surf.push_layer(bx - 30.0, 0.0, bw + 60.0, bh + 40.0, bubble_op, None, None);
    if !no_shadow {
        surf.draw_soft_shadow(bx, 0.0, bw, bh, 20.0, 4.0, 0.4);
    }
    if let Some(bgeom) =
        factories.build_notch_geometry(BUBBLE_WIDTH, BUBBLE_HEIGHT, BUBBLE_HEIGHT / 2.0)
        && let Ok(g) = bgeom.cast::<ID2D1Geometry>()
    {
        surf.set_transform(Matrix3x2::translation(bx - EAR as f32, 0.0));
        surf.fill_geometry(&g, NOTCH_BLACK);
        surf.set_transform(Matrix3x2::identity());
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
    let live_col = match bitem.glyph.as_str() {
        "mark:copilot" => COPILOT_BLUE,
        "mark:claude" => CLAUDE_ORANGE,
        _ => app.accent,
    };
    if live_running {
        surf.fill_radial_glow(
            bx + 16.0,
            16.0,
            18.0,
            14.0,
            live_col.with_alpha(0.28),
            Color::argb(0, 0, 0, 0),
        );
    }
    draw_icon_view(
        factories,
        surf,
        &bitem.glyph,
        None,
        bx + 9.5,
        5.0 + (22.0 - 13.0) / 2.0,
        13.0,
        fg,
    );
    let rx = bx + bw - 5.0 - 22.0;
    let ry = 5.0;
    if let Some(prog) = bitem.progress {
        surf.draw_ellipse(
            rx + 11.0,
            ry + 11.0,
            10.0,
            10.0,
            TRACK.with_alpha(content_op),
            2.0,
        );
        if let Some(arc) = factories.build_arc_geometry(prog, 22.0, 2.0)
            && let Ok(ag) = arc.cast::<ID2D1Geometry>()
        {
            surf.set_transform(Matrix3x2::translation(rx, ry));
            surf.draw_geometry(&ag, fg, 2.0, Some(&factories.round_stroke));
            surf.set_transform(Matrix3x2::identity());
        }
    }
    if let Some(ref badge) = bitem.badge {
        surf.draw_text(
            factories,
            badge,
            rx,
            ry,
            22.0,
            22.0,
            FontKind::Icon,
            10.0,
            false,
            fg,
            HAlign::Center,
            VAlign::Center,
            false,
            false,
            false,
            false,
        );
    } else if let Some(ref lbl) = bitem.label {
        let fsz = if lbl.len() > 2 { 8.0 } else { 10.0 };
        surf.draw_text(
            factories,
            lbl,
            rx,
            ry,
            22.0,
            22.0,
            FontKind::Ui,
            fsz,
            true,
            fg,
            HAlign::Center,
            VAlign::Center,
            true,
            false,
            false,
            false,
        );
    } else if live_running {
        surf.draw_ellipse(
            rx + 11.0,
            ry + 11.0,
            9.5,
            9.5,
            TRACK.with_alpha(content_op),
            1.8,
        );
        if let Some(arc) = factories.build_arc_geometry(0.34, 22.0, 2.0)
            && let Ok(ag) = arc.cast::<ID2D1Geometry>()
        {
            let deg = (app.agent_pulse_phase.to_degrees() % 360.0) as f32;
            surf.set_transform(
                Matrix3x2::rotation_around(deg, Vector2::new(11.0, 11.0))
                    * Matrix3x2::translation(rx, ry),
            );
            surf.draw_geometry(
                &ag,
                live_col.with_alpha(content_op),
                2.0,
                Some(&factories.round_stroke),
            );
            surf.set_transform(Matrix3x2::identity());
        }
        let pulse = 0.65 + 0.35 * (app.agent_pulse_phase as f32 * 1.4).sin();
        surf.fill_ellipse(
            rx + 11.0,
            ry + 11.0,
            2.6,
            2.6,
            live_col.with_alpha(pulse * content_op),
        );
    } else if bitem.progress.is_none() {
        surf.fill_ellipse(
            rx + 11.0,
            ry + 11.0,
            2.5,
            2.5,
            TEXT_SECONDARY.with_alpha(content_op),
        );
    }
    surf.pop_layer();
}
