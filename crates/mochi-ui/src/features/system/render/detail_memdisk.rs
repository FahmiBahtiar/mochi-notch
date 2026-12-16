use mochi_winrt::mochi_system::telemetry::{
    SystemSnapshot, format_bytes, format_gb_pair, format_rate_bytes,
};

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::render::{RectF, RenderCtx};
use crate::state::NotchApp;
use crate::theme::{HAIRLINE, SIGNAL_AMBER, SURFACE_STEP, TEXT_HINT, TEXT_PRIMARY};

use super::widgets::draw_metric_bar_row;

pub(super) fn draw_mem_disk_detail(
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
