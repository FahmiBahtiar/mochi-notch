use windows_numerics::{Matrix3x2, Vector2};

use mochi_winrt::strings::fmt1;

use crate::d2d::{D2dFactories, D2dSurface, FontKind, HAlign, VAlign};
use crate::features::companion::render::draw_companion_sprite;
use crate::features::companion::state::CompanionAnimator;
use crate::features::widgets::render::{
    draw_circle_button, draw_pill_button, draw_undo_toast, rounded_rect_geom,
};
use crate::render::{HitMap, RectF};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{
    Color, OUTLINE, OVERLAY_BUTTON_FILL, SUBTLE_FILL, TEXT_PRIMARY, TEXT_SECONDARY,
};

use super::drop_fx::{draw_shelf_drop_burst, draw_shelf_drop_overlay};

#[expect(clippy::too_many_arguments, reason = "renders shelf page")]
pub(crate) fn draw_shelf_page(
    app: &mut NotchApp,
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    hits: &mut HitMap,
    px: f32,
    py: f32,
    pw: f32,
    ph: f32,
    interactive: bool,
) {
    let sx = px + 16.0;
    let sy = py + 8.0;
    let sw = pw - 32.0;
    let sh = ph - 24.0;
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
        draw_shelf_drop_overlay(app, factories, surf, sx, sy, sw, sh, da);
        return;
    }

    if app.shelf_items.is_empty() && !drop_active {
        surf.draw_rounded_rect(
            sx,
            sy,
            sw,
            sh,
            14.0,
            14.0,
            OUTLINE,
            1.5,
            Some(&factories.dashed_stroke),
        );
        let cy = sy + (sh - 74.0) / 2.0;
        let mut perch = CompanionAnimator::default();
        perch.perch();
        let rx = sx + sw / 2.0 - 38.0;
        draw_companion_sprite(factories, surf, &perch, rx, cy, 48.0);
        surf.draw_text(
            factories,
            "\u{E7B8}",
            rx + 56.0,
            cy + 22.0,
            26.0,
            26.0,
            FontKind::Icon,
            22.0,
            false,
            TEXT_SECONDARY,
            HAlign::Left,
            VAlign::Center,
            false,
            false,
            false,
            false,
        );
        surf.draw_text(
            factories,
            s.shelf_drop_here,
            sx,
            cy + 54.0,
            sw,
            20.0,
            FontKind::Ui,
            13.0,
            false,
            TEXT_SECONDARY,
            HAlign::Center,
            VAlign::Top,
            false,
            false,
            true,
            false,
        );
        draw_shelf_drop_burst(app, factories, surf, sx, sy, sw, sh);
        return;
    }

    if !app.shelf_items.is_empty() {
        let grid_op = if drop_active {
            (1.0 - 0.85 * da).max(0.05)
        } else {
            1.0
        };
        if grid_op < 0.999 {
            surf.push_layer(sx, sy, sw, sh, grid_op, None, None);
        }

        let footer_h = 32.0;
        let grid_h = (sh - footer_h).max(40.0);
        let cols = 8usize;
        let col_w = sw / (cols as f32);
        let rows = app.shelf_items.len().div_ceil(cols);
        let total_h = (rows as f32) * 84.0;
        let max_scroll = (total_h - grid_h).max(0.0) as f64;
        app.shelf_scroll = app.shelf_scroll.clamp(0.0, max_scroll);
        let scroll = app.shelf_scroll as f32;
        if interactive && !app.drop_hinting {
            hits.scroll_rect = Some(RectF {
                x: sx,
                y: sy,
                w: sw,
                h: grid_h,
            });
        }

        surf.push_clip(sx, sy, sw, grid_h);
        for i in 0..app.shelf_items.len() {
            let col = i % cols;
            let row = i / cols;
            let tx = sx + (col as f32) * col_w + 1.0;
            let base_ty = sy - scroll + (row as f32) * 84.0 + 1.0;
            let tw = col_w - 2.0;
            let th = 82.0;
            if base_ty + th < sy || base_ty > sy + grid_h {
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
                let elastic = if p < 0.45 {
                    let u = p / 0.45;
                    0.45 + 0.70 * (1.0 - (1.0 - u).powi(2))
                } else {
                    let u = (p - 0.45) / 0.55;
                    1.15 - 0.15
                        * (1.0
                            - (1.0 - u).powi(2) * (1.0 - 0.35 * (u * std::f32::consts::PI).sin()))
                };
                (base_ty + 8.0 * (1.0 - ease_out), elastic)
            } else {
                (base_ty, 1.0)
            };
            if flash > 0.005 {
                surf.set_transform(Matrix3x2::scale_around(
                    tile_scale,
                    tile_scale,
                    Vector2::new(tx + tw * 0.5, ty + th * 0.5),
                ));
                let glow = app.accent.lerp(TEXT_PRIMARY, 0.35);
                surf.fill_rounded_rect(tx, ty, tw, th, 12.0, 12.0, glow.with_alpha(0.26 * flash));
                surf.draw_rounded_rect(
                    tx,
                    ty,
                    tw,
                    th,
                    12.0,
                    12.0,
                    glow.with_alpha(0.78 * flash),
                    1.6,
                    None,
                );
            } else if hovered {
                surf.fill_rounded_rect(tx, ty, tw, th, 12.0, 12.0, SUBTLE_FILL);
            }
            let op = if item.available { 1.0 } else { 0.45 };
            let ix = tx + (tw - 44.0) / 2.0;
            let iy = ty + 8.0;
            if let Some(ref dec) = item.decoded {
                if let Some(bmp) = surf.get_or_upload_image(item.image_id, dec)
                    && let Some(rgeom) = rounded_rect_geom(factories, ix, iy, 44.0, 40.0, 8.0)
                {
                    surf.push_layer(ix, iy, 44.0, 40.0, op, Some(&rgeom), None);
                    surf.draw_bitmap(&bmp, ix, iy, 44.0, 40.0, 1.0);
                    surf.pop_layer();
                }
            } else if let Some(ref icon) = item.icon
                && let Some(bmp) =
                    surf.get_or_upload_bgra(item.image_id, icon.width, icon.height, &icon.bgra)
            {
                surf.draw_bitmap(&bmp, ix + 6.0, iy + 4.0, 32.0, 32.0, op);
            }
            surf.draw_text(
                factories,
                &item.name,
                tx + 4.0,
                ty + 53.0,
                tw - 8.0,
                28.0,
                FontKind::Ui,
                11.0,
                false,
                TEXT_PRIMARY.with_alpha(op),
                HAlign::Center,
                VAlign::Top,
                false,
                true,
                true,
                false,
            );
            if flash > 0.005 {
                let p = (1.0 - flash).clamp(0.0, 1.0);
                if (0.12..=0.82).contains(&p) {
                    let sp = (p - 0.12) / 0.70;
                    let sx_glow = tx + tw * (-0.2 + 1.4 * sp);
                    surf.fill_rounded_rect_radial_glow(
                        tx,
                        ty,
                        tw,
                        th,
                        12.0,
                        sx_glow,
                        ty + th * 0.45,
                        26.0,
                        44.0,
                        TEXT_PRIMARY.with_alpha(0.32 * (1.0 - (sp * 2.0 - 1.0).abs())),
                        Color::argb(0, 0, 0, 0),
                    );
                }
                surf.set_transform(Matrix3x2::identity());
            }
            if hovered && interactive {
                let rx = tx + tw - 22.0;
                let ry = ty + 2.0;
                draw_circle_button(
                    factories,
                    surf,
                    rx,
                    ry,
                    20.0,
                    "\u{E711}",
                    8.0,
                    OVERLAY_BUTTON_FILL,
                    TEXT_PRIMARY,
                    app.hover == HoverTarget::ShelfRemove(i),
                    app.pressed == HoverTarget::ShelfRemove(i),
                );
                hits.push(
                    RectF {
                        x: tx,
                        y: ty,
                        w: tw,
                        h: th,
                    },
                    HoverTarget::ShelfTile(i),
                );
                hits.push(
                    RectF {
                        x: rx,
                        y: ry,
                        w: 20.0,
                        h: 20.0,
                    },
                    HoverTarget::ShelfRemove(i),
                );
            } else if interactive && !app.drop_hinting {
                hits.push(
                    RectF {
                        x: tx,
                        y: ty,
                        w: tw,
                        h: th,
                    },
                    HoverTarget::ShelfTile(i),
                );
            }
        }
        surf.pop_clip();

        if let Some(ref undo) = app.undo {
            draw_undo_toast(
                app,
                factories,
                surf,
                hits,
                sx,
                sy + grid_h - 36.0,
                sw,
                &undo.message,
                interactive && !app.drop_hinting,
            );
        }

        let fy = sy + grid_h + 4.0;
        let count = app.shelf_items.len();
        let count_txt = if count == 1 {
            s.shelf_count_one.to_string()
        } else {
            fmt1(s.shelf_count, &count.to_string())
        };
        surf.draw_text(
            factories,
            &count_txt,
            sx + 8.0,
            fy,
            sw - 100.0,
            28.0,
            FontKind::Ui,
            11.0,
            false,
            TEXT_SECONDARY,
            HAlign::Left,
            VAlign::Center,
            false,
            false,
            true,
            false,
        );
        let cw = (factories
            .measure_text(
                s.shelf_clear,
                FontKind::Ui,
                12.0,
                false,
                false,
                120.0,
                false,
            )
            .0
            + 24.0)
            .max(64.0);
        let cx = sx + sw - cw;
        draw_pill_button(
            factories,
            surf,
            cx,
            fy,
            cw,
            28.0,
            None,
            s.shelf_clear,
            false,
            app.hover == HoverTarget::ShelfClear,
            app.pressed == HoverTarget::ShelfClear,
        );
        if interactive && !app.drop_hinting {
            hits.push(
                RectF {
                    x: cx,
                    y: fy,
                    w: cw,
                    h: 28.0,
                },
                HoverTarget::ShelfClear,
            );
        }

        if grid_op < 0.999 {
            surf.pop_layer();
        }
    }

    if drop_active {
        draw_shelf_drop_overlay(app, factories, surf, sx, sy, sw, sh, da);
    }
    draw_shelf_drop_burst(app, factories, surf, sx, sy, sw, sh);
}
