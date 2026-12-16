use mochi_winrt::mochi_gaze;

use crate::d2d::{D2dFactories, D2dSurface, FontKind, HAlign, RectF, TextStyle, VAlign};
use crate::features::companion::state::CompanionAnimator;
use crate::state::NotchApp;
use crate::theme::{BEZEL_BLACK, EDGE_STROKE, PANEL_BASE, PURE_EYE_AMBER, PURE_EYE_WHITE};

pub(crate) fn draw_robo_visor(
    app: &NotchApp,
    _factories: &D2dFactories,
    surf: &mut D2dSurface,
    notch_x: f32,
    w: f32,
    h: f32,
) {
    let visor_w = (w - 24.0).clamp(56.0, 88.0);
    let visor_h = (h - 10.0).clamp(14.0, 20.0);
    let vx = notch_x + (w - visor_w) * 0.5;
    let vy = (h - visor_h) * 0.5;
    let vr = visor_h * 0.5;
    let visor_rect = RectF::new(vx, vy, visor_w, visor_h);
    surf.fill_rounded_rect(visor_rect, vr, PANEL_BASE);
    surf.draw_rounded_rect(visor_rect, vr, EDGE_STROKE, 1.0, None);

    let shift_x = app.visor_gaze.norm_x * 12.0;
    let shift_y = app.visor_gaze.norm_y * 2.5;
    let eyes = mochi_gaze::port::compute_robo_visor_eyes(mochi_gaze::port::VisorEyeInput {
        width: f64::from(visor_w),
        height: f64::from(visor_h),
        eye_shift_x: shift_x,
        eye_shift_y: shift_y,
        eye_scale_x: app.visor_gaze.scale_x,
        eye_scale_y: app.visor_gaze.scale_y,
        dim: app.visor_sleeping,
        is_sleeping: app.visor_sleeping,
    });
    let col = PURE_EYE_WHITE.with_alpha(eyes.opacity as f32);

    for r in [eyes.left, eyes.right] {
        let raw_x = vx + r.x as f32;
        let raw_y = vy + r.y as f32;
        let raw_w = r.width as f32;
        let raw_h = r.height as f32;

        let ew = (raw_w * 1.25).min(visor_w * 0.24);
        let eh = if app.visor_sleeping {
            raw_h.max(2.0)
        } else {
            (raw_h * 0.92).min(visor_h - 6.0)
        };
        let ex = raw_x + (raw_w - ew) * 0.5;
        let ey = raw_y + (raw_h - eh) * 0.5;
        let rad = if app.visor_sleeping || eh < 4.5 {
            ew.min(eh) * 0.5
        } else {
            ew.min(eh) * 0.36
        };
        surf.fill_rounded_rect(RectF::new(ex, ey, ew, eh), rad, col);
    }
}

