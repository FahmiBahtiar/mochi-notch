use chrono::NaiveDateTime;

use mochi_winrt::mochi_prayer::port::{PrayerSchedule, format_hm};

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::render::{RectF, RenderCtx};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{
    GROUND, HAIRLINE, HOVER_FILL, SIGNAL_AMBER, SURFACE_HI, TEXT_HINT, TEXT_PRIMARY, TEXT_SECONDARY,
};

pub(super) fn draw_prayer_horizon(
    app: &NotchApp,
    ctx: &mut RenderCtx<'_>,
    sched: &PrayerSchedule,
    now: NaiveDateTime,
    rect: RectF,
) {
    let RectF {
        x: wx,
        y: arc_top,
        w: ww,
        h: arc_h,
    } = rect;
    let horizon_y = arc_top + arc_h - 24.0;
    ctx.surf
        .draw_line((wx, horizon_y), (wx + ww, horizon_y), HAIRLINE, 1.0, None);

    let arc_x0 = wx + 28.0;
    let arc_x1 = wx + ww - 28.0;
    let arc_cx = (arc_x0 + arc_x1) * 0.5;
    let arc_cy = arc_top - 10.0;
    let eval_arc = |t: f32| -> (f32, f32) {
        let u = 1.0 - t;
        let x = u * u * arc_x0 + 2.0 * u * t * arc_cx + t * t * arc_x1;
        let y = u * u * horizon_y + 2.0 * u * t * arc_cy + t * t * horizon_y;
        (x, y)
    };

    // Dashed full celestial trajectory
    ctx.surf.draw_quad_bezier_styled(
        ctx.factories,
        [(arc_x0, horizon_y), (arc_cx, arc_cy), (arc_x1, horizon_y)],
        SURFACE_HI,
        2.0,
        Some(&ctx.factories.dashed_stroke),
    );

    // Waypoint positions along the Bezier curve
    const WAYPOINT_TS: [f32; 5] = [0.10, 0.31, 0.50, 0.72, 0.90];
    let all_passed_today = sched.next_time.date() > sched.date;
    let total_span = (sched.next_time - sched.prev_time).num_seconds().max(1) as f32;
    let elapsed_span = (now - sched.prev_time)
        .num_seconds()
        .clamp(0, total_span as i64) as f32;
    let seg_frac = (elapsed_span / total_span).clamp(0.0, 1.0);

    let t_now = if all_passed_today {
        0.95
    } else if sched.next_idx == 0 {
        0.04 + seg_frac * (WAYPOINT_TS[0] - 0.04)
    } else {
        let t0 = WAYPOINT_TS[sched.next_idx - 1];
        let t1 = WAYPOINT_TS[sched.next_idx];
        t0 + seg_frac * (t1 - t0)
    };

    // Solid amber progress arc up to current sun/moon position
    let orb = eval_arc(t_now);
    let prog_cx = (1.0 - t_now) * arc_x0 + t_now * arc_cx;
    let prog_cy = (1.0 - t_now) * horizon_y + t_now * arc_cy;
    ctx.surf.draw_quad_bezier_styled(
        ctx.factories,
        [(arc_x0, horizon_y), (prog_cx, prog_cy), orb],
        SIGNAL_AMBER,
        2.5,
        Some(&ctx.factories.round_stroke),
    );

    // Plot all 5 prayer waypoints on the curve + clickable labels below horizon
    let col_w = (ww / 5.0).max(80.0);
    for (i, entry) in sched.prayers.iter().enumerate() {
        let t = WAYPOINT_TS[i];
        let (px_i, py_i) = eval_arc(t);
        let is_next = i == sched.next_idx;
        let is_past = !is_next && (all_passed_today || entry.time <= now);
        let muted = app.is_prayer_muted(&entry.name);

        if is_next {
            ctx.surf.fill_ellipse(px_i, py_i, 5.0, 5.0, GROUND);
            ctx.surf
                .draw_ellipse(px_i, py_i, 5.0, 5.0, SIGNAL_AMBER, 2.5);
        } else {
            ctx.surf.fill_ellipse(px_i, py_i, 4.0, 4.0, SURFACE_HI);
            ctx.surf.draw_ellipse(
                px_i,
                py_i,
                4.0,
                4.0,
                if is_past { SIGNAL_AMBER } else { TEXT_HINT },
                1.5,
            );
        }

        let lbl_w = (col_w - 8.0).min(128.0);
        let lbl_x = (px_i - lbl_w * 0.5).clamp(wx, wx + ww - lbl_w);
        let lbl_y = horizon_y + 4.0;
        let lbl_rect = RectF::new(lbl_x, lbl_y, lbl_w, 18.0);
        let hovered = app.hover == HoverTarget::PrayMuteToggle(i);
        if hovered {
            ctx.surf.fill_rounded_rect(lbl_rect, 9.0, HOVER_FILL);
        }
        let hm = format_hm(entry.time);
        let txt = if muted {
            format!("{} {} (off)", entry.name, hm)
        } else {
            format!("{} {}", entry.name, hm)
        };
        let col = if is_next {
            SIGNAL_AMBER
        } else if muted {
            TEXT_HINT.with_alpha(0.6)
        } else if is_past {
            TEXT_HINT
        } else {
            TEXT_SECONDARY
        };
        ctx.surf.draw_text(
            ctx.factories,
            &txt,
            lbl_rect,
            TextStyle::new(FontKind::Ui, 11.0, col)
                .with_semibold(is_next)
                .align(HAlign::Center, VAlign::Center)
                .tabular()
                .ellipsis(),
        );
        if ctx.interactive {
            ctx.hits.push(lbl_rect, HoverTarget::PrayMuteToggle(i));
        }
    }

    // Current sun/moon position dot
    ctx.surf.fill_ellipse(orb.0, orb.1, 5.5, 5.5, SIGNAL_AMBER);
    ctx.surf.fill_ellipse(orb.0, orb.1, 2.0, 2.0, TEXT_PRIMARY);
}
