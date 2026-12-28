use chrono::{Datelike, Local, Timelike};

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::features::companion::render::draw_companion_sprite;
use crate::features::widgets::render::{draw_icon_button, draw_pill_button};
use crate::render::{RectF, RenderCtx};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{
    HAIRLINE, SIGNAL_AMBER, SIGNAL_INK, SURFACE_HI, SURFACE_STEP, TEXT_HINT, TEXT_PRIMARY,
    TEXT_SECONDARY,
};

pub(crate) fn draw_agenda_page(app: &mut NotchApp, ctx: &mut RenderCtx<'_>, rect: RectF) {
    let ax = rect.x + 18.0;
    let ay = rect.y + 2.0;
    let aw = rect.w - 36.0;
    let ah = rect.h - 8.0;
    let today = Local::now().date_naive();

    // Top Row: Month/Nav Pill (left) + 7-Day Horizontal Week Strip (right)
    let nav_w = 148.0_f32;
    let strip_h = 32.0_f32;
    let month_title = format!(
        "{} {}",
        app.lang.month_long(app.calendar_view_month),
        app.calendar_view_year
    );
    let title_w = (nav_w - 46.0).max(60.0);
    let title_rect = RectF::new(ax, ay + 4.0, title_w, 24.0);
    if app.hover == HoverTarget::CalendarToday {
        ctx.surf.fill_rounded_rect(title_rect, 12.0, SURFACE_HI);
    }
    ctx.surf.draw_text(
        ctx.factories,
        &month_title,
        RectF::new(ax + 6.0, ay + 4.0, title_w - 8.0, 24.0),
        TextStyle::new(FontKind::Ui, 12.0, TEXT_PRIMARY)
            .semibold()
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );
    if ctx.interactive {
        ctx.hits.push(title_rect, HoverTarget::CalendarToday);
    }
    let prev_rect = RectF::square(ax + nav_w - 44.0, ay + 5.0, 22.0);
    let next_rect = RectF::square(ax + nav_w - 22.0, ay + 5.0, 22.0);
    draw_icon_button(
        ctx.factories,
        ctx.surf,
        prev_rect,
        "lucide:chevron-left",
        10.5,
        TEXT_SECONDARY,
        (
            app.hover == HoverTarget::CalendarPrevMonth,
            app.pressed == HoverTarget::CalendarPrevMonth,
        ),
    );
    draw_icon_button(
        ctx.factories,
        ctx.surf,
        next_rect,
        "lucide:chevron-right",
        10.5,
        TEXT_SECONDARY,
        (
            app.hover == HoverTarget::CalendarNextMonth,
            app.pressed == HoverTarget::CalendarNextMonth,
        ),
    );
    if ctx.interactive {
        ctx.hits.push(prev_rect, HoverTarget::CalendarPrevMonth);
        ctx.hits.push(next_rect, HoverTarget::CalendarNextMonth);
    }

    // 7-Day Horizontal Week Strip centered on selected date's week
    let strip_x = ax + nav_w + 10.0;
    let strip_w = (aw - nav_w - 10.0).max(280.0);
    let gap = 6.0_f32;
    let pill_w = ((strip_w - 6.0 * gap) / 7.0).max(36.0);
    let sel = app.calendar_selected_date;
    let week_start = sel - chrono::Duration::days(i64::from(sel.weekday().num_days_from_sunday()));
    for d in 0..7_i64 {
        let date = week_start + chrono::Duration::days(d);
        let dx = strip_x + (d as f32) * (pill_w + gap);
        let is_today = date == today;
        let is_selected = date == sel;
        let has_ev = app.calendar_has_event_on(date);
        let target = HoverTarget::CalendarDay(date.year(), date.month(), date.day());
        let hovered = app.hover == target;

        let bg = if is_today {
            SIGNAL_AMBER
        } else if is_selected || hovered {
            SURFACE_HI
        } else {
            SURFACE_STEP
        };
        let pill_rect = RectF::new(dx, ay, pill_w, strip_h);
        ctx.surf.fill_rounded_rect(pill_rect, 16.0, bg);
        if is_selected && !is_today {
            ctx.surf
                .draw_rounded_rect(pill_rect, 16.0, SIGNAL_AMBER, 1.2, None);
        }
        let wd = app.lang.weekday_short(date);
        let day_s = date.day().to_string();
        let lbl = format!("{wd} {day_s}");
        let fg = if is_today {
            SIGNAL_INK
        } else if is_selected {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        };
        ctx.surf.draw_text(
            ctx.factories,
            &lbl,
            RectF::new(
                dx + 4.0,
                ay,
                pill_w - if has_ev { 12.0 } else { 8.0 },
                strip_h,
            ),
            TextStyle::new(FontKind::Ui, 11.5, fg)
                .with_semibold(is_today || is_selected)
                .align(HAlign::Center, VAlign::Center)
                .tabular(),
        );
        if has_ev {
            let dot_col = if is_today { SIGNAL_INK } else { SIGNAL_AMBER };
            ctx.surf
                .fill_ellipse(dx + pill_w - 8.0, ay + strip_h * 0.5, 2.0, 2.0, dot_col);
        }
        if ctx.interactive {
            ctx.hits.push(pill_rect, target);
        }
    }

    // Body below Week Strip: Boarding-Pass Hero Card + Upcoming Queue
    let body_y = ay + strip_h + 10.0;
    let body_h = (ah - strip_h - 10.0).max(60.0);
    let rows = app.build_agenda_rows_for_selected();
    if rows.is_empty() {
        let s = app.lang.strings();
        let signed_in = app.google_auth.lock().is_ok_and(|g| g.is_signed_in());
        let configured = app.google_auth.lock().is_ok_and(|g| g.is_configured());
        let (text, btn) = if !configured {
            (s.agenda_not_configured, None)
        } else if app.calendar_connecting {
            (s.agenda_connecting, Some(s.common_cancel))
        } else if !signed_in {
            (
                app.calendar_error.as_deref().unwrap_or(s.agenda_signed_out),
                Some(s.agenda_connect),
            )
        } else if let Some(ref err) = app.calendar_error {
            (err.as_str(), None)
        } else if app.calendar_selected_date == today && Local::now().hour() >= 18 {
            (s.agenda_nothing_left, None)
        } else {
            (s.agenda_free, None)
        };
        let cy = body_y + (body_h - if btn.is_some() { 96.0 } else { 64.0 }) * 0.5;
        draw_companion_sprite(
            ctx.factories,
            ctx.surf,
            &app.idle_companion,
            ax + (aw - 40.0) / 2.0,
            cy,
            40.0,
        );
        ctx.surf.draw_text(
            ctx.factories,
            text,
            RectF::new(ax + 24.0, cy + 42.0, (aw - 48.0).max(80.0), 24.0),
            TextStyle::new(FontKind::Ui, 12.5, TEXT_SECONDARY)
                .align(HAlign::Center, VAlign::Top)
                .wrap(),
        );
        if let Some(lbl) = btn {
            let bw = (ctx
                .factories
                .measure_text(
                    lbl,
                    aw - 48.0,
                    TextStyle::measure(FontKind::Ui, 12.0).semibold(),
                )
                .0
                + 28.0)
                .max(96.0);
            let btn_rect = RectF::new(ax + (aw - bw) / 2.0, cy + 70.0, bw, 28.0);
            draw_pill_button(
                ctx.factories,
                ctx.surf,
                btn_rect,
                None,
                lbl,
                true,
                (
                    app.hover == HoverTarget::AgendaEmptyBtn,
                    app.pressed == HoverTarget::AgendaEmptyBtn,
                ),
            );
            if ctx.interactive {
                ctx.hits.push(btn_rect, HoverTarget::AgendaEmptyBtn);
            }
        }
        return;
    }

    // Pick hero event (first non-header `is_now` or first non-past event, else first event)
    let event_indices: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| !r.is_header)
        .map(|(i, _)| i)
        .collect();
    let hero_idx = event_indices
        .iter()
        .copied()
        .find(|&i| rows[i].is_now)
        .or_else(|| event_indices.iter().copied().find(|&i| !rows[i].is_past))
        .or_else(|| event_indices.first().copied());

    let Some(h_idx) = hero_idx else {
        return;
    };
    let hero = &rows[h_idx];
    let queue_indices: Vec<usize> = event_indices.into_iter().filter(|&i| i != h_idx).collect();

    let hero_w = if queue_indices.is_empty() {
        aw
    } else {
        (aw * 0.56).max(320.0)
    };
    let hero_rect = RectF::new(ax, body_y, hero_w, body_h);
    ctx.surf.fill_rounded_rect(hero_rect, 18.0, SURFACE_STEP);
    ctx.surf
        .draw_rounded_rect(hero_rect, 18.0, HAIRLINE, 1.0, None);

    let mut join_w = 0.0_f32;
    if hero.meeting_url.is_some() && !hero.is_past {
        let lbl = app.lang.strings().agenda_join;
        let bw = (ctx
            .factories
            .measure_text(
                lbl,
                100.0,
                TextStyle::measure(FontKind::Ui, 12.0).semibold(),
            )
            .0
            + 34.0)
            .max(72.0);
        let bh = 30.0;
        let join_rect = RectF::new(
            ax + hero_w - 16.0 - bw,
            body_y + (body_h - bh) * 0.5,
            bw,
            bh,
        );
        draw_pill_button(
            ctx.factories,
            ctx.surf,
            join_rect,
            Some("lucide:video"),
            lbl,
            true,
            (
                app.hover == HoverTarget::AgendaJoin(h_idx),
                app.pressed == HoverTarget::AgendaJoin(h_idx),
            ),
        );
        if ctx.interactive {
            ctx.hits.push(join_rect, HoverTarget::AgendaJoin(h_idx));
        }
        join_w = bw + 12.0;
    }

    let h_tx = ax + 18.0;
    let h_tw = (hero_w - 36.0 - join_w).max(80.0);
    let h_cy = body_y + (body_h - 64.0) * 0.5;
    ctx.surf.draw_svg_icon(
        ctx.factories,
        "lucide:clock",
        (h_tx, h_cy + 2.0),
        12.0,
        SIGNAL_AMBER,
        1.6,
    );
    ctx.surf.draw_text(
        ctx.factories,
        &hero.time,
        RectF::new(h_tx + 18.0, h_cy, (h_tw - 18.0).max(40.0), 16.0),
        TextStyle::new(FontKind::Num, 12.0, SIGNAL_AMBER)
            .semibold()
            .align(HAlign::Left, VAlign::Center)
            .tabular()
            .ellipsis(),
    );
    ctx.surf.draw_text(
        ctx.factories,
        &hero.title,
        RectF::new(h_tx, h_cy + 20.0, h_tw, 24.0),
        TextStyle::new(FontKind::Display, 16.5, TEXT_PRIMARY)
            .semibold()
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );
    ctx.surf.draw_text(
        ctx.factories,
        &hero.detail,
        RectF::new(h_tx, h_cy + 46.0, h_tw, 18.0),
        TextStyle::new(FontKind::Ui, 12.0, TEXT_SECONDARY)
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );

    if !queue_indices.is_empty() {
        let qx = ax + hero_w + 16.0;
        let qw = (ax + aw - qx).max(120.0);
        if ctx.interactive {
            ctx.hits.scroll_rect = Some(RectF::new(qx, body_y, qw, body_h));
        }
        let row_h = 36.0_f32;
        let total_h = (queue_indices.len() as f32) * row_h;
        let max_scroll = (total_h - body_h).max(0.0) as f64;
        app.agenda_scroll = app.agenda_scroll.clamp(0.0, max_scroll);
        let scroll = app.agenda_scroll as f32;

        ctx.surf.push_clip(qx, body_y, qw, body_h);
        for (pos, &idx) in queue_indices.iter().enumerate() {
            let row = &rows[idx];
            let ry = body_y - scroll + (pos as f32) * row_h;
            if ry + row_h < body_y || ry > body_y + body_h {
                continue;
            }
            if pos > 0 {
                ctx.surf.fill_rect(qx, ry, qw, 1.0, HAIRLINE);
            }
            let mut q_join_w = 0.0_f32;
            if row.meeting_url.is_some() && !row.is_past {
                let lbl = app.lang.strings().agenda_join;
                let bw = 54.0_f32;
                let join_rect = RectF::new(qx + qw - bw, ry + 6.0, bw, 24.0);
                draw_pill_button(
                    ctx.factories,
                    ctx.surf,
                    join_rect,
                    None,
                    lbl,
                    false,
                    (
                        app.hover == HoverTarget::AgendaJoin(idx),
                        app.pressed == HoverTarget::AgendaJoin(idx),
                    ),
                );
                if ctx.interactive {
                    ctx.hits.push(join_rect, HoverTarget::AgendaJoin(idx));
                }
                q_join_w = bw + 8.0;
            }
            let time_w = 44.0_f32;
            ctx.surf.draw_text(
                ctx.factories,
                &row.title,
                RectF::new(qx, ry, (qw - time_w - q_join_w - 8.0).max(40.0), row_h),
                TextStyle::new(
                    FontKind::Ui,
                    12.5,
                    if row.is_past { TEXT_HINT } else { TEXT_PRIMARY },
                )
                .align(HAlign::Left, VAlign::Center)
                .ellipsis(),
            );
            ctx.surf.draw_text(
                ctx.factories,
                &row.time,
                RectF::new(qx + qw - q_join_w - time_w, ry, time_w, row_h),
                TextStyle::new(FontKind::Num, 11.5, TEXT_HINT)
                    .align(HAlign::Right, VAlign::Center)
                    .tabular(),
            );
        }
        ctx.surf.pop_clip();
    }
}
