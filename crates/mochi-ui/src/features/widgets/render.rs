use windows::Win32::Graphics::Direct2D::ID2D1Geometry;

use mochi_winrt::strings::Language;

use crate::d2d::{D2dFactories, D2dSurface, FontKind, HAlign, TextStyle, VAlign};
use crate::render::{RectF, RenderCtx};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{
    Color, EDGE_STROKE, GROUND, HOVER_FILL, INVERSE_FILL, INVERSE_FILL_PRESSED,
    INVERSE_HOVER_OVERLAY, INVERSE_TEXT, PILL_FILL, PILL_FILL_PRESSED, PILL_FOREGROUND,
    PILL_HOVER_OVERLAY, PRESSED_FILL, SIGNAL_AMBER, SIGNAL_SOFT, SURFACE_STEP, TEXT_PRIMARY,
    TEXT_SECONDARY,
};

pub(crate) fn resolve_svg_icon(key: &str) -> &str {
    if key.starts_with("lucide:") || key.starts_with("simple:") {
        return key;
    }
    match key {
        "mark:copilot" => "simple:githubcopilot",
        "mark:claude" => "simple:claude",
        "mark:cursor" => "simple:cursor",
        "mark:codex" => "lucide:square-terminal",
        "mark:antigravity" => "simple:antigravity",
        "\u{E992}" => "lucide:volume",
        "\u{E993}" => "lucide:volume-1",
        "\u{E994}" | "\u{E995}" => "lucide:volume-2",
        "\u{E74F}" => "lucide:volume-x",
        "\u{E706}" => "lucide:sun",
        "\u{E83F}" => "lucide:battery",
        "\u{E855}" => "lucide:battery-low",
        "\u{E83E}" => "lucide:battery-charging",
        "\u{E7F6}" => "lucide:headphones",
        "\u{E7F5}" => "lucide:speaker",
        "\u{E765}" => "lucide:keyboard",
        "\u{E701}" => "lucide:wifi",
        "\u{E839}" => "lucide:cable",
        "\u{F384}" => "lucide:wifi-off",
        "\u{E72E}" => "lucide:lock",
        "\u{E916}" => "lucide:timer",
        "\u{EB42}" => "lucide:droplet",
        "\u{E722}" => "lucide:camera",
        "\u{E720}" => "lucide:mic",
        "\u{EC54}" => "lucide:mic-off",
        "\u{EA8F}" => "lucide:bell",
        "\u{E7ED}" => "lucide:bell-off",
        "\u{E787}" => "lucide:calendar",
        "\u{E753}" => "lucide:cloud",
        "\u{E896}" => "lucide:download",
        "\u{E898}" => "lucide:upload",
        "\u{E895}" | "\u{E72C}" => "lucide:refresh-cw",
        "\u{E943}" => "lucide:code",
        "\u{E90F}" => "lucide:hammer",
        "\u{E99A}" => "lucide:bot",
        "\u{E945}" => "lucide:activity",
        "\u{E73E}" => "lucide:check",
        "\u{E783}" | "\u{E171}" => "lucide:triangle-alert",
        "\u{E711}" => "lucide:x",
        "\u{E71A}" => "lucide:square",
        "\u{E8BD}" => "lucide:message-square",
        "\u{E8A7}" => "lucide:arrow-up-right",
        "\u{E713}" => "lucide:settings",
        "\u{E715}" => "lucide:mail",
        "\u{E708}" => "lucide:compass",
        "\u{E8D6}" => "lucide:music",
        "\u{E9D5}" => "lucide:list-todo",
        "\u{E7B8}" => "lucide:inbox",
        "\u{E77F}" => "lucide:clipboard",
        "\u{E707}" => "lucide:map-pin",
        "\u{E721}" => "lucide:search",
        "\u{E81D}" => "lucide:locate-fixed",
        "\u{E76B}" => "lucide:chevron-left",
        "\u{E76C}" => "lucide:chevron-right",
        "\u{E70D}" => "lucide:chevron-down",
        "\u{E710}" => "lucide:plus",
        "\u{E739}" => "lucide:circle",
        "\u{E73A}" => "lucide:circle-check",
        "\u{E718}" => "lucide:pin",
        "\u{E8C8}" => "lucide:copy",
        "\u{E8B7}" => "lucide:folder",
        "\u{EB9F}" => "lucide:image",
        "\u{E8AB}" => "lucide:arrow-left-right",
        "\u{F5B0}" => "lucide:play",
        "\u{F8AE}" | "\u{E769}" => "lucide:pause",
        "\u{F8AC}" => "lucide:skip-back",
        "\u{F8AD}" | "\u{E893}" => "lucide:skip-forward",
        "\u{E714}" => "lucide:video",
        "\u{E724}" => "lucide:send",
        _ => "lucide:activity",
    }
}

