use windows_numerics::{Matrix3x2, Vector2};

use mochi_winrt::strings::fmt1;

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::features::widgets::render::{
    draw_icon_button, draw_pill_button, draw_undo_toast, rounded_rect_geom,
};
use crate::render::{RectF, RenderCtx};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{
    EDGE_STROKE, HAIRLINE, SIGNAL_AMBER, SURFACE_HI, SURFACE_STEP, TEXT_HINT, TEXT_PRIMARY,
    TEXT_SECONDARY,
};

use super::drop_fx::{draw_shelf_drop_burst, draw_shelf_drop_overlay};

pub(crate) fn draw_shelf_page(app: &mut NotchApp, ctx: &mut RenderCtx<'_>, rect: RectF) {
    let sx = rect.x + 20.0;
    let sy = rect.y + 4.0;
    let sw = rect.w - 40.0;
    let sh = (rect.h - 12.0).max(100.0);
    let shelf_rect = RectF::new(sx, sy, sw, sh);
    let s = app.lang.strings();

    let drop_active = app.drop_hinting || app.drag_anim > 0.01;
    let da = if drop_active {
        app.drag_anim
            .max(if app.drop_hinting { 0.18 } else { 0.0 })
            .clamp(0.0, 1.0) as f32
    } else {
        0.0
    };

    if drop_active && da > 0.96 {
        draw_shelf_drop_overlay(app, ctx.factories, ctx.surf, shelf_rect, da);
        return;
    }

    if app.shelf_items.is_empty() && !drop_active {
        ctx.surf.fill_rounded_rect(shelf_rect, 20.0, SURFACE_STEP);
        ctx.surf.draw_rounded_rect(
            shelf_rect,
            20.0,
            EDGE_STROKE,
            1.5,
            Some(&ctx.factories.dashed_stroke),
        );
        let cy = sy + (sh - 52.0) * 0.5;
        ctx.surf.draw_svg_icon(
            ctx.factories,
            "lucide:upload",
            (sx + (sw - 24.0) * 0.5, cy),
            24.0,
            SIGNAL_AMBER,
            1.8,
        );
        ctx.surf.draw_text(
            ctx.factories,
            s.shelf_drop_here,
            RectF::new(sx + 20.0, cy + 32.0, sw - 40.0, 20.0),
            TextStyle::new(FontKind::Ui, 13.0, TEXT_SECONDARY)
                .align(HAlign::Center, VAlign::Top)
                .ellipsis(),
        );
        draw_shelf_drop_burst(app, ctx.factories, ctx.surf, shelf_rect);
        return;
    }

    if !app.shelf_items.is_empty() {
        let grid_op = if drop_active {
            (1.0 - 0.85 * da).max(0.05)
        } else {
            1.0
        };
        if grid_op < 0.999 {
            ctx.surf.push_layer(shelf_rect, grid_op, None, None);
        }

        // Left: Runway Drop Zone (190px wide)
        let zone_w = 190.0_f32;
        let zone_rect = RectF::new(sx, sy, zone_w, sh);
        ctx.surf.fill_rounded_rect(zone_rect, 20.0, SURFACE_STEP);
        ctx.surf.draw_rounded_rect(
            zone_rect,
            20.0,
            EDGE_STROKE,
            1.5,
            Some(&ctx.factories.dashed_stroke),
        );
        let count = app.shelf_items.len();
        let count_txt = if count == 1 {
            s.shelf_count_one.to_string()
        } else {
            fmt1(s.shelf_count, &count.to_string())
        };
        let z_cy = sy + (sh - 86.0) * 0.5;
        ctx.surf.draw_svg_icon(
            ctx.factories,
            "lucide:upload",
            (sx + (zone_w - 20.0) * 0.5, z_cy),
            20.0,
            SIGNAL_AMBER,
            1.8,
        );
        ctx.surf.draw_text(
            ctx.factories,
            s.shelf_drop_to_keep,
            RectF::new(sx + 12.0, z_cy + 26.0, zone_w - 24.0, 18.0),
            TextStyle::new(FontKind::Ui, 12.0, TEXT_PRIMARY)
                .semibold()
                .align(HAlign::Center, VAlign::Center)
                .ellipsis(),
        );
        ctx.surf.draw_text(
            ctx.factories,
            &count_txt,
            RectF::new(sx + 12.0, z_cy + 44.0, zone_w - 24.0, 16.0),
            TextStyle::new(FontKind::Ui, 11.0, TEXT_HINT)
                .align(HAlign::Center, VAlign::Center)
                .ellipsis(),
        );
        let cw = (ctx
            .factories
            .measure_text(s.shelf_clear, 120.0, TextStyle::measure(FontKind::Ui, 11.5))
            .0
            + 24.0)
            .clamp(64.0, zone_w - 32.0);
        let clear_rect = RectF::new(sx + (zone_w - cw) * 0.5, sy + sh - 34.0, cw, 24.0);
        draw_pill_button(
            ctx.factories,
            ctx.surf,
            clear_rect,
            None,
            s.shelf_clear,
            false,
            (
                app.hover == HoverTarget::ShelfClear,
                app.pressed == HoverTarget::ShelfClear,
            ),
        );
        if ctx.interactive && !app.drop_hinting {
            ctx.hits.push(clear_rect, HoverTarget::ShelfClear);
        }

        // Right: Horizontal File Capsules
        let rx = sx + zone_w + 14.0;
        let rw = (sw - zone_w - 14.0).max(200.0);
        let row_h = 44.0_f32;
        let cap_h = 38.0_f32;
        let total_h = (app.shelf_items.len() as f32) * row_h;
        let max_scroll = (total_h - sh).max(0.0) as f64;
        app.shelf_scroll = app.shelf_scroll.clamp(0.0, max_scroll);
        let scroll = app.shelf_scroll as f32;
        if ctx.interactive && !app.drop_hinting {
            ctx.hits.scroll_rect = Some(RectF::new(rx, sy, rw, sh));
        }

        ctx.surf.push_clip(rx, sy, rw, sh);
        for i in 0..app.shelf_items.len() {
            let base_ty = sy - scroll + (i as f32) * row_h;
            if base_ty + cap_h < sy || base_ty > sy + sh {
                continue;
            }
            let item = &app.shelf_items[i];
            let hovered = !app.drop_hinting
                && (app.hover == HoverTarget::ShelfTile(i)
                    || app.hover == HoverTarget::ShelfRemove(i));
            let flash = if i < app.shelf_flash_count && app.shelf_flash_t > 0.005 {
                app.shelf_flash_t as f32
            } else {
                0.0
            };
            let (ty, tile_scale) = if flash > 0.005 {
                let p = (1.0 - flash).clamp(0.0, 1.0);
                let ease_out = 1.0 - (1.0 - p).powi(3);
                (base_ty + 6.0 * (1.0 - ease_out), 1.0 + 0.03 * flash)
            } else {
                (base_ty, 1.0)
            };
            if flash > 0.005 {
                ctx.surf.set_transform(Matrix3x2::scale_around(
                    tile_scale,
                    tile_scale,
                    Vector2::new(rx + rw * 0.5, ty + cap_h * 0.5),
                ));
            }
            let bg = if hovered { SURFACE_HI } else { SURFACE_STEP };
            let border = if flash > 0.005 {
                SIGNAL_AMBER.with_alpha(0.85 * flash)
            } else {
                HAIRLINE
            };
            let cap_rect = RectF::new(rx, ty, rw, cap_h);
            ctx.surf.fill_rounded_rect(cap_rect, 19.0, bg);
            ctx.surf
                .draw_rounded_rect(cap_rect, 19.0, border, 1.0, None);

            let op = if item.available { 1.0 } else { 0.45 };
            let ix = rx + 10.0;
            let iy = ty + (cap_h - 22.0) * 0.5;
            if let Some(ref dec) = item.decoded {
                if let Some(bmp) = ctx.surf.get_or_upload_image(item.image_id, dec)
                    && let Some(rgeom) = rounded_rect_geom(ctx.factories, ix, iy, 22.0, 22.0, 6.0)
                {
                    ctx.surf
                        .push_layer(RectF::square(ix, iy, 22.0), op, Some(&rgeom), None);
                    ctx.surf.draw_bitmap(&bmp, ix, iy, 22.0, 22.0, 1.0);
                    ctx.surf.pop_layer();
                }
            } else if let Some(ref icon) = item.icon
                && let Some(bmp) =
                    ctx.surf
                        .get_or_upload_bgra(item.image_id, icon.width, icon.height, &icon.bgra)
            {
                ctx.surf.draw_bitmap(&bmp, ix, iy, 22.0, 22.0, op);
            } else {
                ctx.surf.draw_svg_icon(
                    ctx.factories,
                    "lucide:file-text",
                    (ix + 3.0, iy + 3.0),
                    16.0,
                    SIGNAL_AMBER.with_alpha(op),
                    1.6,
                );
            }

            let rem_x = rx + rw - 30.0;
            ctx.surf.draw_text(
                ctx.factories,
                &item.name,
                RectF::new(rx + 40.0, ty, (rem_x - (rx + 40.0) - 8.0).max(40.0), cap_h),
                TextStyle::new(FontKind::Ui, 12.5, TEXT_PRIMARY.with_alpha(op))
                    .align(HAlign::Left, VAlign::Center)
                    .ellipsis(),
            );
            let rem_rect = RectF::square(rem_x, ty + (cap_h - 24.0) * 0.5, 24.0);
            if hovered {
                draw_icon_button(
                    ctx.factories,
                    ctx.surf,
                    rem_rect,
                    "lucide:x",
                    9.5,
                    TEXT_SECONDARY,
                    (
                        app.hover == HoverTarget::ShelfRemove(i),
                        app.pressed == HoverTarget::ShelfRemove(i),
                    ),
                );
            }
            if flash > 0.005 {
                ctx.surf.set_transform(Matrix3x2::identity());
            }
            if ctx.interactive && !app.drop_hinting {
                ctx.hits.push(cap_rect, HoverTarget::ShelfTile(i));
                if hovered {
                    ctx.hits.push(rem_rect, HoverTarget::ShelfRemove(i));
                }
            }
        }
        ctx.surf.pop_clip();

        if let Some(ref undo) = app.undo {
            let prev_interactive = ctx.interactive;
            ctx.interactive = prev_interactive && !app.drop_hinting;
            draw_undo_toast(
                app,
                ctx,
                RectF::new(rx, sy + sh - 34.0, rw, 32.0),
                &undo.message,
            );
            ctx.interactive = prev_interactive;
        }

        if grid_op < 0.999 {
            ctx.surf.pop_layer();
        }
    }

    if drop_active {
        draw_shelf_drop_overlay(app, ctx.factories, ctx.surf, shelf_rect, da);
    }
    draw_shelf_drop_burst(app, ctx.factories, ctx.surf, shelf_rect);
}
