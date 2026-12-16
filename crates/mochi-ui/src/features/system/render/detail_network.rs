use mochi_winrt::mochi_system::telemetry::{SystemSnapshot, format_mbps};

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::render::{RectF, RenderCtx};
use crate::state::NotchApp;
use crate::theme::{HAIRLINE, SIGNAL_AMBER, SURFACE_STEP, TEXT_HINT, TEXT_PRIMARY, TEXT_SECONDARY};

use super::widgets::draw_sparkline;

pub(super) fn draw_network_detail(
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
