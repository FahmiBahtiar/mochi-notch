use chrono::Local;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_SIZE_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL, D2D1_SWEEP_DIRECTION_CLOCKWISE, ID2D1Geometry,
};
use windows_core::Interface;
use windows_numerics::Vector2;

use mochi_winrt::mochi_focus;
use mochi_winrt::strings::fmt2;

use crate::d2d::{D2dFactories, D2dSurface, FontKind, HAlign, TextStyle, VAlign};
use crate::features::focus::state::{FocusPhase, FocusState};
use crate::features::widgets::render::{draw_day_bars, draw_icon_button, draw_pill_button};
use crate::render::{RectF, RenderCtx};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{
    HAIRLINE, SIGNAL_AMBER, SURFACE_HI, SURFACE_STEP, TEXT_HINT, TEXT_PRIMARY, TEXT_SECONDARY,
};

fn draw_semi_arc(
    factories: &D2dFactories,
    surf: &D2dSurface,
    center: (f32, f32),
    r: f32,
    frac: f32,
    color: crate::theme::Color,
    stroke_w: f32,
) {
    let (cx, cy) = center;
    let f = frac.clamp(0.0, 1.0);
    if f <= 0.001 {
        return;
    }
    let angle = f * std::f32::consts::PI;
    let start = Vector2::new(cx - r, cy);
    let end = Vector2::new(cx - r * angle.cos(), cy - r * angle.sin());
    // SAFETY: `factories.d2d` is valid and sink is closed before drawing.
    let Ok(path) = (unsafe { factories.d2d.CreatePathGeometry() }) else {
        return;
    };
    // SAFETY: `path` is valid.
    let Ok(sink) = (unsafe { path.Open() }) else {
        return;
    };
    // SAFETY: Building 180-degree clockwise semi-circular arc from 9 o'clock to 3 o'clock.
    unsafe {
        sink.BeginFigure(start, D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: end,
            size: D2D_SIZE_F {
                width: r,
                height: r,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        if sink.Close().is_err() {
            return;
        }
    }
    if let Ok(geom) = path.cast::<ID2D1Geometry>() {
        surf.draw_geometry(&geom, color, stroke_w, Some(&factories.round_stroke));
    }
}

pub(crate) fn draw_focus_page(app: &mut NotchApp, ctx: &mut RenderCtx<'_>, rect: RectF) {
    let fx = rect.x + 20.0;
    let fy = rect.y + 4.0;
    let fw = rect.w - 40.0;
    let fh = rect.h - 12.0;
    let s = app.lang.strings();

    if app.focus_picker_open {
        ctx.surf.draw_text(
            ctx.factories,
            s.focus_pick_task,
            RectF::new(fx, fy, fw - 30.0, 24.0),
            TextStyle::new(FontKind::Ui, 12.0, TEXT_SECONDARY)
                .align(HAlign::Left, VAlign::Center)
                .ellipsis(),
        );
        let close_rect = RectF::square(fx + fw - 24.0, fy, 24.0);
        draw_icon_button(
            ctx.factories,
            ctx.surf,
            close_rect,
            "lucide:x",
            9.5,
            TEXT_PRIMARY,
            (
                app.hover == HoverTarget::FocusPickClose,
                app.pressed == HoverTarget::FocusPickClose,
            ),
        );
        if ctx.interactive {
            ctx.hits.push(close_rect, HoverTarget::FocusPickClose);
        }
        let ly = fy + 28.0;
        let lh = (fh - 28.0).max(20.0);
        let open_tasks: Vec<(usize, String, String)> = app
            .store
            .data
            .tasks
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.done)
            .map(|(i, t)| (i, t.id.clone(), t.text.clone()))
            .collect();
        let mut row_idx = 0usize;
        let mut ry = ly - app.focus_picker_scroll as f32;
        ctx.surf.push_clip(fx, ly, fw, lh);
        if app.store.data.focus.task_id.is_some() {
            let row_rect = RectF::new(fx, ry, fw, 28.0);
            if app.hover == HoverTarget::FocusPickRow(row_idx) {
                ctx.surf.fill_rounded_rect(row_rect, 10.0, SURFACE_HI);
            }
            ctx.surf.draw_text(
                ctx.factories,
                s.focus_no_task,
                RectF::new(fx + 10.0, ry, fw - 20.0, 28.0),
                TextStyle::new(FontKind::Ui, 13.0, TEXT_SECONDARY)
                    .align(HAlign::Left, VAlign::Center)
                    .ellipsis(),
            );
            if ctx.interactive {
                ctx.hits.push(row_rect, HoverTarget::FocusPickRow(row_idx));
            }
            ry += 28.0;
            row_idx += 1;
        }
        if open_tasks.is_empty() {
            ctx.surf.draw_text(
                ctx.factories,
                s.focus_no_open_tasks,
                RectF::new(fx, ry + 6.0, fw, 40.0),
                TextStyle::new(FontKind::Ui, 12.0, TEXT_SECONDARY)
                    .align(HAlign::Left, VAlign::Top)
                    .wrap(),
            );
        } else {
            for (_, tid, ttext) in &open_tasks {
                let row_rect = RectF::new(fx, ry, fw, 28.0);
                if app.hover == HoverTarget::FocusPickRow(row_idx) {
                    ctx.surf.fill_rounded_rect(row_rect, 10.0, SURFACE_HI);
                }
                let selected = app.store.data.focus.task_id.as_deref() == Some(tid.as_str());
                ctx.surf.draw_text(
                    ctx.factories,
                    ttext,
                    RectF::new(fx + 10.0, ry, fw - 38.0, 28.0),
                    TextStyle::new(FontKind::Ui, 13.0, TEXT_PRIMARY)
                        .align(HAlign::Left, VAlign::Center)
                        .ellipsis(),
                );
                if selected {
                    ctx.surf.draw_svg_icon(
                        ctx.factories,
                        "lucide:check",
                        (fx + fw - 22.0, ry + 8.0),
                        12.0,
                        SIGNAL_AMBER,
                        1.8,
                    );
                }
                if ctx.interactive {
                    ctx.hits.push(row_rect, HoverTarget::FocusPickRow(row_idx));
                }
                ry += 28.0;
                row_idx += 1;
            }
        }
        ctx.surf.pop_clip();
        return;
    }

    // Left: 180° Semi-Circular Chronometer Gauge + Linked Task Pill
    let gauge_w = 224.0_f32;
    let gauge_cx = fx + gauge_w * 0.5;
    let gauge_cy = fy + 104.0;
    let gauge_r = 86.0_f32;
    let arc_op = if app.focus.is_paused() { 0.45 } else { 1.0 };
    draw_semi_arc(
        ctx.factories,
        ctx.surf,
        (gauge_cx, gauge_cy),
        gauge_r,
        1.0,
        SURFACE_HI,
        8.0,
    );
    let prog = app.focus.progress(&app.store.data.settings) as f32;
    draw_semi_arc(
        ctx.factories,
        ctx.surf,
        (gauge_cx, gauge_cy),
        gauge_r,
        prog,
        SIGNAL_AMBER.with_alpha(arc_op),
        8.0,
    );

    let rem = app.focus.remaining();
    let time_s = format!("{:02}:{:02}", rem.as_secs() / 60, rem.as_secs() % 60);
    let time_op = if app.focus.is_paused() { 0.55 } else { 1.0 };
    ctx.surf.draw_text(
        ctx.factories,
        &time_s,
        RectF::new(fx, gauge_cy - 52.0, gauge_w, 44.0),
        TextStyle::new(FontKind::Num, 36.0, TEXT_PRIMARY.with_alpha(time_op))
            .semibold()
            .align(HAlign::Center, VAlign::Center)
            .tabular(),
    );

    let phase_txt = match app.focus.phase {
        FocusPhase::ShortBreak => s.focus_short_break,
        FocusPhase::LongBreak => s.focus_long_break,
        FocusPhase::Focus => s.focus_focus,
    };
    ctx.surf.draw_text(
        ctx.factories,
        phase_txt,
        RectF::new(fx, gauge_cy - 72.0, gauge_w, 16.0),
        TextStyle::new(FontKind::Ui, 11.0, TEXT_HINT)
            .align(HAlign::Center, VAlign::Center)
            .ellipsis(),
    );

    // Linked Task Pill directly below the 180° arch
    let picked = app
        .store
        .data
        .focus
        .task_id
        .as_deref()
        .and_then(|id| app.store.data.tasks.iter().find(|t| t.id == id && !t.done));
    let pick_lbl = picked.map_or(s.focus_pick_task_short, |t| t.text.as_str());
    let lbl_w = ctx
        .factories
        .measure_text(pick_lbl, 140.0, TextStyle::measure(FontKind::Ui, 11.5))
        .0
        .min(140.0);
    let pill_w = (24.0 + lbl_w + 22.0).clamp(110.0, gauge_w - 12.0);
    let pill_x = gauge_cx - pill_w * 0.5;
    let pill_y = gauge_cy + 14.0;
    let pill_h = 24.0_f32;
    let pill_rect = RectF::new(pill_x, pill_y, pill_w, pill_h);
    ctx.surf.fill_rounded_rect(
        pill_rect,
        12.0,
        if app.hover == HoverTarget::FocusTaskPick {
            SURFACE_HI
        } else {
            SURFACE_STEP
        },
    );
    ctx.surf
        .draw_rounded_rect(pill_rect, 12.0, HAIRLINE, 1.0, None);
    if picked.is_some() {
        let check_rect = RectF::square(pill_x + 2.0, pill_y + 2.0, 20.0);
        draw_icon_button(
            ctx.factories,
            ctx.surf,
            check_rect,
            "lucide:circle-check",
            11.0,
            SIGNAL_AMBER,
            (
                app.hover == HoverTarget::FocusTaskCheck,
                app.pressed == HoverTarget::FocusTaskCheck,
            ),
        );
        if ctx.interactive {
            ctx.hits.push(check_rect, HoverTarget::FocusTaskCheck);
        }
    } else {
        ctx.surf.draw_svg_icon(
            ctx.factories,
            "lucide:plus",
            (pill_x + 7.0, pill_y + 6.0),
            12.0,
            TEXT_SECONDARY,
            1.6,
        );
    }
    let text_x = pill_x + 24.0;
    let text_w = (pill_w - 42.0).max(20.0);
    ctx.surf.draw_text(
        ctx.factories,
        pick_lbl,
        RectF::new(text_x, pill_y, text_w, pill_h),
        TextStyle::new(
            FontKind::Ui,
            11.5,
            if picked.is_some() {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            },
        )
        .align(HAlign::Left, VAlign::Center)
        .ellipsis(),
    );
    ctx.surf.draw_svg_icon(
        ctx.factories,
        "lucide:chevron-down",
        (pill_x + pill_w - 17.0, pill_y + 7.0),
        10.0,
        TEXT_HINT,
        1.6,
    );
    if ctx.interactive {
        ctx.hits.push(
            RectF::new(text_x, pill_y, pill_w - 24.0, pill_h),
            HoverTarget::FocusTaskPick,
        );
    }

    // Vertical Hairline Divider
    let div_x = fx + gauge_w + 14.0;
    ctx.surf
        .fill_rect(div_x, fy + 6.0, 1.0, (fh - 12.0).max(20.0), HAIRLINE);

    // Right Column: Today Total + Session Legs + 7-Day Rhythm + Controls
    let rx = div_x + 18.0;
    let rw = (fx + fw - rx).max(160.0);
    let ry = fy + (fh - 136.0) * 0.5;

    let today_secs = app.focus_today_seconds();
    let today_mins = today_secs / 60;
    let today_fmt = mochi_focus::port::format_focus_duration(today_mins);
    let spc = app.focus.sessions_per_cycle(&app.store.data.settings);
    let sess = (app.focus.completed_sessions + 1).min(spc);

    ctx.surf.draw_text(
        ctx.factories,
        s.focus_today,
        RectF::new(rx, ry, 120.0, 14.0),
        TextStyle::new(FontKind::Ui, 11.0, TEXT_HINT).align(HAlign::Left, VAlign::Top),
    );
    ctx.surf.draw_text(
        ctx.factories,
        &today_fmt,
        RectF::new(rx, ry + 15.0, 140.0, 26.0),
        TextStyle::new(FontKind::Num, 22.0, TEXT_PRIMARY)
            .semibold()
            .align(HAlign::Left, VAlign::Top)
            .tabular(),
    );

    let sess_lbl = fmt2(s.focus_session, &sess.to_string(), &spc.to_string());
    ctx.surf.draw_text(
        ctx.factories,
        &sess_lbl,
        RectF::new(rx + rw - 120.0, ry, 120.0, 14.0),
        TextStyle::new(FontKind::Ui, 11.0, TEXT_SECONDARY)
            .align(HAlign::Right, VAlign::Top)
            .tabular()
            .ellipsis(),
    );
    let leg_w = 16.0_f32;
    let leg_gap = 5.0_f32;
    let total_legs_w = (spc as f32) * leg_w + ((spc - 1).max(0) as f32) * leg_gap;
    let legs_x = rx + rw - total_legs_w;
    for i in 0..spc {
        let lx = legs_x + (i as f32) * (leg_w + leg_gap);
        let col = if i < app.focus.completed_sessions {
            SIGNAL_AMBER
        } else {
            SURFACE_HI
        };
        ctx.surf
            .fill_rounded_rect(RectF::new(lx, ry + 22.0, leg_w, 5.0), 2.5, col);
    }

    // 7-Day Rhythm Bars
    let goal_mins = i64::from(app.store.data.settings.focus_goal_minutes);
    let today_date = Local::now().date_naive();
    let mut fdays = Vec::with_capacity(7);
    for i in 0..7 {
        let d = today_date - chrono::Duration::days(6 - i);
        let k = d.format("%Y-%m-%d").to_string();
        let val = if d == today_date {
            today_secs as f64 / 60.0
        } else {
            f64::from(app.store.data.focus.days.get(&k).copied().unwrap_or(0)) / 60.0
        };
        fdays.push((d, val));
    }
    let fmax = fdays.iter().map(|x| x.1).fold(goal_mins as f64, f64::max);
    draw_day_bars(
        ctx.factories,
        ctx.surf,
        app.lang,
        RectF::new(rx, ry + 50.0, rw, 34.0),
        &fdays,
        fmax,
        (SIGNAL_AMBER, SURFACE_HI),
    );

    // Action Buttons
    let btn_y = ry + 106.0;
    let (pglyph, plabel) = match app.focus.state {
        FocusState::Ready => ("lucide:play", s.focus_start),
        FocusState::Running => ("lucide:pause", s.focus_pause),
        FocusState::Paused => ("lucide:play", s.focus_resume),
    };
    let has_sec = app.focus.is_active();
    let pbw = if has_sec { (rw - 8.0) * 0.5 } else { rw };
    let pri_rect = RectF::new(rx, btn_y, pbw, 30.0);
    draw_pill_button(
        ctx.factories,
        ctx.surf,
        pri_rect,
        Some(pglyph),
        plabel,
        true,
        (
            app.hover == HoverTarget::FocusPrimary,
            app.pressed == HoverTarget::FocusPrimary,
        ),
    );
    if ctx.interactive {
        ctx.hits.push(pri_rect, HoverTarget::FocusPrimary);
    }
    if has_sec {
        let (sglyph, slabel) = if app.focus.is_break() {
            ("lucide:skip-forward", s.focus_skip_break)
        } else {
            ("lucide:square", s.focus_stop)
        };
        let sec_rect = RectF::new(rx + pbw + 8.0, btn_y, pbw, 30.0);
        draw_pill_button(
            ctx.factories,
            ctx.surf,
            sec_rect,
            Some(sglyph),
            slabel,
            false,
            (
                app.hover == HoverTarget::FocusSecondary,
                app.pressed == HoverTarget::FocusSecondary,
            ),
        );
        if ctx.interactive {
            ctx.hits.push(sec_rect, HoverTarget::FocusSecondary);
        }
    }
}
