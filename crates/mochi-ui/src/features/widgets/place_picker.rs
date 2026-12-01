use mochi_winrt::weather::WeatherPlace;

use crate::d2d::{D2dFactories, D2dSurface, FontKind, HAlign, VAlign};
use crate::features::companion::render::draw_companion_sprite;
use crate::features::companion::state::CompanionAnimator;
use crate::features::widgets::render::{draw_circle_button, draw_pill_button};
use crate::render::{HitMap, RectF};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{Color, HOVER_FILL, SUBTLE_FILL, TEXT_PRIMARY, TEXT_SECONDARY};

pub(crate) struct PlacePickerTargets {
    pub search_input: HoverTarget,
    pub search_btn: HoverTarget,
    pub locate_btn: HoverTarget,
    pub close_btn: HoverTarget,
    pub pick_place: fn(usize) -> HoverTarget,
}

#[expect(clippy::too_many_arguments, reason = "renders shared city picker card")]
pub(crate) fn draw_place_picker(
    app: &NotchApp,
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    hits: &mut HitMap,
    wx: f32,
    wy: f32,
    ww: f32,
    wh: f32,
    accent: Color,
    search_input: &str,
    search_focused: bool,
    places: &[WeatherPlace],
    show_close: bool,
    targets: &PlacePickerTargets,
    interactive: bool,
) {
    let s = app.lang.strings();
    surf.fill_rounded_rect_radial_glow(
        wx,
        wy,
        ww,
        wh,
        16.0,
        wx + ww * 0.25,
        wy + wh * 0.3,
        ww * 0.55,
        wh * 0.9,
        accent.with_alpha(0.16),
        Color::argb(0, 0, 0, 0),
    );
    surf.fill_rounded_rect(
        wx,
        wy,
        ww,
        wh,
        16.0,
        16.0,
        Color::argb(0x10, 0xFF, 0xFF, 0xFF),
    );
    surf.draw_rounded_rect(
        wx,
        wy,
        ww,
        wh,
        16.0,
        16.0,
        Color::argb(0x1E, 0xFF, 0xFF, 0xFF),
        1.0,
        None,
    );

    let pad = 14.0;
    let row_y = wy + 12.0;
    let close_w = if show_close { 34.0 } else { 0.0 };
    let loc_w = 148.0;
    let search_btn_w = 34.0;
    let input_w = (ww - 2.0 * pad - loc_w - search_btn_w - close_w - 18.0).max(160.0);

    let input_bg = if search_focused {
        Color::argb(0x1E, 0xFF, 0xFF, 0xFF)
    } else if app.hover == targets.search_input {
        HOVER_FILL
    } else {
        Color::argb(0x14, 0xFF, 0xFF, 0xFF)
    };
    let input_border = if search_focused {
        accent.with_alpha(0.75)
    } else {
        Color::argb(0x22, 0xFF, 0xFF, 0xFF)
    };
    surf.fill_rounded_rect(wx + pad, row_y, input_w, 30.0, 15.0, 15.0, input_bg);
    surf.draw_rounded_rect(
        wx + pad,
        row_y,
        input_w,
        30.0,
        15.0,
        15.0,
        input_border,
        1.0,
        None,
    );
    let show_text = if search_input.is_empty() {
        s.weather_search_city
    } else {
        search_input
    };
    let text_col = if search_input.is_empty() {
        TEXT_SECONDARY
    } else {
        TEXT_PRIMARY
    };
    surf.draw_text(
        factories,
        show_text,
        wx + pad + 12.0,
        row_y,
        input_w - 24.0,
        30.0,
        FontKind::Ui,
        12.0,
        false,
        text_col,
        HAlign::Left,
        VAlign::Center,
        false,
        false,
        true,
        false,
    );
    if search_focused {
        let tw = if search_input.is_empty() {
            0.0
        } else {
            factories
                .measure_text(
                    search_input,
                    FontKind::Ui,
                    12.0,
                    false,
                    false,
                    input_w - 24.0,
                    false,
                )
                .0
        };
        let cx_caret = (wx + pad + 12.0 + tw + 1.0).min(wx + pad + input_w - 10.0);
        surf.fill_rect(cx_caret, row_y + 7.0, 1.5, 16.0, TEXT_PRIMARY);
    }
    if interactive {
        hits.push(
            RectF {
                x: wx + pad,
                y: row_y,
                w: input_w,
                h: 30.0,
            },
            targets.search_input,
        );
    }

    let sbx = wx + pad + input_w + 6.0;
    draw_circle_button(
        factories,
        surf,
        sbx,
        row_y,
        30.0,
        "\u{E721}",
        12.0,
        SUBTLE_FILL,
        TEXT_PRIMARY,
        app.hover == targets.search_btn,
        app.pressed == targets.search_btn,
    );
    if interactive {
        hits.push(
            RectF {
                x: sbx,
                y: row_y,
                w: 30.0,
                h: 30.0,
            },
            targets.search_btn,
        );
    }

    let lbx = sbx + 36.0;
    draw_pill_button(
        factories,
        surf,
        lbx,
        row_y,
        loc_w,
        30.0,
        Some("\u{E81D}"),
        s.weather_locate,
        false,
        app.hover == targets.locate_btn,
        app.pressed == targets.locate_btn,
    );
    if interactive {
        hits.push(
            RectF {
                x: lbx,
                y: row_y,
                w: loc_w,
                h: 30.0,
            },
            targets.locate_btn,
        );
    }

    if show_close {
        let cbx = wx + ww - pad - 30.0;
        draw_circle_button(
            factories,
            surf,
            cbx,
            row_y,
            30.0,
            "\u{E711}",
            10.5,
            SUBTLE_FILL,
            TEXT_SECONDARY,
            app.hover == targets.close_btn,
            app.pressed == targets.close_btn,
        );
        if interactive {
            hits.push(
                RectF {
                    x: cbx,
                    y: row_y,
                    w: 30.0,
                    h: 30.0,
                },
                targets.close_btn,
            );
        }
    }

    let body_y = row_y + 40.0;
    let body_h = (wy + wh - 10.0 - body_y).max(40.0);
    if places.is_empty() {
        let mut perch = CompanionAnimator::default();
        perch.perch();
        draw_companion_sprite(
            factories,
            surf,
            &perch,
            wx + (ww - 36.0) * 0.5,
            body_y + 4.0,
            36.0,
        );
        surf.draw_text(
            factories,
            s.weather_setup_hint,
            wx + pad,
            body_y + 44.0,
            ww - 2.0 * pad,
            20.0,
            FontKind::Ui,
            12.0,
            false,
            TEXT_SECONDARY,
            HAlign::Center,
            VAlign::Top,
            false,
            false,
            true,
            false,
        );
    } else {
        let count = places.len().min(3);
        let gap = 8.0;
        let card_w = ((ww - 2.0 * pad - gap * ((count - 1) as f32)) / (count as f32)).max(120.0);
        for (i, place) in places.iter().take(3).enumerate() {
            let cx = wx + pad + (i as f32) * (card_w + gap);
            let pick_target = (targets.pick_place)(i);
            let hovered = app.hover == pick_target;
            let bg = if hovered {
                HOVER_FILL
            } else {
                Color::argb(0x12, 0xFF, 0xFF, 0xFF)
            };
            surf.fill_rounded_rect(cx, body_y, card_w, body_h.min(64.0), 12.0, 12.0, bg);
            surf.draw_rounded_rect(
                cx,
                body_y,
                card_w,
                body_h.min(64.0),
                12.0,
                12.0,
                if hovered {
                    accent.with_alpha(0.55)
                } else {
                    Color::argb(0x1A, 0xFF, 0xFF, 0xFF)
                },
                1.0,
                None,
            );
            surf.draw_text(
                factories,
                &place.name,
                cx + 12.0,
                body_y + 10.0,
                card_w - 24.0,
                18.0,
                FontKind::Ui,
                12.5,
                true,
                TEXT_PRIMARY,
                HAlign::Left,
                VAlign::Center,
                false,
                false,
                true,
                false,
            );
            surf.draw_text(
                factories,
                &place.detail,
                cx + 12.0,
                body_y + 30.0,
                card_w - 24.0,
                16.0,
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
            if interactive {
                hits.push(
                    RectF {
                        x: cx,
                        y: body_y,
                        w: card_w,
                        h: body_h.min(64.0),
                    },
                    pick_target,
                );
            }
        }
    }
}
