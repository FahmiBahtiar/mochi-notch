use chrono::Timelike;

use mochi_winrt::notifications::NotificationAccess;
use mochi_winrt::strings::fmt1;

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::features::companion::render::draw_companion_sprite;
use crate::features::companion::state::CompanionAnimator;
use crate::features::widgets::render::{draw_icon_button, draw_icon_view, draw_pill_button};
use crate::render::{RectF, RenderCtx};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{
    HAIRLINE, HOVER_FILL, RECESSED_BG, SIGNAL_AMBER, SURFACE_STEP, TEXT_HINT, TEXT_PRIMARY,
    TEXT_SECONDARY,
};

pub(crate) fn draw_notifications_page(app: &mut NotchApp, ctx: &mut RenderCtx<'_>, rect: RectF) {
    let nx = rect.x + 20.0;
    let ny = rect.y + 4.0;
    let nw = rect.w - 40.0;
    let nh = rect.h - 12.0;
    let s = app.lang.strings();

    let list_w = (nw - 220.0).max(260.0);
    let list_h = nh;

    if app.notifications.items.is_empty() {
        let cy = ny + (list_h - 64.0) / 2.0;
        let mut perch = CompanionAnimator::default();
        perch.perch();
        draw_companion_sprite(
            ctx.factories,
            ctx.surf,
            &perch,
            nx + (list_w - 44.0) / 2.0,
            cy,
            44.0,
        );
        ctx.surf.draw_text(
            ctx.factories,
            s.notif_empty,
            RectF::new(nx, cy + 46.0, list_w, 20.0),
            TextStyle::new(FontKind::Ui, 13.0, TEXT_SECONDARY)
                .align(HAlign::Center, VAlign::Top)
                .ellipsis(),
        );
    } else {
        if ctx.interactive {
            ctx.hits.scroll_rect = Some(RectF::new(nx, ny, list_w, list_h));
        }
        let row_h = 48.0_f32;
        let total_h = (app.notifications.items.len() as f32) * row_h;
        let max_scroll = (total_h - list_h).max(0.0) as f64;
        app.notifications_scroll = app.notifications_scroll.clamp(0.0, max_scroll);
        let scroll = app.notifications_scroll as f32;

        let above = scroll > 0.5;
        let below = scroll < max_scroll as f32 - 0.5;
        let mask = if (above || below) && list_h > 56.0 {
            ctx.surf.create_linear_mask(
                nx,
                ny,
                nx,
                ny + list_h,
                &[
                    (0.0, if above { 0.0 } else { 1.0 }),
                    (20.0 / list_h, 1.0),
                    (1.0 - 20.0 / list_h, 1.0),
                    (1.0, if below { 0.0 } else { 1.0 }),
                ],
            )
        } else {
            None
        };
        ctx.surf.push_clip(nx, ny, list_w, list_h);
        if mask.is_some() {
            ctx.surf
                .push_layer(RectF::new(nx, ny, list_w, list_h), 1.0, None, mask.as_ref());
        }
        for (i, item) in app.notifications.items.iter().enumerate() {
            let ry = ny - scroll + (i as f32) * row_h;
            if ry + row_h < ny || ry > ny + list_h {
                continue;
            }
            let card_h = row_h - 6.0;
            let card_y = ry + 3.0;
            let hovered =
                app.hover == HoverTarget::NotifItem(i) || app.hover == HoverTarget::NotifDismiss(i);
            let bg = if hovered {
                HOVER_FILL
            } else if item.unread {
                SURFACE_STEP
            } else {
                RECESSED_BG
            };
            let card_rect = RectF::new(nx, card_y, list_w, card_h);
            ctx.surf.fill_rounded_rect(card_rect, 16.0, bg);
            ctx.surf
                .draw_rounded_rect(card_rect, 16.0, HAIRLINE, 1.0, None);
            if item.unread {
                ctx.surf
                    .fill_ellipse(nx + 10.0, card_y + card_h * 0.5, 2.5, 2.5, SIGNAL_AMBER);
            }
            let icon_fg = if item.warning || item.unread {
                SIGNAL_AMBER
            } else {
                TEXT_SECONDARY
            };
            draw_icon_view(
                ctx.factories,
                ctx.surf,
                &item.glyph,
                None,
                (nx + 18.0, card_y + (card_h - 14.0) * 0.5),
                14.0,
                icon_fg,
            );

            let dis_rect = RectF::square(nx + list_w - 28.0, card_y + (card_h - 24.0) * 0.5, 24.0);
            if hovered {
                draw_icon_button(
                    ctx.factories,
                    ctx.surf,
                    dis_rect,
                    "lucide:x",
                    9.5,
                    TEXT_SECONDARY,
                    (
                        app.hover == HoverTarget::NotifDismiss(i),
                        app.pressed == HoverTarget::NotifDismiss(i),
                    ),
                );
            }

            let time_s = format!("{:02}:{:02}", item.at.hour(), item.at.minute());
            let meta = if item.source.is_empty() {
                time_s
            } else {
                format!("{} · {time_s}", item.source)
            };
            let meta_w = ctx
                .factories
                .measure_text(
                    &meta,
                    140.0,
                    TextStyle::measure(FontKind::Num, 10.5).tabular(),
                )
                .0
                .min(140.0);
            let text_x = nx + 40.0;
            let right_pad = if hovered { 32.0 } else { 12.0 };
            let title_w = (nx + list_w - right_pad - meta_w - 8.0 - text_x).max(40.0);
            let has_body = !item.body.is_empty();
            let title_y = if has_body { card_y + 4.0 } else { card_y };
            let title_h = if has_body { 17.0 } else { card_h };
            ctx.surf.draw_text(
                ctx.factories,
                &item.title,
                RectF::new(text_x, title_y, title_w, title_h),
                TextStyle::new(
                    FontKind::Ui,
                    12.5,
                    if item.unread {
                        TEXT_PRIMARY
                    } else {
                        TEXT_SECONDARY
                    },
                )
                .with_semibold(item.unread)
                .align(HAlign::Left, VAlign::Center)
                .ellipsis(),
            );
            ctx.surf.draw_text(
                ctx.factories,
                &meta,
                RectF::new(nx + list_w - right_pad - meta_w, title_y, meta_w, title_h),
                TextStyle::new(FontKind::Num, 10.5, TEXT_HINT)
                    .align(HAlign::Right, VAlign::Center)
                    .tabular()
                    .ellipsis(),
            );
            if has_body {
                ctx.surf.draw_text(
                    ctx.factories,
                    &item.body,
                    RectF::new(
                        text_x,
                        card_y + 21.0,
                        (nx + list_w - right_pad - text_x).max(40.0),
                        16.0,
                    ),
                    TextStyle::new(FontKind::Ui, 11.5, TEXT_SECONDARY)
                        .align(HAlign::Left, VAlign::Center)
                        .ellipsis(),
                );
            }
            if ctx.interactive {
                ctx.hits.push(card_rect, HoverTarget::NotifItem(i));
                if hovered {
                    ctx.hits.push(dis_rect, HoverTarget::NotifDismiss(i));
                }
            }
        }
        if mask.is_some() {
            ctx.surf.pop_layer();
        }
        ctx.surf.pop_clip();
    }

    let div_x = nx + list_w + 14.0;
    ctx.surf
        .fill_rect(div_x, ny + 4.0, 1.0, (nh - 8.0).max(20.0), HAIRLINE);
    let rx = div_x + 16.0;
    let rw = (nx + nw - rx).max(120.0);

    let unread = app.unread_notifications_count();
    let count_s = unread.to_string();
    ctx.surf.draw_text(
        ctx.factories,
        &count_s,
        RectF::new(rx, ny + 2.0, rw, 30.0),
        TextStyle::new(FontKind::Num, 28.0, TEXT_PRIMARY)
            .semibold()
            .align(HAlign::Left, VAlign::Center)
            .tabular(),
    );
    let summary = if unread == 0 {
        s.notif_empty.to_string()
    } else {
        fmt1(s.notif_unread, &unread.to_string())
    };
    ctx.surf.draw_text(
        ctx.factories,
        &summary,
        RectF::new(rx, ny + 34.0, rw, 18.0),
        TextStyle::new(
            FontKind::Ui,
            11.5,
            if unread > 0 { SIGNAL_AMBER } else { TEXT_HINT },
        )
        .with_semibold(unread > 0)
        .align(HAlign::Left, VAlign::Center)
        .ellipsis(),
    );

    let win_ok = app.win_notif_access == NotificationAccess::Allowed;
    let status_col = if win_ok { TEXT_PRIMARY } else { SIGNAL_AMBER };
    ctx.surf
        .fill_ellipse(rx + 4.0, ny + 62.0, 3.0, 3.0, status_col);
    ctx.surf.draw_text(
        ctx.factories,
        if win_ok {
            s.notif_win_active
        } else {
            s.notif_win_enable
        },
        RectF::new(rx + 12.0, ny + 53.0, rw - 14.0, 18.0),
        TextStyle::new(FontKind::Ui, 11.0, TEXT_SECONDARY)
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );

    let btn_y = ny + 80.0;
    let btn1_rect = RectF::new(rx, btn_y, rw, 28.0);
    draw_pill_button(
        ctx.factories,
        ctx.surf,
        btn1_rect,
        None,
        s.notif_mark_read,
        false,
        (
            app.hover == HoverTarget::NotifMarkAllRead,
            app.pressed == HoverTarget::NotifMarkAllRead,
        ),
    );
    let btn2_y = btn_y + 34.0;
    let btn2_rect = RectF::new(rx, btn2_y, rw, 28.0);
    draw_pill_button(
        ctx.factories,
        ctx.surf,
        btn2_rect,
        None,
        s.notif_clear,
        false,
        (
            app.hover == HoverTarget::NotifClearAll,
            app.pressed == HoverTarget::NotifClearAll,
        ),
    );
    if ctx.interactive {
        ctx.hits.push(btn1_rect, HoverTarget::NotifMarkAllRead);
        ctx.hits.push(btn2_rect, HoverTarget::NotifClearAll);
    }

    if !win_ok {
        let wy = btn2_y + 34.0;
        let win_rect = RectF::new(rx, wy, rw, 26.0);
        draw_pill_button(
            ctx.factories,
            ctx.surf,
            win_rect,
            Some("lucide:settings"),
            s.notif_win_enable,
            true,
            (
                app.hover == HoverTarget::NotifOpenWinSettings,
                app.pressed == HoverTarget::NotifOpenWinSettings,
            ),
        );
        if ctx.interactive {
            ctx.hits.push(win_rect, HoverTarget::NotifOpenWinSettings);
        }
    }
}