pub(crate) fn weather_lucide_name(icon: &str, is_day: bool) -> &'static str {
    match icon {
        "Clear" | "MostlyClear" if is_day => "lucide:sun",
        "Clear" | "MostlyClear" | "ClearNight" => "lucide:moon",
        "PartlyCloudy" => "lucide:cloud-sun",
        "Fog" => "lucide:cloud-fog",
        "Rain" | "HeavyRain" | "Drizzle" | "Showers" => "lucide:cloud-rain",
        "Storm" | "Thunderstorm" => "lucide:cloud-lightning",
        "Snow" => "lucide:cloud-snow",
        _ => "lucide:cloud",
    }
}

pub(crate) fn draw_undo_toast(app: &NotchApp, ctx: &mut RenderCtx<'_>, rect: RectF, msg: &str) {
    let s = app.lang.strings();
    let uw = ctx
        .factories
        .measure_text(
            s.undo_action,
            100.0,
            TextStyle::measure(FontKind::Ui, 12.0).semibold(),
        )
        .0
        + 20.0;
    let mw = ctx
        .factories
        .measure_text(
            msg,
            rect.w - uw - 40.0,
            TextStyle::measure(FontKind::Ui, 12.0),
        )
        .0;
    let tw = (mw + uw + 32.0).min(rect.w);
    let tx = rect.x + (rect.w - tw) / 2.0;
    let toast_rect = RectF::new(tx, rect.y, tw, 32.0);
    ctx.surf.fill_rounded_rect(toast_rect, 16.0, SURFACE_STEP);
    ctx.surf
        .draw_rounded_rect(toast_rect, 16.0, EDGE_STROKE, 1.0, None);
    ctx.surf.draw_text(
        ctx.factories,
        msg,
        RectF::new(tx + 14.0, rect.y, mw + 4.0, 32.0),
        TextStyle::new(FontKind::Ui, 12.0, TEXT_PRIMARY)
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );
    let bx = tx + tw - uw - 6.0;
    let btn_rect = RectF::new(bx, rect.y + 4.0, uw, 24.0);
    ctx.surf.fill_rounded_rect(
        btn_rect,
        12.0,
        if app.hover == HoverTarget::UndoBtn {
            HOVER_FILL
        } else {
            SIGNAL_SOFT
        },
    );
    ctx.surf.draw_text(
        ctx.factories,
        s.undo_action,
        btn_rect,
        TextStyle::new(FontKind::Ui, 12.0, SIGNAL_AMBER)
            .semibold()
            .align(HAlign::Center, VAlign::Center),
    );
    if ctx.interactive {
        ctx.hits.push(btn_rect, HoverTarget::UndoBtn);
    }
}

pub(crate) fn draw_day_bars(
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    lang: Language,
    rect: RectF,
    days: &[(chrono::NaiveDate, f64)],
    max_val: f64,
    colors: (Color, Color),
) {
    let (today_col, past_col) = colors;
    let cell_w = rect.w / (days.len().max(1) as f32);
    for (i, &(day, val)) in days.iter().enumerate() {
        let bw = (cell_w - 6.0).clamp(4.0, 9.0);
        let cx = rect.x + (i as f32) * cell_w + (cell_w - bw) * 0.5;
        let bh = ((rect.h as f64) * val / max_val.max(1.0)).max(4.0) as f32;
        let col = if i + 1 == days.len() {
            today_col
        } else {
            past_col
        };
        let r = bw * 0.5;
        surf.fill_rounded_rect(RectF::new(cx, rect.y + (rect.h - bh), bw, bh), r, col);
        let lbl = lang.weekday_initial(day);
        surf.draw_text(
            factories,
            lbl,
            RectF::new(
                rect.x + (i as f32) * cell_w,
                rect.y + rect.h + 3.0,
                cell_w,
                14.0,
            ),
            TextStyle::new(FontKind::Ui, 10.0, TEXT_SECONDARY).align(HAlign::Center, VAlign::Top),
        );
    }
}

pub(crate) fn draw_icon_button(
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    rect: RectF,
    glyph: &str,
    font_size: f32,
    fg: Color,
    state: (bool, bool),
) {
    let (hovered, pressed) = state;
    let size = rect.w;
    let r = size / 2.0;
    if pressed {
        surf.fill_ellipse(rect.x + r, rect.y + r, r, r, PRESSED_FILL);
    } else if hovered {
        surf.fill_ellipse(rect.x + r, rect.y + r, r, r, HOVER_FILL);
    }
    let icon_sz = (font_size * 1.15).clamp(10.0, size * 0.64);
    let ix = rect.x + (size - icon_sz) * 0.5;
    let iy = rect.y + (size - icon_sz) * 0.5;
    let name = resolve_svg_icon(glyph);
    surf.draw_svg_icon(factories, name, (ix, iy), icon_sz, fg, 1.6);
}

