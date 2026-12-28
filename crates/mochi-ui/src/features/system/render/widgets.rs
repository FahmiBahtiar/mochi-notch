use std::collections::VecDeque;

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::render::{RectF, RenderCtx};
use crate::theme::{Color, RECESSED_BG, SIGNAL_AMBER, SURFACE_HI, TEXT_PRIMARY, TEXT_SECONDARY};

pub(super) fn draw_metric_bar_row(
    ctx: &mut RenderCtx<'_>,
    rect: RectF,
    label: &str,
    value: &str,
    fraction: f32,
) {
    ctx.surf.draw_text(
        ctx.factories,
        label,
        RectF::new(rect.x, rect.y, rect.w * 0.52, 14.0),
        TextStyle::new(FontKind::Ui, 10.5, TEXT_SECONDARY)
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );
    ctx.surf.draw_text(
        ctx.factories,
        value,
        RectF::new(rect.x + rect.w * 0.45, rect.y, rect.w * 0.55, 14.0),
        TextStyle::new(FontKind::Num, 10.5, TEXT_PRIMARY)
            .align(HAlign::Right, VAlign::Center)
            .tabular()
            .ellipsis(),
    );
    draw_progress_bar(
        ctx,
        RectF::new(rect.x, rect.y + 17.0, rect.w, 5.0),
        fraction,
    );
}

pub(super) fn draw_progress_bar(ctx: &mut RenderCtx<'_>, rect: RectF, fraction: f32) {
    ctx.surf.fill_rounded_rect(rect, rect.h * 0.5, RECESSED_BG);
    let f = fraction.clamp(0.0, 1.0);
    let fw = (rect.w * f).max(if f > 0.0 { rect.h } else { 0.0 });
    if fw > 0.0 {
        ctx.surf.fill_rounded_rect(
            RectF::new(rect.x, rect.y, fw, rect.h),
            rect.h * 0.5,
            SIGNAL_AMBER,
        );
    }
}

pub(super) fn draw_sparkline(
    ctx: &mut RenderCtx<'_>,
    rect: RectF,
    history: &VecDeque<f32>,
    max_val: f32,
    color: Color,
) {
    if history.len() < 2 || rect.w <= 8.0 || rect.h <= 8.0 {
        ctx.surf.fill_rounded_rect(
            RectF::new(rect.x, rect.y + rect.h - 2.0, rect.w, 2.0),
            1.0,
            SURFACE_HI,
        );
        return;
    }
    let denom = max_val.max(1.0);
    let n = history.len();
    let mut pts = Vec::with_capacity(n);
    for (i, &v) in history.iter().enumerate() {
        let fx = (i as f32) / ((n - 1) as f32);
        let fy = (v / denom).clamp(0.0, 1.0);
        let px = rect.x + fx * rect.w;
        let py = rect.y + rect.h - fy * (rect.h - 4.0) - 2.0;
        pts.push((px, py));
    }
    ctx.surf.draw_smooth_curve_with_fill(
        ctx.factories,
        &pts,
        rect.y + rect.h,
        (color, 1.5),
        (color.with_alpha(0.28), color.with_alpha(0.0)),
    );
}
