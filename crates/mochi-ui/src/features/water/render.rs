use chrono::Local;

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::features::widgets::render::{
    draw_circle_button, draw_day_bars, draw_pill_button, rounded_rect_geom,
};
use crate::render::{RectF, RenderCtx};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{
    EDGE_STROKE, HAIRLINE, RECESSED_BG, SIGNAL_AMBER, SIGNAL_SOFT, SURFACE_HI, TEXT_HINT,
    TEXT_PRIMARY, TEXT_SECONDARY,
};

pub(crate) fn draw_water_page(app: &NotchApp, ctx: &mut RenderCtx<'_>, rect: RectF) {
    let wx = rect.x + 20.0;
    let wy = rect.y + 6.0;
    let ww = rect.w - 40.0;
    let wh = (rect.h - 14.0).max(110.0);
    let s = app.lang.strings();

    let today_ml = app.water_today_ml();
    let goal_ml = app.store.data.water.goal_ml.max(1);
    let frac = (f64::from(today_ml) / f64::from(goal_ml)).clamp(0.0, 1.0) as f32;
    let pct = (frac * 100.0).round() as i32;

    // Left: Curved Liquid Vessel Tank (92px wide)
    let tank_w = 92.0_f32;
    let tank_h = wh;
    let tank_r = 26.0_f32;
    let tank_rect = RectF::new(wx, wy, tank_w, tank_h);
    ctx.surf.fill_rounded_rect(tank_rect, tank_r, RECESSED_BG);
    if let Some(tgeom) = rounded_rect_geom(ctx.factories, wx, wy, tank_w, tank_h, tank_r) {
        let fill_h = (tank_h * frac).max(if today_ml > 0 { 18.0 } else { 0.0 });
        if fill_h > 0.5 {
            let fy = wy + tank_h - fill_h;
            ctx.surf.push_layer(tank_rect, 1.0, Some(&tgeom), None);
            ctx.surf.fill_rect(wx, fy, tank_w, fill_h, SIGNAL_SOFT);
            ctx.surf.fill_rect(wx, fy, tank_w, 2.0, SIGNAL_AMBER);
            ctx.surf.pop_layer();
        }
    }
    ctx.surf
        .draw_rounded_rect(tank_rect, tank_r, EDGE_STROKE, 1.0, None);
    let pct_s = format!("{pct}%");
    ctx.surf.draw_text(
        ctx.factories,
        &pct_s,
        RectF::new(wx, wy + tank_h * 0.52, tank_w, 28.0),
        TextStyle::new(FontKind::Num, 18.0, SIGNAL_AMBER)
            .semibold()
            .align(HAlign::Center, VAlign::Center)
            .tabular(),
    );

    // Middle: Readout + Quick Add + Undo
    let mx = wx + tank_w + 18.0;
    let right_w = 148.0_f32;
    let div_x = wx + ww - right_w - 16.0;
    let mw = (div_x - 14.0 - mx).max(140.0);
    let my = wy + (wh - 124.0) * 0.5;

    ctx.surf.draw_text(
        ctx.factories,
        s.tab_water,
        RectF::new(mx, my, mw, 16.0),
        TextStyle::new(FontKind::Ui, 11.5, TEXT_HINT).align(HAlign::Left, VAlign::Top),
    );
    let today_s = app.lang.format_int(i64::from(today_ml));
    let goal_s = format!(" / {} ml", app.lang.format_int(i64::from(goal_ml)));
    let tw = ctx
        .factories
        .measure_text(
            &today_s,
            mw,
            TextStyle::measure(FontKind::Num, 30.0).semibold().tabular(),
        )
        .0;
    ctx.surf.draw_text(
        ctx.factories,
        &today_s,
        RectF::new(mx, my + 18.0, tw + 4.0, 36.0),
        TextStyle::new(FontKind::Num, 30.0, TEXT_PRIMARY)
            .semibold()
            .align(HAlign::Left, VAlign::Top)
            .tabular(),
    );
    ctx.surf.draw_text(
        ctx.factories,
        &goal_s,
        RectF::new(mx + tw + 2.0, my + 31.0, (mw - tw - 2.0).max(20.0), 20.0),
        TextStyle::new(FontKind::Ui, 12.5, TEXT_HINT)
            .align(HAlign::Left, VAlign::Top)
            .ellipsis(),
    );

    let btn_y = my + 64.0;
    let cup_s = format!("+{} ml", app.store.data.water.cup_ml);
    let add_w = (ctx
        .factories
        .measure_text(
            &cup_s,
            120.0,
            TextStyle::measure(FontKind::Ui, 12.0).semibold(),
        )
        .0
        + 38.0)
        .clamp(88.0, 124.0);
    let add_rect = RectF::new(mx, btn_y, add_w, 30.0);
    draw_pill_button(
        ctx.factories,
        ctx.surf,
        add_rect,
        Some("lucide:droplet"),
        &cup_s,
        true,
        (
            app.hover == HoverTarget::WaterDrink,
            app.pressed == HoverTarget::WaterDrink,
        ),
    );
    if ctx.interactive {
        ctx.hits.push(add_rect, HoverTarget::WaterDrink);
    }

    let undo_rect = RectF::square(mx + add_w + 8.0, btn_y, 30.0);
    draw_circle_button(
        ctx.factories,
        ctx.surf,
        undo_rect,
        "lucide:rotate-ccw",
        12.0,
        (SURFACE_HI, TEXT_SECONDARY),
        (
            app.hover == HoverTarget::WaterUndo,
            app.pressed == HoverTarget::WaterUndo,
        ),
    );
    if ctx.interactive {
        ctx.hits.push(undo_rect, HoverTarget::WaterUndo);
    }

    let rem_txt = if app.store.data.water.reminders_enabled {
        format!("Every {} min", app.store.data.water.reminder_minutes)
    } else {
        s.water_undo.to_string()
    };
    if app.store.data.water.reminders_enabled {
        ctx.surf.draw_text(
            ctx.factories,
            &rem_txt,
            RectF::new(mx, btn_y + 38.0, mw, 16.0),
            TextStyle::new(FontKind::Ui, 11.5, TEXT_SECONDARY)
                .align(HAlign::Left, VAlign::Top)
                .ellipsis(),
        );
    }

    // Vertical Hairline Divider
    ctx.surf
        .fill_rect(div_x, wy + 6.0, 1.0, (wh - 12.0).max(20.0), HAIRLINE);

    // Right: 7-Day Rhythm
    let rx = div_x + 16.0;
    let ry = wy + (wh - 112.0) * 0.5;
    ctx.surf.draw_text(
        ctx.factories,
        "7-day rhythm",
        RectF::new(rx, ry, right_w, 16.0),
        TextStyle::new(FontKind::Ui, 11.0, TEXT_HINT).align(HAlign::Left, VAlign::Top),
    );
    let today_date = Local::now().date_naive();
    let mut wdays = Vec::with_capacity(7);
    for i in 0..7 {
        let d = today_date - chrono::Duration::days(6 - i);
        let k = d.format("%Y-%m-%d").to_string();
        let val = f64::from(app.store.data.water.days.get(&k).copied().unwrap_or(0));
        wdays.push((d, val));
    }
    let wmax = wdays.iter().map(|x| x.1).fold(f64::from(goal_ml), f64::max);
    draw_day_bars(
        ctx.factories,
        ctx.surf,
        app.lang,
        RectF::new(rx, ry + 24.0, right_w, 68.0),
        &wdays,
        wmax,
        (SIGNAL_AMBER, SURFACE_HI),
    );
}
