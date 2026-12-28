use std::collections::VecDeque;

use mochi_winrt::mochi_system::telemetry::{
    SystemSnapshot, format_bytes, format_gb_pair, format_mbps, format_mhz_as_ghz, format_rate_bytes,
};
use mochi_winrt::strings::fmt2;

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::render::{RectF, RenderCtx};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{
    HAIRLINE, SIGNAL_AMBER, SURFACE_HI, SURFACE_STEP, TEXT_HINT, TEXT_PRIMARY, TEXT_SECONDARY,
};

use super::widgets::draw_sparkline;

pub(super) fn draw_overview(
    app: &NotchApp,
    ctx: &mut RenderCtx<'_>,
    snap: &SystemSnapshot,
    rect: RectF,
) {
    let s = app.lang.strings();
    let gap = 8.0_f32;
    let card_w = ((rect.w - gap * 3.0) / 4.0).max(140.0);
    let card_h = rect.h;

    // 1. CPU Card
    let cpu_sub = snap
        .cpu
        .current_mhz
        .or(snap.cpu.base_mhz)
        .map(format_mhz_as_ghz)
        .unwrap_or_else(|| {
            fmt2(
                s.sys_cores,
                &snap.cpu.physical_cores.to_string(),
                &snap.cpu.logical_cores.to_string(),
            )
        });
    draw_overview_card(
        app,
        ctx,
        RectF::new(rect.x, rect.y, card_w, card_h),
        HoverTarget::SystemOverviewCard(1),
        "lucide:cpu",
        s.sys_cpu,
        &format!("{:.0}%", snap.cpu.usage_pct),
        &cpu_sub,
        &snap.cpu.name,
        &app.system_history.cpu_pct,
        100.0,
    );

    // 2. GPU Card
    let gpu = snap.primary_gpu();
    let gpu_val = gpu
        .and_then(|g| g.usage_pct)
        .map_or_else(|| "—".to_string(), |u| format!("{u:.0}%"));
    let gpu_sub = gpu
        .map(|g| {
            if g.vram_total_bytes > 0 && (!g.is_integrated || g.shared_total_bytes == 0) {
                format_gb_pair(g.vram_used_bytes, g.vram_total_bytes)
            } else if g.shared_total_bytes > 0 {
                format!(
                    "{} {}",
                    s.sys_shared,
                    format_gb_pair(g.shared_used_bytes, g.shared_total_bytes)
                )
            } else {
                g.vendor.clone()
            }
        })
        .unwrap_or_else(|| s.sys_no_gpu.to_string());
    let gpu_foot = gpu.map_or("", |g| g.name.as_str());
    draw_overview_card(
        app,
        ctx,
        RectF::new(rect.x + (card_w + gap), rect.y, card_w, card_h),
        HoverTarget::SystemOverviewCard(2),
        "lucide:layers",
        s.sys_gpu,
        &gpu_val,
        &gpu_sub,
        gpu_foot,
        &app.system_history.gpu_pct,
        100.0,
    );

    // 3. RAM Card
    let ram_val = format!("{:.0}%", snap.memory.usage_pct);
    let ram_sub = format_gb_pair(snap.memory.used_bytes, snap.memory.total_bytes);
    let ram_foot = snap
        .memory
        .speed_mts
        .map(|sp| format!("{sp} MT/s"))
        .unwrap_or_else(|| {
            format!(
                "{} {}",
                s.sys_cached,
                format_bytes(snap.memory.cached_bytes)
            )
        });
    draw_overview_card(
        app,
        ctx,
        RectF::new(rect.x + 2.0 * (card_w + gap), rect.y, card_w, card_h),
        HoverTarget::SystemOverviewCard(3),
        "lucide:hard-drive",
        s.sys_ram,
        &ram_val,
        &ram_sub,
        &ram_foot,
        &app.system_history.ram_pct,
        100.0,
    );

    // 4. Network & Disk Card
    let net_val = format_mbps(snap.total_rx_bytes_per_sec);
    let net_sub = format!("↑ {}", format_mbps(snap.total_tx_bytes_per_sec));
    let disk_foot = format!(
        "{} {} · {} {}",
        s.sys_disk,
        format_rate_bytes(snap.disk.read_bytes_per_sec + snap.disk.write_bytes_per_sec),
        snap.disk.volumes.first().map_or("", |v| v.mount.as_str()),
        snap.disk
            .volumes
            .first()
            .map_or_else(String::new, |v| format_bytes(v.free_bytes))
    );
    let net_max = app
        .system_history
        .net_rx_mbps
        .iter()
        .copied()
        .fold(10.0_f32, f32::max);
    draw_overview_card(
        app,
        ctx,
        RectF::new(rect.x + 3.0 * (card_w + gap), rect.y, card_w, card_h),
        HoverTarget::SystemOverviewCard(4),
        "lucide:activity",
        s.sys_network,
        &net_val,
        &net_sub,
        &disk_foot,
        &app.system_history.net_rx_mbps,
        net_max,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_overview_card(
    app: &NotchApp,
    ctx: &mut RenderCtx<'_>,
    rect: RectF,
    target: HoverTarget,
    icon: &str,
    title: &str,
    hero: &str,
    sub: &str,
    footer: &str,
    history: &VecDeque<f32>,
    max_val: f32,
) {
    let hov = app.hover == target;
    ctx.surf
        .fill_rounded_rect(rect, 14.0, if hov { SURFACE_HI } else { SURFACE_STEP });
    ctx.surf.draw_rounded_rect(rect, 14.0, HAIRLINE, 1.0, None);

    ctx.surf.draw_svg_icon(
        ctx.factories,
        icon,
        (rect.x + 10.0, rect.y + 10.0),
        12.0,
        SIGNAL_AMBER,
        1.6,
    );
    ctx.surf.draw_text(
        ctx.factories,
        title,
        RectF::new(rect.x + 26.0, rect.y + 8.0, rect.w - 36.0, 16.0),
        TextStyle::new(FontKind::Ui, 11.0, TEXT_SECONDARY)
            .semibold()
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );
    ctx.surf.draw_text(
        ctx.factories,
        hero,
        RectF::new(rect.x + 10.0, rect.y + 26.0, rect.w - 20.0, 26.0),
        TextStyle::new(FontKind::Num, 20.0, TEXT_PRIMARY)
            .semibold()
            .align(HAlign::Left, VAlign::Center)
            .tabular()
            .ellipsis(),
    );
    ctx.surf.draw_text(
        ctx.factories,
        sub,
        RectF::new(rect.x + 10.0, rect.y + 52.0, rect.w - 20.0, 14.0),
        TextStyle::new(FontKind::Num, 10.5, TEXT_SECONDARY)
            .align(HAlign::Left, VAlign::Center)
            .tabular()
            .ellipsis(),
    );

    let spark_rect = RectF::new(
        rect.x + 10.0,
        rect.y + 70.0,
        rect.w - 20.0,
        (rect.h - 94.0).max(24.0),
    );
    draw_sparkline(ctx, spark_rect, history, max_val, SIGNAL_AMBER);

    ctx.surf.draw_text(
        ctx.factories,
        footer,
        RectF::new(rect.x + 10.0, rect.y + rect.h - 20.0, rect.w - 20.0, 14.0),
        TextStyle::new(FontKind::Ui, 10.0, TEXT_HINT)
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );
    if ctx.interactive {
        ctx.hits.push(rect, target);
    }
}
