use std::collections::VecDeque;

use mochi_winrt::mochi_system::telemetry::{
    SystemSnapshot, SystemSubTab, format_bytes, format_gb_pair, format_mbps, format_mhz_as_ghz,
    format_rate_bytes, format_uptime,
};
use mochi_winrt::strings::{fmt1, fmt2};

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::render::{RectF, RenderCtx};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{
    Color, HAIRLINE, HOVER_FILL, RECESSED_BG, SIGNAL_AMBER, SIGNAL_SOFT, SURFACE_HI, SURFACE_STEP,
    TEXT_HINT, TEXT_PRIMARY, TEXT_SECONDARY,
};

pub(crate) fn draw_system_page(app: &mut NotchApp, ctx: &mut RenderCtx<'_>, rect: RectF) {
    let sx = rect.x + 20.0;
    let sy = rect.y + 2.0;
    let sw = rect.w - 40.0;
    let sh = (rect.h - 8.0).max(120.0);
    let s = app.lang.strings();

    // Top Sub-Tab Pill Bar (y = sy .. sy + 24)
    let sub_labels = [
        s.sys_overview,
        s.sys_cpu,
        s.sys_gpu,
        s.sys_mem_disk,
        s.sys_network,
    ];
    let mut px = sx;
    for (idx, lbl) in sub_labels.iter().enumerate() {
        let lw = ctx
            .factories
            .measure_text(
                lbl,
                120.0,
                TextStyle::measure(FontKind::Ui, 11.0).semibold(),
            )
            .0;
        let pw = (lw + 18.0).max(52.0);
        let prect = RectF::new(px, sy, pw, 22.0);
        let active = app.system_subtab as usize == idx;
        let hov = app.hover == HoverTarget::SystemSubTab(idx);
        let bg = if active {
            SIGNAL_SOFT
        } else if hov {
            HOVER_FILL
        } else {
            SURFACE_STEP
        };
        ctx.surf.fill_rounded_rect(prect, 11.0, bg);
        ctx.surf.draw_rounded_rect(
            prect,
            11.0,
            if active {
                SIGNAL_AMBER.with_alpha(0.55)
            } else {
                HAIRLINE
            },
            1.0,
            None,
        );
        ctx.surf.draw_text(
            ctx.factories,
            lbl,
            prect,
            TextStyle::new(
                FontKind::Ui,
                11.0,
                if active {
                    SIGNAL_AMBER
                } else if hov {
                    TEXT_PRIMARY
                } else {
                    TEXT_SECONDARY
                },
            )
            .with_semibold(active)
            .align(HAlign::Center, VAlign::Center),
        );
        if ctx.interactive {
            ctx.hits.push(prect, HoverTarget::SystemSubTab(idx));
        }
        px += pw + 6.0;
    }

    // Right side of sub-tab bar: Battery pill (if present) + Uptime
    if let Some(ref snap) = app.system_snapshot {
        let mut rx = sx + sw;
        let up_str = fmt1(s.sys_uptime, &format_uptime(snap.cpu.uptime_secs));
        let up_w = ctx
            .factories
            .measure_text(
                &up_str,
                120.0,
                TextStyle::measure(FontKind::Num, 10.5).tabular(),
            )
            .0
            + 4.0;
        rx -= up_w;
        ctx.surf.draw_text(
            ctx.factories,
            &up_str,
            RectF::new(rx, sy, up_w, 22.0),
            TextStyle::new(FontKind::Num, 10.5, TEXT_HINT)
                .align(HAlign::Right, VAlign::Center)
                .tabular(),
        );
        if let Some(ref bat) = snap.battery {
            let bat_str = if bat.charging {
                format!("{}% ⚡", bat.percent)
            } else {
                format!("{}%", bat.percent)
            };
            let bw = ctx
                .factories
                .measure_text(
                    &bat_str,
                    80.0,
                    TextStyle::measure(FontKind::Num, 10.5).tabular(),
                )
                .0
                + 24.0;
            rx -= bw + 8.0;
            let brect = RectF::new(rx, sy, bw, 22.0);
            ctx.surf.fill_rounded_rect(brect, 11.0, SURFACE_STEP);
            ctx.surf.draw_svg_icon(
                ctx.factories,
                if bat.charging {
                    "lucide:battery-charging"
                } else if bat.percent <= 20 {
                    "lucide:battery-low"
                } else {
                    "lucide:battery"
                },
                (rx + 7.0, sy + 5.5),
                11.0,
                if bat.charging || bat.percent <= 20 {
                    SIGNAL_AMBER
                } else {
                    TEXT_SECONDARY
                },
                1.6,
            );
            ctx.surf.draw_text(
                ctx.factories,
                &bat_str,
                RectF::new(rx + 20.0, sy, bw - 24.0, 22.0),
                TextStyle::new(FontKind::Num, 10.5, TEXT_PRIMARY)
                    .align(HAlign::Left, VAlign::Center)
                    .tabular(),
            );
        }
    }

    let body_y = sy + 28.0;
    let body_h = (sh - 28.0).max(90.0);
    let body_rect = RectF::new(sx, body_y, sw, body_h);

    let Some(snap) = app.system_snapshot.clone() else {
        ctx.surf.draw_text(
            ctx.factories,
            s.sys_sampling,
            body_rect,
            TextStyle::new(FontKind::Ui, 12.5, TEXT_SECONDARY)
                .align(HAlign::Center, VAlign::Center),
        );
        return;
    };

    match app.system_subtab {
        SystemSubTab::Overview => draw_overview(app, ctx, &snap, body_rect),
        SystemSubTab::Cpu => draw_cpu_detail(app, ctx, &snap, body_rect),
        SystemSubTab::Gpu => draw_gpu_detail(app, ctx, &snap, body_rect),
        SystemSubTab::MemoryDisk => draw_mem_disk_detail(app, ctx, &snap, body_rect),
        SystemSubTab::Network => draw_network_detail(app, ctx, &snap, body_rect),
    }
}

