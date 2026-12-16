pub mod detail_cpu;
pub mod detail_gpu;
pub mod detail_memdisk;
pub mod detail_network;
pub mod overview;
pub mod widgets;

use mochi_winrt::mochi_system::telemetry::{SystemSubTab, format_uptime};
use mochi_winrt::strings::fmt1;

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::render::{RectF, RenderCtx};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{
    HAIRLINE, HOVER_FILL, SIGNAL_AMBER, SIGNAL_SOFT, SURFACE_STEP, TEXT_HINT, TEXT_PRIMARY,
    TEXT_SECONDARY,
};

use detail_cpu::draw_cpu_detail;
use detail_gpu::draw_gpu_detail;
use detail_memdisk::draw_mem_disk_detail;
use detail_network::draw_network_detail;
use overview::draw_overview;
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