pub(crate) fn draw_circle_button(
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    rect: RectF,
    glyph: &str,
    font_size: f32,
    colors: (Color, Color),
    state: (bool, bool),
) {
    let (bg, fg) = colors;
    let (hovered, pressed) = state;
    let size = rect.w;
    let r = size / 2.0;
    surf.fill_ellipse(rect.x + r, rect.y + r, r, r, bg);
    if pressed {
        surf.fill_ellipse(rect.x + r, rect.y + r, r, r, PRESSED_FILL);
    } else if hovered {
        surf.fill_ellipse(rect.x + r, rect.y + r, r, r, HOVER_FILL);
    }
    let icon_sz = (font_size * 1.15).clamp(10.0, size * 0.62);
    let ix = rect.x + (size - icon_sz) * 0.5;
    let iy = rect.y + (size - icon_sz) * 0.5;
    let name = resolve_svg_icon(glyph);
    surf.draw_svg_icon(factories, name, (ix, iy), icon_sz, fg, 1.7);
}

pub(crate) fn draw_pill_button(
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    rect: RectF,
    glyph: Option<&str>,
    label: &str,
    primary: bool,
    state: (bool, bool),
) {
    let (hovered, pressed) = state;
    let r = rect.h / 2.0;
    let bg = if primary {
        if pressed {
            INVERSE_FILL_PRESSED
        } else {
            INVERSE_FILL
        }
    } else if pressed {
        PILL_FILL_PRESSED
    } else {
        PILL_FILL
    };
    surf.fill_rounded_rect(rect, r, bg);
    if !primary {
        surf.draw_rounded_rect(rect, r, EDGE_STROKE, 1.0, None);
    }
    if hovered && !pressed {
        surf.fill_rounded_rect(
            rect,
            r,
            if primary {
                INVERSE_HOVER_OVERLAY
            } else {
                PILL_HOVER_OVERLAY
            },
        );
    }
    let fg = if primary {
        INVERSE_TEXT
    } else {
        PILL_FOREGROUND
    };
    if let Some(g) = glyph {
        let lw = factories
            .measure_text(
                label,
                rect.w,
                TextStyle::measure(FontKind::Ui, 12.0).with_semibold(primary),
            )
            .0;
        let icon_sz = 12.0_f32;
        let total = icon_sz + 6.0 + lw;
        let sx = rect.x + (rect.w - total) / 2.0;
        let name = resolve_svg_icon(g);
        surf.draw_svg_icon(
            factories,
            name,
            (sx, rect.y + (rect.h - icon_sz) * 0.5),
            icon_sz,
            fg,
            1.6,
        );
        surf.draw_text(
            factories,
            label,
            RectF::new(sx + icon_sz + 6.0, rect.y, lw + 2.0, rect.h),
            TextStyle::new(FontKind::Ui, 12.0, fg)
                .with_semibold(primary)
                .align(HAlign::Left, VAlign::Center),
        );
    } else {
        surf.draw_text(
            factories,
            label,
            rect,
            TextStyle::new(FontKind::Ui, 12.0, fg)
                .with_semibold(primary)
                .align(HAlign::Center, VAlign::Center),
        );
    }
}

pub(crate) fn draw_icon_view(
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    glyph: &str,
    badge: Option<&str>,
    pos: (f32, f32),
    size: f32,
    fg: Color,
) {
    let name = resolve_svg_icon(glyph);
    let icon_col = if glyph == "mark:claude" {
        SIGNAL_AMBER
    } else {
        fg
    };
    surf.draw_svg_icon(factories, name, pos, size, icon_col, 1.6);
    if let Some(b) = badge
        && !b.is_empty()
    {
        let bs = (size * 0.72).round().max(8.0);
        let bx = pos.0 + size - bs + bs * 0.42;
        let by = pos.1 + size - bs + bs * 0.32;
        surf.fill_ellipse(bx + bs / 2.0, by + bs / 2.0, bs / 2.0, bs / 2.0, GROUND);
        let bname = resolve_svg_icon(b);
        let b_pad = bs * 0.15;
        surf.draw_svg_icon(
            factories,
            bname,
            (bx + b_pad, by + b_pad),
            bs - 2.0 * b_pad,
            fg,
            1.4,
        );
    }
}

pub(crate) fn rounded_rect_geom(
    factories: &D2dFactories,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
) -> Option<ID2D1Geometry> {
    factories.build_rounded_rect_geometry(x, y, w, h, r)
}