fn draw_overview(app: &NotchApp, ctx: &mut RenderCtx<'_>, snap: &SystemSnapshot, rect: RectF) {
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

fn draw_cpu_detail(app: &NotchApp, ctx: &mut RenderCtx<'_>, snap: &SystemSnapshot, rect: RectF) {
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

fn draw_gpu_detail(app: &NotchApp, ctx: &mut RenderCtx<'_>, snap: &SystemSnapshot, rect: RectF) {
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

fn draw_mem_disk_detail(
    app: &NotchApp,
    ctx: &mut RenderCtx<'_>,
    snap: &SystemSnapshot,
    rect: RectF,
) {
    let s = app.lang.strings();
    let gap = 10.0_f32;
    let half_w = (rect.w - gap) * 0.5;

    // Left: Memory
    let mrect = RectF::new(rect.x, rect.y, half_w, rect.h);
    ctx.surf.fill_rounded_rect(mrect, 14.0, SURFACE_STEP);
    ctx.surf.draw_rounded_rect(mrect, 14.0, HAIRLINE, 1.0, None);
    ctx.surf.draw_text(
        ctx.factories,
        s.sys_ram,
        RectF::new(rect.x + 12.0, rect.y + 10.0, 120.0, 16.0),
        TextStyle::new(FontKind::Ui, 12.0, TEXT_PRIMARY)
            .semibold()
            .align(HAlign::Left, VAlign::Center),
    );
    let mem_meta = snap
        .memory
        .speed_mts
        .map(|sp| {
            if let Some(ref ff) = snap.memory.form_factor {
                format!("{sp} MT/s · {ff}")
            } else {
                format!("{sp} MT/s")
            }
        })
        .unwrap_or_default();
    ctx.surf.draw_text(
        ctx.factories,
        &mem_meta,
        RectF::new(rect.x + 120.0, rect.y + 10.0, half_w - 132.0, 16.0),
        TextStyle::new(FontKind::Num, 10.5, TEXT_HINT)
            .align(HAlign::Right, VAlign::Center)
            .tabular(),
    );
    draw_metric_bar_row(
        ctx,
        RectF::new(rect.x + 12.0, rect.y + 32.0, half_w - 24.0, 24.0),
        &format!("{:.0}%", snap.memory.usage_pct),
        &format_gb_pair(snap.memory.used_bytes, snap.memory.total_bytes),
        snap.memory.usage_pct / 100.0,
    );
    let commit_frac = if snap.memory.commit_limit_bytes > 0 {
        (snap.memory.commit_used_bytes as f64 / snap.memory.commit_limit_bytes as f64) as f32
    } else {
        0.0
    };
    draw_metric_bar_row(
        ctx,
        RectF::new(rect.x + 12.0, rect.y + 62.0, half_w - 24.0, 24.0),
        s.sys_commit,
        &format_gb_pair(
            snap.memory.commit_used_bytes,
            snap.memory.commit_limit_bytes,
        ),
        commit_frac,
    );
    ctx.surf.draw_text(
        ctx.factories,
        &format!(
            "{}: {} · {}: {} / {}",
            s.sys_cached,
            format_bytes(snap.memory.cached_bytes),
            s.sys_pools,
            format_bytes(snap.memory.paged_pool_bytes),
            format_bytes(snap.memory.non_paged_pool_bytes)
        ),
        RectF::new(rect.x + 12.0, rect.y + rect.h - 24.0, half_w - 24.0, 16.0),
        TextStyle::new(FontKind::Num, 10.0, TEXT_HINT)
            .align(HAlign::Left, VAlign::Center)
            .tabular()
            .ellipsis(),
    );

    // Right: Disk
    let dx = rect.x + half_w + gap;
    let drect = RectF::new(dx, rect.y, half_w, rect.h);
    ctx.surf.fill_rounded_rect(drect, 14.0, SURFACE_STEP);
    ctx.surf.draw_rounded_rect(drect, 14.0, HAIRLINE, 1.0, None);
    ctx.surf.draw_text(
        ctx.factories,
        s.sys_disk,
        RectF::new(dx + 12.0, rect.y + 10.0, 110.0, 16.0),
        TextStyle::new(FontKind::Ui, 12.0, TEXT_PRIMARY)
            .semibold()
            .align(HAlign::Left, VAlign::Center),
    );
    ctx.surf.draw_text(
        ctx.factories,
        &format!(
            "{} {} · {} {}",
            s.sys_read,
            format_rate_bytes(snap.disk.read_bytes_per_sec),
            s.sys_write,
            format_rate_bytes(snap.disk.write_bytes_per_sec)
        ),
        RectF::new(dx + 100.0, rect.y + 10.0, half_w - 112.0, 16.0),
        TextStyle::new(FontKind::Num, 10.5, SIGNAL_AMBER)
            .align(HAlign::Right, VAlign::Center)
            .tabular()
            .ellipsis(),
    );

    let mut vy = rect.y + 34.0;
    for vol in snap.disk.volumes.iter().take(3) {
        let used = vol.total_bytes.saturating_sub(vol.free_bytes);
        let frac = if vol.total_bytes > 0 {
            (used as f64 / vol.total_bytes as f64) as f32
        } else {
            0.0
        };
        let title = if vol.label.is_empty() {
            vol.mount.clone()
        } else {
            format!("{} ({})", vol.mount, vol.label)
        };
        let val = format!("{} {}", format_bytes(vol.free_bytes), s.sys_free);
        draw_metric_bar_row(
            ctx,
            RectF::new(dx + 12.0, vy, half_w - 24.0, 24.0),
            &title,
            &val,
            frac,
        );
        vy += 28.0;
    }
}

fn draw_network_detail(
    app: &NotchApp,
    ctx: &mut RenderCtx<'_>,
    snap: &SystemSnapshot,
    rect: RectF,
) {
    let s = app.lang.strings();
    if snap.network.is_empty() {
        ctx.surf.draw_text(
            ctx.factories,
            s.sys_no_net,
            rect,
            TextStyle::new(FontKind::Ui, 12.5, TEXT_SECONDARY)
                .align(HAlign::Center, VAlign::Center),
        );
        return;
    }
    let left_w = 240.0_f32;
    let lrect = RectF::new(rect.x, rect.y, left_w, rect.h);
    ctx.surf.fill_rounded_rect(lrect, 14.0, SURFACE_STEP);
    ctx.surf.draw_rounded_rect(lrect, 14.0, HAIRLINE, 1.0, None);

    ctx.surf.draw_text(
        ctx.factories,
        &format!(
            "{} {}",
            s.sys_down,
            format_mbps(snap.total_rx_bytes_per_sec)
        ),
        RectF::new(rect.x + 12.0, rect.y + 10.0, left_w - 24.0, 20.0),
        TextStyle::new(FontKind::Num, 14.0, SIGNAL_AMBER)
            .semibold()
            .align(HAlign::Left, VAlign::Center)
            .tabular(),
    );
    ctx.surf.draw_text(
        ctx.factories,
        &format!("{} {}", s.sys_up, format_mbps(snap.total_tx_bytes_per_sec)),
        RectF::new(rect.x + 12.0, rect.y + 32.0, left_w - 24.0, 18.0),
        TextStyle::new(FontKind::Num, 12.5, TEXT_PRIMARY)
            .align(HAlign::Left, VAlign::Center)
            .tabular(),
    );
    let net_max = app
        .system_history
        .net_rx_mbps
        .iter()
        .copied()
        .fold(10.0_f32, f32::max);
    draw_sparkline(
        ctx,
        RectF::new(
            rect.x + 12.0,
            rect.y + 58.0,
            left_w - 24.0,
            (rect.h - 70.0).max(30.0),
        ),
        &app.system_history.net_rx_mbps,
        net_max,
        SIGNAL_AMBER,
    );

    let rx = rect.x + left_w + 10.0;
    let rw = (rect.w - left_w - 10.0).max(220.0);
    let mut ay = rect.y;
    for ad in snap.network.iter().take(3) {
        let card_h = 40.0_f32;
        let arect = RectF::new(rx, ay, rw, card_h);
        ctx.surf.fill_rounded_rect(arect, 12.0, SURFACE_STEP);
        ctx.surf.draw_rounded_rect(arect, 12.0, HAIRLINE, 1.0, None);
        ctx.surf.draw_svg_icon(
            ctx.factories,
            if ad.is_wifi {
                "lucide:wifi"
            } else {
                "lucide:cable"
            },
            (rx + 10.0, ay + 13.0),
            13.0,
            SIGNAL_AMBER,
            1.6,
        );
        let title = if let Some(ref ssid) = ad.ssid {
            format!("{} · {ssid}", ad.name)
        } else {
            ad.name.clone()
        };
        ctx.surf.draw_text(
            ctx.factories,
            &title,
            RectF::new(rx + 30.0, ay + 4.0, rw - 160.0, 16.0),
            TextStyle::new(FontKind::Ui, 11.5, TEXT_PRIMARY)
                .semibold()
                .align(HAlign::Left, VAlign::Center)
                .ellipsis(),
        );
        let ip = ad.ipv4.as_deref().or(ad.ipv6.as_deref()).unwrap_or("");
        let meta = match (ad.link_speed_mbps, ad.signal_pct) {
            (Some(sp), Some(sig)) => format!("{ip} · {sp} Mbps · {sig}%"),
            (Some(sp), None) => format!("{ip} · {sp} Mbps"),
            _ => ip.to_string(),
        };
        ctx.surf.draw_text(
            ctx.factories,
            &meta,
            RectF::new(rx + 30.0, ay + 20.0, rw - 160.0, 14.0),
            TextStyle::new(FontKind::Num, 10.0, TEXT_HINT)
                .align(HAlign::Left, VAlign::Center)
                .tabular()
                .ellipsis(),
        );
        ctx.surf.draw_text(
            ctx.factories,
            &format!(
                "↓ {}  ↑ {}",
                format_mbps(ad.rx_bytes_per_sec),
                format_mbps(ad.tx_bytes_per_sec)
            ),
            RectF::new(rx + rw - 132.0, ay, 122.0, card_h),
            TextStyle::new(FontKind::Num, 10.5, TEXT_SECONDARY)
                .align(HAlign::Right, VAlign::Center)
                .tabular()
                .ellipsis(),
        );
        ay += card_h + 6.0;
    }
}

fn draw_metric_bar_row(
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

fn draw_progress_bar(ctx: &mut RenderCtx<'_>, rect: RectF, fraction: f32) {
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

fn draw_sparkline(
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
