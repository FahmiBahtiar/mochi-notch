use chrono::Timelike;

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::features::clipboard::state::ClipboardKind;
use crate::features::companion::render::draw_companion_sprite;
use crate::features::companion::state::CompanionAnimator;
use crate::features::widgets::render::{draw_icon_button, draw_pill_button, rounded_rect_geom};
use crate::render::{RectF, RenderCtx};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{
    HAIRLINE, HOVER_FILL, RECESSED_BG, SIGNAL_AMBER, SIGNAL_SOFT, SURFACE_HI, SURFACE_STEP,
    TEXT_HINT, TEXT_PRIMARY, TEXT_SECONDARY,
};

pub(crate) fn draw_clipboard_page(app: &mut NotchApp, ctx: &mut RenderCtx<'_>, rect: RectF) {
    let cx = rect.x + 20.0;
    let cy = rect.y + 4.0;
    let cw = rect.w - 40.0;
    let ch = rect.h - 12.0;
    let s = app.lang.strings();

    // 38/62 Split Inspector
    let list_w = (cw * 0.38).clamp(240.0, 290.0);
    let list_h = ch;

    if app.clipboard_items.is_empty() {
        let ry = cy + (list_h - 64.0) / 2.0;
        let mut perch = CompanionAnimator::default();
        perch.perch();
        draw_companion_sprite(
            ctx.factories,
            ctx.surf,
            &perch,
            cx + (list_w - 44.0) / 2.0,
            ry,
            44.0,
        );
        ctx.surf.draw_text(
            ctx.factories,
            s.clip_empty,
            RectF::new(cx, ry + 46.0, list_w, 20.0),
            TextStyle::new(FontKind::Ui, 13.0, TEXT_SECONDARY)
                .align(HAlign::Center, VAlign::Top)
                .ellipsis(),
        );
    } else {
        if ctx.interactive {
            ctx.hits.scroll_rect = Some(RectF::new(cx, cy, list_w, list_h));
        }
        let row_h = 40.0_f32;
        let total_h = (app.clipboard_items.len() as f32) * row_h;
        let max_scroll = (total_h - list_h).max(0.0) as f64;
        app.clipboard_scroll = app.clipboard_scroll.clamp(0.0, max_scroll);
        let scroll = app.clipboard_scroll as f32;

        let above = scroll > 0.5;
        let below = scroll < max_scroll as f32 - 0.5;
        let mask = if (above || below) && list_h > 56.0 {
            ctx.surf.create_linear_mask(
                cx,
                cy,
                cx,
                cy + list_h,
                &[
                    (0.0, if above { 0.0 } else { 1.0 }),
                    (18.0 / list_h, 1.0),
                    (1.0 - 18.0 / list_h, 1.0),
                    (1.0, if below { 0.0 } else { 1.0 }),
                ],
            )
        } else {
            None
        };
        let list_rect = RectF::new(cx, cy, list_w, list_h);
        ctx.surf.push_clip(cx, cy, list_w, list_h);
        if mask.is_some() {
            ctx.surf.push_layer(list_rect, 1.0, None, mask.as_ref());
        }
        for i in 0..app.clipboard_items.len() {
            let ry = cy - scroll + (i as f32) * row_h;
            if ry + row_h < cy || ry > cy + list_h {
                continue;
            }
            let item = &app.clipboard_items[i];
            let card_h = row_h - 4.0;
            let card_y = ry + 2.0;
            let selected = i == app.clipboard_selected;
            let copied_flash = app.clipboard_copied_id == Some(item.id);
            let hovered = app.hover == HoverTarget::ClipItem(i)
                || app.hover == HoverTarget::ClipPin(i)
                || app.hover == HoverTarget::ClipRemove(i);

            let bg = if copied_flash {
                SIGNAL_SOFT
            } else if selected {
                SURFACE_HI
            } else if hovered {
                HOVER_FILL
            } else {
                SURFACE_STEP
            };
            let card_rect = RectF::new(cx, card_y, list_w, card_h);
            ctx.surf.fill_rounded_rect(card_rect, 12.0, bg);
            if copied_flash || selected {
                ctx.surf.draw_rounded_rect(
                    card_rect,
                    12.0,
                    if copied_flash { SIGNAL_AMBER } else { HAIRLINE },
                    1.0,
                    None,
                );
            }

            let thumb_x = cx + 8.0;
            let thumb_y = card_y + (card_h - 22.0) * 0.5;
            if let Some(ref dec) = item.decoded
                && let Some(bmp) = ctx.surf.get_or_upload_image(item.image_id, dec)
                && let Some(rgeom) =
                    rounded_rect_geom(ctx.factories, thumb_x, thumb_y, 22.0, 22.0, 6.0)
            {
                ctx.surf.push_layer(
                    RectF::square(thumb_x, thumb_y, 22.0),
                    1.0,
                    Some(&rgeom),
                    None,
                );
                ctx.surf
                    .draw_bitmap(&bmp, thumb_x, thumb_y, 22.0, 22.0, 1.0);
                ctx.surf.pop_layer();
            } else {
                let (icon_name, gcol) = match item.kind {
                    ClipboardKind::Files => ("lucide:folder", TEXT_PRIMARY),
                    ClipboardKind::Image { .. } => ("lucide:image", SIGNAL_AMBER),
                    ClipboardKind::Text => (
                        if item.pinned {
                            "lucide:pin"
                        } else {
                            "lucide:copy"
                        },
                        if item.pinned { SIGNAL_AMBER } else { TEXT_HINT },
                    ),
                };
                ctx.surf.draw_svg_icon(
                    ctx.factories,
                    icon_name,
                    (thumb_x + 4.0, thumb_y + 4.0),
                    14.0,
                    gcol,
                    1.6,
                );
            }

            let rem_x = cx + list_w - 26.0;
            let pin_x = cx + list_w - 50.0;
            let right_reserved = if copied_flash {
                64.0
            } else if hovered {
                56.0
            } else if item.pinned {
                30.0
            } else {
                44.0
            };

            let pin_rect = RectF::square(pin_x, card_y + (card_h - 22.0) * 0.5, 22.0);
            let rem_rect = RectF::square(rem_x, card_y + (card_h - 22.0) * 0.5, 22.0);
            if copied_flash {
                let badge_w = 54.0;
                let badge_rect = RectF::new(
                    cx + list_w - badge_w - 8.0,
                    card_y + (card_h - 20.0) * 0.5,
                    badge_w,
                    20.0,
                );
                ctx.surf.fill_rounded_rect(badge_rect, 10.0, SIGNAL_SOFT);
                ctx.surf.draw_text(
                    ctx.factories,
                    s.clip_copied,
                    badge_rect,
                    TextStyle::new(FontKind::Ui, 10.5, SIGNAL_AMBER)
                        .semibold()
                        .align(HAlign::Center, VAlign::Center),
                );
            } else if hovered {
                draw_icon_button(
                    ctx.factories,
                    ctx.surf,
                    pin_rect,
                    "lucide:pin",
                    10.0,
                    if item.pinned {
                        SIGNAL_AMBER
                    } else {
                        TEXT_SECONDARY
                    },
                    (
                        app.hover == HoverTarget::ClipPin(i),
                        app.pressed == HoverTarget::ClipPin(i),
                    ),
                );
                draw_icon_button(
                    ctx.factories,
                    ctx.surf,
                    rem_rect,
                    "lucide:x",
                    9.5,
                    TEXT_SECONDARY,
                    (
                        app.hover == HoverTarget::ClipRemove(i),
                        app.pressed == HoverTarget::ClipRemove(i),
                    ),
                );
            } else if item.pinned {
                ctx.surf.draw_svg_icon(
                    ctx.factories,
                    "lucide:pin",
                    (cx + list_w - 22.0, card_y + (card_h - 12.0) * 0.5),
                    12.0,
                    SIGNAL_AMBER,
                    1.6,
                );
            } else {
                let time_s = format!("{:02}:{:02}", item.at.hour(), item.at.minute());
                ctx.surf.draw_text(
                    ctx.factories,
                    &time_s,
                    RectF::new(cx + list_w - 44.0, card_y, 36.0, card_h),
                    TextStyle::new(FontKind::Num, 10.5, TEXT_HINT)
                        .align(HAlign::Right, VAlign::Center)
                        .tabular(),
                );
            }

            let text_x = cx + 36.0;
            let text_w = (list_w - 36.0 - right_reserved).max(40.0);
            ctx.surf.draw_text(
                ctx.factories,
                &item.title,
                RectF::new(text_x, card_y + 3.0, text_w, 16.0),
                TextStyle::new(FontKind::Ui, 12.0, TEXT_PRIMARY)
                    .with_semibold(selected || item.pinned)
                    .align(HAlign::Left, VAlign::Center)
                    .ellipsis(),
            );
            ctx.surf.draw_text(
                ctx.factories,
                &item.subtitle,
                RectF::new(text_x, card_y + 19.0, text_w, 14.0),
                TextStyle::new(FontKind::Ui, 10.5, TEXT_HINT)
                    .align(HAlign::Left, VAlign::Center)
                    .ellipsis(),
            );

            if ctx.interactive {
                ctx.hits.push(card_rect, HoverTarget::ClipItem(i));
                if hovered {
                    ctx.hits.push(pin_rect, HoverTarget::ClipPin(i));
                    ctx.hits.push(rem_rect, HoverTarget::ClipRemove(i));
                }
            }
        }
        if mask.is_some() {
            ctx.surf.pop_layer();
        }
        ctx.surf.pop_clip();
    }

    let div_x = cx + list_w + 14.0;
    ctx.surf
        .fill_rect(div_x, cy + 4.0, 1.0, (ch - 8.0).max(20.0), HAIRLINE);
    let rx = div_x + 16.0;
    let rw = (cx + cw - rx).max(140.0);

    let selected_item = app.clipboard_items.get(app.clipboard_selected);
    let header_label = if let Some(item) = selected_item {
        let time_s = format!("{:02}:{:02}", item.at.hour(), item.at.minute());
        format!("{} · {time_s}", item.subtitle)
    } else {
        s.tab_clipboard.to_string()
    };
    let clear_w = if app.clipboard_items.is_empty() {
        0.0
    } else {
        68.0
    };
    ctx.surf.draw_text(
        ctx.factories,
        &header_label,
        RectF::new(rx + 2.0, cy, (rw - clear_w - 8.0).max(40.0), 24.0),
        TextStyle::new(FontKind::Ui, 11.5, TEXT_SECONDARY)
            .align(HAlign::Left, VAlign::Center)
            .tabular()
            .ellipsis(),
    );
    if !app.clipboard_items.is_empty() {
        let clear_rect = RectF::new(rx + rw - clear_w, cy, clear_w, 24.0);
        draw_pill_button(
            ctx.factories,
            ctx.surf,
            clear_rect,
            None,
            s.clip_clear,
            false,
            (
                app.hover == HoverTarget::ClipClear,
                app.pressed == HoverTarget::ClipClear,
            ),
        );
        if ctx.interactive {
            ctx.hits.push(clear_rect, HoverTarget::ClipClear);
        }
    }

    let box_y = cy + 30.0;
    let box_h = (ch - 30.0).max(40.0);
    let box_rect = RectF::new(rx, box_y, rw, box_h);
    ctx.surf.fill_rounded_rect(box_rect, 16.0, RECESSED_BG);
    ctx.surf
        .draw_rounded_rect(box_rect, 16.0, HAIRLINE, 1.0, None);

    if let Some(item) = selected_item {
        if let Some(ref dec) = item.decoded
            && let Some(bmp) = ctx.surf.get_or_upload_image(item.image_id, dec)
        {
            let pad = 8.0;
            let avail_w = (rw - 2.0 * pad).max(20.0);
            let avail_h = (box_h - 2.0 * pad).max(20.0);
            let iw = (dec.width.max(1)) as f32;
            let ih = (dec.height.max(1)) as f32;
            let scale = (avail_w / iw).min(avail_h / ih);
            let dw = iw * scale;
            let dh = ih * scale;
            let dx = rx + (rw - dw) * 0.5;
            let dy = box_y + (box_h - dh) * 0.5;
            if let Some(rgeom) = rounded_rect_geom(ctx.factories, dx, dy, dw, dh, 8.0) {
                ctx.surf
                    .push_layer(RectF::new(dx, dy, dw, dh), 1.0, Some(&rgeom), None);
                ctx.surf.draw_bitmap(&bmp, dx, dy, dw, dh, 1.0);
                ctx.surf.pop_layer();
            }
        } else {
            ctx.surf
                .push_clip(rx + 12.0, box_y + 10.0, rw - 24.0, box_h - 20.0);
            ctx.surf.draw_text(
                ctx.factories,
                &item.preview,
                RectF::new(rx + 12.0, box_y + 10.0, rw - 24.0, box_h - 20.0),
                TextStyle::new(FontKind::Mono, 11.5, TEXT_SECONDARY)
                    .align(HAlign::Left, VAlign::Top)
                    .wrap(),
            );
            ctx.surf.pop_clip();
        }
    } else {
        ctx.surf.draw_text(
            ctx.factories,
            s.clip_hint,
            RectF::new(rx + 12.0, box_y, rw - 24.0, box_h),
            TextStyle::new(FontKind::Ui, 11.5, TEXT_HINT)
                .align(HAlign::Center, VAlign::Center)
                .wrap(),
        );
    }
}
