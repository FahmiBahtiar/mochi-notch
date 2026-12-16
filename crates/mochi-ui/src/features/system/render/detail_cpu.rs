use mochi_winrt::mochi_system::telemetry::{SystemSnapshot, format_mhz_as_ghz};
use mochi_winrt::strings::fmt2;

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::render::{RectF, RenderCtx};
use crate::state::NotchApp;
use crate::theme::{HAIRLINE, SIGNAL_AMBER, SURFACE_STEP, TEXT_HINT, TEXT_PRIMARY, TEXT_SECONDARY};

use super::widgets::{draw_progress_bar, draw_sparkline};

pub(super) fn draw_cpu_detail(
    app: &NotchApp,
    ctx: &mut RenderCtx<'_>,
    snap: &SystemSnapshot,
    rect: RectF,
) {
    let s = app.lang.strings();
    let left_w = 260.0_f32;
    let left_rect = RectF::new(rect.x, rect.y, left_w, rect.h);
    ctx.surf.fill_rounded_rect(left_rect, 14.0, SURFACE_STEP);
    ctx.surf
        .draw_rounded_rect(left_rect, 14.0, HAIRLINE, 1.0, None);

    ctx.surf.draw_text(
        ctx.factories,
        &snap.cpu.name,
        RectF::new(rect.x + 12.0, rect.y + 10.0, left_w - 24.0, 16.0),
        TextStyle::new(FontKind::Ui, 11.5, TEXT_PRIMARY)
            .semibold()
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );
    ctx.surf.draw_text(
        ctx.factories,
        &format!("{:.1}%", snap.cpu.usage_pct),
        RectF::new(rect.x + 12.0, rect.y + 28.0, 110.0, 32.0),
        TextStyle::new(FontKind::Num, 26.0, SIGNAL_AMBER)
            .semibold()
            .align(HAlign::Left, VAlign::Center)
            .tabular(),
    );
    let clk = snap
        .cpu
        .current_mhz
        .or(snap.cpu.base_mhz)
        .map(format_mhz_as_ghz)
        .unwrap_or_default();
    let cores_str = fmt2(
        s.sys_cores,
        &snap.cpu.physical_cores.to_string(),
        &snap.cpu.logical_cores.to_string(),
    );
    ctx.surf.draw_text(
        ctx.factories,
        &format!("{clk} · {cores_str}"),
        RectF::new(rect.x + 120.0, rect.y + 34.0, left_w - 132.0, 20.0),
        TextStyle::new(FontKind::Num, 11.0, TEXT_SECONDARY)
            .align(HAlign::Right, VAlign::Center)
            .tabular()
            .ellipsis(),
    );
    draw_sparkline(
        ctx,
        RectF::new(rect.x + 12.0, rect.y + 66.0, left_w - 24.0, 44.0),
        &app.system_history.cpu_pct,
        100.0,
        SIGNAL_AMBER,
    );
    let proc_str = fmt2(
        s.sys_processes,
        &snap.cpu.processes.to_string(),
        &snap.cpu.threads.to_string(),
    );
    ctx.surf.draw_text(
        ctx.factories,
        &proc_str,
        RectF::new(rect.x + 12.0, rect.y + rect.h - 22.0, left_w - 24.0, 14.0),
        TextStyle::new(FontKind::Num, 10.5, TEXT_HINT)
            .align(HAlign::Left, VAlign::Center)
            .tabular()
            .ellipsis(),
    );

    // Right: Per-Core Utilization Bars
    let rx = rect.x + left_w + 10.0;
    let rw = (rect.w - left_w - 10.0).max(200.0);
    let right_rect = RectF::new(rx, rect.y, rw, rect.h);
    ctx.surf.fill_rounded_rect(right_rect, 14.0, SURFACE_STEP);
    ctx.surf
        .draw_rounded_rect(right_rect, 14.0, HAIRLINE, 1.0, None);

    let cores = &snap.cpu.per_core_pct;
    if cores.is_empty() {
        return;
    }
    let n = cores.len().min(32);
    let cols = if n <= 8 {
        2
    } else if n <= 16 {
        4
    } else {
        8
    };
    let rows = n.div_ceil(cols).max(1);
    let pad = 10.0_f32;
    let gap_x = 8.0_f32;
    let gap_y = 6.0_f32;
    let cell_w = ((rw - 2.0 * pad - gap_x * ((cols - 1) as f32)) / (cols as f32)).max(24.0);
    let cell_h =
        ((rect.h - 2.0 * pad - gap_y * ((rows - 1) as f32)) / (rows as f32)).clamp(12.0, 28.0);

    for (i, &pct) in cores.iter().take(n).enumerate() {
        let c = i % cols;
        let r = i / cols;
        let cx = rx + pad + (c as f32) * (cell_w + gap_x);
        let cy = rect.y + pad + (r as f32) * (cell_h + gap_y);
        let bar_y = cy + cell_h - 5.0;
        ctx.surf.draw_text(
            ctx.factories,
            &format!("C{i}"),
            RectF::new(cx, cy, 24.0, (cell_h - 6.0).max(10.0)),
            TextStyle::new(FontKind::Num, 9.5, TEXT_HINT)
                .align(HAlign::Left, VAlign::Center)
                .tabular(),
        );
        ctx.surf.draw_text(
            ctx.factories,
            &format!("{pct:.0}%"),
            RectF::new(
                cx + 20.0,
                cy,
                (cell_w - 20.0).max(16.0),
                (cell_h - 6.0).max(10.0),
            ),
            TextStyle::new(FontKind::Num, 9.5, TEXT_PRIMARY)
                .align(HAlign::Right, VAlign::Center)
                .tabular(),
        );
        draw_progress_bar(ctx, RectF::new(cx, bar_y, cell_w, 4.0), pct / 100.0);
    }
}
