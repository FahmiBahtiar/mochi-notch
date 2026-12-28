use mochi_winrt::mochi_system::telemetry::{SystemSnapshot, format_gb_pair};

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::render::{RectF, RenderCtx};
use crate::state::NotchApp;
use crate::theme::{HAIRLINE, SIGNAL_AMBER, SURFACE_STEP, TEXT_HINT, TEXT_PRIMARY, TEXT_SECONDARY};

use super::widgets::draw_metric_bar_row;

pub(super) fn draw_gpu_detail(
    app: &NotchApp,
    ctx: &mut RenderCtx<'_>,
    snap: &SystemSnapshot,
    rect: RectF,
) {
    let s = app.lang.strings();
    if snap.gpus.is_empty() {
        ctx.surf.draw_text(
            ctx.factories,
            s.sys_no_gpu,
            rect,
            TextStyle::new(FontKind::Ui, 12.5, TEXT_SECONDARY)
                .align(HAlign::Center, VAlign::Center),
        );
        return;
    }
    let count = snap.gpus.len().min(2);
    let gap = 10.0_f32;
    let card_w = ((rect.w - gap * ((count - 1) as f32)) / (count as f32)).max(220.0);

    for (i, gpu) in snap.gpus.iter().take(count).enumerate() {
        let gx = rect.x + (i as f32) * (card_w + gap);
        let grect = RectF::new(gx, rect.y, card_w, rect.h);
        ctx.surf.fill_rounded_rect(grect, 14.0, SURFACE_STEP);
        ctx.surf.draw_rounded_rect(grect, 14.0, HAIRLINE, 1.0, None);

        ctx.surf.draw_text(
            ctx.factories,
            &gpu.name,
            RectF::new(gx + 12.0, rect.y + 10.0, card_w - 84.0, 18.0),
            TextStyle::new(FontKind::Ui, 12.0, TEXT_PRIMARY)
                .semibold()
                .align(HAlign::Left, VAlign::Center)
                .ellipsis(),
        );
        let load_str = gpu
            .usage_pct
            .map_or_else(|| "—".to_string(), |u| format!("{u:.0}%"));
        ctx.surf.draw_text(
            ctx.factories,
            &load_str,
            RectF::new(gx + card_w - 72.0, rect.y + 8.0, 60.0, 22.0),
            TextStyle::new(FontKind::Num, 18.0, SIGNAL_AMBER)
                .semibold()
                .align(HAlign::Right, VAlign::Center)
                .tabular(),
        );

        let mut y = rect.y + 36.0;
        if gpu.vram_total_bytes > 0 {
            let frac = (gpu.vram_used_bytes as f64 / gpu.vram_total_bytes as f64) as f32;
            draw_metric_bar_row(
                ctx,
                RectF::new(gx + 12.0, y, card_w - 24.0, 24.0),
                s.sys_vram,
                &format_gb_pair(gpu.vram_used_bytes, gpu.vram_total_bytes),
                frac,
            );
            y += 28.0;
        }
        if gpu.shared_total_bytes > 0 {
            let frac = (gpu.shared_used_bytes as f64 / gpu.shared_total_bytes as f64) as f32;
            draw_metric_bar_row(
                ctx,
                RectF::new(gx + 12.0, y, card_w - 24.0, 24.0),
                s.sys_shared,
                &format_gb_pair(gpu.shared_used_bytes, gpu.shared_total_bytes),
                frac,
            );
            y += 28.0;
        }

        let mut extras = Vec::new();
        if let Some(t) = gpu.temp_c {
            extras.push(format!("{t:.0}°C"));
        }
        if let Some(w) = gpu.power_watts {
            extras.push(format!("{w:.0}W"));
        }
        if let Some(c) = gpu.core_clock_mhz {
            extras.push(format!("{c} MHz"));
        }
        if let Some(f) = gpu.fan_pct {
            extras.push(format!("Fan {f}%"));
        }
        if !extras.is_empty() {
            ctx.surf.draw_text(
                ctx.factories,
                &extras.join(" · "),
                RectF::new(gx + 12.0, y + 2.0, card_w - 24.0, 16.0),
                TextStyle::new(FontKind::Num, 11.0, TEXT_SECONDARY)
                    .align(HAlign::Left, VAlign::Center)
                    .tabular()
                    .ellipsis(),
            );
        }
        if !gpu.driver_version.is_empty() {
            ctx.surf.draw_text(
                ctx.factories,
                &format!("{} {}", s.sys_driver, gpu.driver_version),
                RectF::new(gx + 12.0, rect.y + rect.h - 22.0, card_w - 24.0, 14.0),
                TextStyle::new(FontKind::Num, 10.0, TEXT_HINT)
                    .align(HAlign::Left, VAlign::Center)
                    .tabular()
                    .ellipsis(),
            );
        }
    }
}