pub(crate) fn draw_companion_sprite(
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    anim: &CompanionAnimator,
    x: f32,
    y: f32,
    size: f32,
) {
    let s = size / 80.0;
    let op = if anim.dim { 0.55 } else { 1.0 };
    let state = anim.state.to_ascii_lowercase();
    let phase = (anim.frame_index as f32) / 36.0 * std::f32::consts::TAU;

    let (dx, dy) = match state.as_str() {
        "yes" => (0.0, -(phase * 2.0).sin().abs() * 2.0 * s),
        "jump" => (0.0, -phase.sin().abs() * 4.0 * s),
        "no" => ((phase * 3.0).sin() * 2.6 * s, 0.0),
        _ if anim.dim => (0.0, 1.5 * s),
        _ => (0.0, 0.0),
    };

    let col = match state.as_str() {
        "alert" | "no" => PURE_EYE_AMBER,
        _ => PURE_EYE_WHITE,
    }
    .with_alpha(op);

    // Curved Pilot Visor housing
    let visor_w = size;
    let visor_h = (size * 0.68).max(14.0);
    let vx = x;
    let vy = y + (size - visor_h) * 0.5;
    let vr = visor_h * 0.5;
    let visor_rect = RectF::new(vx, vy, visor_w, visor_h);
    surf.fill_rounded_rect(visor_rect, vr, PANEL_BASE);
    let border_col = if state == "alert" {
        PURE_EYE_AMBER.with_alpha(0.55)
    } else {
        EDGE_STROKE
    };
    surf.draw_rounded_rect(visor_rect, vr, border_col, 1.0, None);

    let cx = x + size * 0.5 + dx;
    let cy = y + size * 0.5 + dy;
    let gap = 14.0 * s;
    let ew = (15.5 * s).max(2.4);

    if anim.dim {
        let eh = (3.2 * s).max(1.4);
        let rad = eh * 0.5;
        for sign in [-1.0_f32, 1.0_f32] {
            let ex = cx + sign * gap - ew * 0.5;
            let ey = cy - eh * 0.5;
            surf.fill_rounded_rect(RectF::new(ex, ey, ew, eh), rad, col);
        }
        if size >= 36.0 {
            surf.draw_text(
                factories,
                "z",
                RectF::square(cx + 22.0 * s, cy - 18.0 * s, 14.0 * s),
                TextStyle::new(FontKind::Ui, (11.0 * s).max(8.0), col)
                    .semibold()
                    .align(HAlign::Left, VAlign::Top),
            );
        }
    } else {
        match state.as_str() {
            "yes" => {
                for sign in [-1.0_f32, 1.0_f32] {
                    surf.fill_crescent_eye(
                        factories,
                        cx + sign * gap,
                        cy,
                        ew * 1.05,
                        (14.0 * s).max(3.0),
                        col,
                    );
                }
            }
            "no" => {
                let eh = (16.0 * s).max(3.0);
                let rad = ew.min(eh) * 0.34;
                let drop = eh * 0.48;
                for (idx, sign) in [-1.0_f32, 1.0_f32].iter().enumerate() {
                    let ex = cx + sign * gap - ew * 0.5;
                    let ey = cy - eh * 0.5;
                    let drop_pair = if idx == 0 { (0.0, drop) } else { (drop, 0.0) };
                    surf.fill_sculpted_eye(
                        factories,
                        RectF::new(ex, ey, ew, eh),
                        rad,
                        drop_pair,
                        col,
                    );
                }
            }
            "alert" => {
                let eh = (21.0 * s).max(3.5);
                let rad = ew.min(eh) * 0.38;
                for sign in [-1.0_f32, 1.0_f32] {
                    let ex = cx + sign * gap - ew * 0.5;
                    let ey = cy - eh * 0.5;
                    surf.fill_rounded_rect(RectF::new(ex, ey, ew, eh), rad, col);
                }
                if size >= 24.0 {
                    surf.draw_text(
                        factories,
                        "!",
                        RectF::new(cx + 24.0 * s, cy - 20.0 * s, 14.0 * s, 18.0 * s),
                        TextStyle::new(FontKind::Num, (13.0 * s).max(9.0), col)
                            .semibold()
                            .align(HAlign::Left, VAlign::Top),
                    );
                }
            }
            "jump" => {
                let eh = (20.0 * s).max(3.5);
                let rad = ew.min(eh) * 0.36;
                for sign in [-1.0_f32, 1.0_f32] {
                    let ex = cx + sign * gap - ew * 0.5;
                    let ey = cy - eh * 0.5;
                    surf.fill_rounded_rect(RectF::new(ex, ey, ew, eh), rad, col);
                }
            }
            "thinking" => {
                let lh = (8.5 * s).max(2.0);
                let lrad = ew.min(lh) * 0.42;
                surf.fill_rounded_rect(
                    RectF::new(cx - gap - ew * 0.5, cy - 2.5 * s, ew, lh),
                    lrad,
                    col,
                );

                let rw = ew * 1.02;
                let rh = (19.5 * s).max(3.2);
                let rrad = rw.min(rh) * 0.36;
                surf.fill_rounded_rect(
                    RectF::new(cx + gap - rw * 0.5 + 1.5 * s, cy - 11.0 * s, rw, rh),
                    rrad,
                    col,
                );
            }
            _ => {
                let mut sx = anim.eye_shift_x.clamp(-15.0, 15.0);
                let mut sy = anim.eye_shift_y.clamp(-10.0, 10.0);
                let mag = ((sx / 15.0).powi(2) + (sy / 10.0).powi(2)).sqrt();
                if mag > 1.0 {
                    sx /= mag;
                    sy /= mag;
                }
                let norm_x = sx / 15.0;
                let lsx = 1.0 - 0.18 * (-norm_x).max(0.0);
                let rsx = 1.0 - 0.18 * norm_x.max(0.0);
                let lsh = 1.0 - 0.08 * (-norm_x).max(0.0);
                let rsh = 1.0 - 0.08 * norm_x.max(0.0);
                let esx = anim.eye_scale_x.clamp(0.2, 1.5);
                let esy = anim.eye_scale_y.clamp(0.05, 1.4);
                let bw = (15.5 * esx * f64::from(s)).max(2.2);
                let bh = (18.5 * esy * f64::from(s)).max(1.2);
                let lw = (bw * lsx).max(2.0) as f32;
                let rw = (bw * rsx).max(2.0) as f32;
                let lh = (bh * lsh).max(1.2) as f32;
                let rh = (bh * rsh).max(1.2) as f32;
                let gx = cx + (sx as f32) * 0.35 * s;
                let gy = cy + (sy as f32) * 0.35 * s;
                let half = gap * (1.0 - 0.08 * (norm_x * norm_x) as f32);

                for (ex, ey, w_eye, h_eye) in [
                    (gx - half - lw * 0.5, gy - lh * 0.5, lw, lh),
                    (gx + half - rw * 0.5, gy - rh * 0.5, rw, rh),
                ] {
                    let rad = if h_eye > 7.0 * s {
                        w_eye.min(h_eye) * 0.36
                    } else {
                        w_eye.min(h_eye) * 0.5
                    };
                    surf.fill_rounded_rect(RectF::new(ex, ey, w_eye, h_eye), rad, col);
                }
            }
        }
    }

    if anim.letter {
        let bs = (size * 0.34).clamp(12.0, 20.0);
        let bx = if anim.facing_left {
            x + 1.0
        } else {
            x + size - bs - 1.0
        };
        let by = y + size - bs - 1.0;
        surf.fill_ellipse(
            bx + bs / 2.0,
            by + bs / 2.0,
            bs / 2.0 + 1.0,
            bs / 2.0 + 1.0,
            BEZEL_BLACK,
        );
        let pad = bs * 0.18;
        surf.draw_svg_icon(
            factories,
            "lucide:mail",
            (bx + pad, by + pad),
            bs - 2.0 * pad,
            PURE_EYE_AMBER,
            1.4,
        );
    }
}
