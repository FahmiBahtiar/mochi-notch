use mochi_winrt::weather::WeatherPlace;

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::features::companion::render::draw_companion_sprite;
use crate::features::companion::state::CompanionAnimator;
use crate::features::widgets::render::{draw_circle_button, draw_pill_button};
use crate::render::{RectF, RenderCtx};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{
    EDGE_STROKE, HOVER_FILL, RECESSED_BG, SIGNAL_AMBER, SURFACE_HI, SURFACE_STEP, TEXT_PRIMARY,
    TEXT_SECONDARY,
};

pub(crate) struct PlacePickerTargets {
    pub search_input: HoverTarget,
    pub search_btn: HoverTarget,
    pub locate_btn: HoverTarget,
    pub close_btn: HoverTarget,
    pub pick_place: fn(usize) -> HoverTarget,
}

pub(crate) struct PlacePickerState<'a> {
    pub search_input: &'a str,
    pub search_focused: bool,
    pub places: &'a [WeatherPlace],
    pub show_close: bool,
    pub targets: &'a PlacePickerTargets,
}

pub(crate) fn draw_place_picker(
    app: &NotchApp,
    ctx: &mut RenderCtx<'_>,
    rect: RectF,
    state: PlacePickerState<'_>,
) {
    let RectF {
        x: wx,
        y: wy,
        w: ww,
        h: wh,
    } = rect;
    let PlacePickerState {
        search_input,
        search_focused,
        places,
        show_close,
        targets,
    } = state;
    let s = app.lang.strings();
    ctx.surf.fill_rounded_rect(rect, 18.0, SURFACE_STEP);
    ctx.surf
        .draw_rounded_rect(rect, 18.0, EDGE_STROKE, 1.0, None);

    let pad = 14.0;
    let row_y = wy + 12.0;
    let close_w = if show_close { 34.0 } else { 0.0 };
    let loc_w = 148.0;
    let search_btn_w = 34.0;
    let input_w = (ww - 2.0 * pad - loc_w - search_btn_w - close_w - 18.0).max(160.0);

    let input_bg = if search_focused {
        RECESSED_BG
    } else if app.hover == targets.search_input {
        SURFACE_HI
    } else {
        RECESSED_BG
    };
    let input_border = if search_focused {
        SIGNAL_AMBER
    } else {
        EDGE_STROKE
    };
    let input_rect = RectF::new(wx + pad, row_y, input_w, 30.0);
    ctx.surf.fill_rounded_rect(input_rect, 15.0, input_bg);
    ctx.surf
        .draw_rounded_rect(input_rect, 15.0, input_border, 1.0, None);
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
    ctx.surf.draw_text(
        ctx.factories,
        show_text,
        RectF::new(wx + pad + 12.0, row_y, input_w - 24.0, 30.0),
        TextStyle::new(FontKind::Ui, 12.0, text_col)
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );
    if search_focused {
        let tw = if search_input.is_empty() {
            0.0
        } else {
            ctx.factories
                .measure_text(
                    search_input,
                    input_w - 24.0,
                    TextStyle::measure(FontKind::Ui, 12.0),
                )
                .0
        };
        let cx_caret = (wx + pad + 12.0 + tw + 1.0).min(wx + pad + input_w - 10.0);
        ctx.surf
            .fill_rect(cx_caret, row_y + 7.0, 1.5, 16.0, TEXT_PRIMARY);
    }
    if ctx.interactive {
        ctx.hits.push(input_rect, targets.search_input);
    }

    let sbx = wx + pad + input_w + 6.0;
    let sb_rect = RectF::square(sbx, row_y, 30.0);
    draw_circle_button(
        ctx.factories,
        ctx.surf,
        sb_rect,
        "lucide:search",
        12.0,
        (SURFACE_HI, TEXT_PRIMARY),
        (
            app.hover == targets.search_btn,
            app.pressed == targets.search_btn,
        ),
    );
    if ctx.interactive {
        ctx.hits.push(sb_rect, targets.search_btn);
    }

    let lbx = sbx + 36.0;
    let lb_rect = RectF::new(lbx, row_y, loc_w, 30.0);
    draw_pill_button(
        ctx.factories,
        ctx.surf,
        lb_rect,
        Some("lucide:locate-fixed"),
        s.weather_locate,
        false,
        (
            app.hover == targets.locate_btn,
            app.pressed == targets.locate_btn,
        ),
    );
    if ctx.interactive {
        ctx.hits.push(lb_rect, targets.locate_btn);
    }

    if show_close {
        let cbx = wx + ww - pad - 30.0;
        let cb_rect = RectF::square(cbx, row_y, 30.0);
        draw_circle_button(
            ctx.factories,
            ctx.surf,
            cb_rect,
            "lucide:x",
            10.5,
            (SURFACE_HI, TEXT_SECONDARY),
            (
                app.hover == targets.close_btn,
                app.pressed == targets.close_btn,
            ),
        );
        if ctx.interactive {
            ctx.hits.push(cb_rect, targets.close_btn);
        }
    }

    let body_y = row_y + 40.0;
    let body_h = (wy + wh - 10.0 - body_y).max(40.0);
    if places.is_empty() {
        let mut perch = CompanionAnimator::default();
        perch.perch();
        draw_companion_sprite(
            ctx.factories,
            ctx.surf,
            &perch,
            wx + (ww - 36.0) * 0.5,
            body_y + 4.0,
            36.0,
        );
        ctx.surf.draw_text(
            ctx.factories,
            s.weather_setup_hint,
            RectF::new(wx + pad, body_y + 44.0, ww - 2.0 * pad, 20.0),
            TextStyle::new(FontKind::Ui, 12.0, TEXT_SECONDARY)
                .align(HAlign::Center, VAlign::Top)
                .ellipsis(),
        );
    } else {
        let count = places.len().min(3);
        let gap = 8.0;
        let card_w = ((ww - 2.0 * pad - gap * ((count - 1) as f32)) / (count as f32)).max(120.0);
        for (i, place) in places.iter().take(3).enumerate() {
            let cx = wx + pad + (i as f32) * (card_w + gap);
            let pick_target = (targets.pick_place)(i);
            let hovered = app.hover == pick_target;
            let bg = if hovered { HOVER_FILL } else { RECESSED_BG };
            let card_rect = RectF::new(cx, body_y, card_w, body_h.min(64.0));
            ctx.surf.fill_rounded_rect(card_rect, 14.0, bg);
            ctx.surf.draw_rounded_rect(
                card_rect,
                14.0,
                if hovered { SIGNAL_AMBER } else { EDGE_STROKE },
                1.0,
                None,
            );
            ctx.surf.draw_text(
                ctx.factories,
                &place.name,
                RectF::new(cx + 12.0, body_y + 10.0, card_w - 24.0, 18.0),
                TextStyle::new(FontKind::Ui, 12.5, TEXT_PRIMARY)
                    .semibold()
                    .align(HAlign::Left, VAlign::Center)
                    .ellipsis(),
            );
            ctx.surf.draw_text(
                ctx.factories,
                &place.detail,
                RectF::new(cx + 12.0, body_y + 30.0, card_w - 24.0, 16.0),
                TextStyle::new(FontKind::Ui, 11.0, TEXT_SECONDARY)
                    .align(HAlign::Left, VAlign::Center)
                    .ellipsis(),
            );
            if ctx.interactive {
                ctx.hits.push(card_rect, pick_target);
            }
        }
    }
}
