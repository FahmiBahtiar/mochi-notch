use crate::d2d::{FontKind, HAlign, RectF, TextStyle, VAlign};
use crate::theme::{
    HAIRLINE, HOVER_FILL, SIGNAL_AMBER, SIGNAL_INK, SURFACE_HI, SURFACE_STEP, TEXT_HINT,
    TEXT_PRIMARY, TEXT_SECONDARY,
};

use super::SettingsState;
use super::actions::SettingAction;

pub(super) const ROW_SINGLE_H: f32 = 48.0;

pub(super) fn switch_row_height(st: &SettingsState, cw: f32, hint: Option<&str>) -> f32 {
    let Some(hint_text) = hint else {
        return ROW_SINGLE_H;
    };
    let lw = (cw - 36.0 - 60.0).max(40.0);
    let h = st
        .factories
        .measure_text(hint_text, lw, TextStyle::measure(FontKind::Ui, 11.5).wrap())
        .1;
    if h <= 20.0 { 60.0 } else { 74.0 }
}

pub(super) fn is_visible_band(st: &SettingsState, y: f32, h: f32) -> bool {
    y + h >= st.view_top && y <= st.view_bottom
}

pub(super) fn draw_card_frame(
    st: &mut SettingsState,
    cx: f32,
    y: f32,
    cw: f32,
    row_heights: &[f32],
    extra_bottom: f32,
    divider_before_extra: bool,
) -> f32 {
    let rows_sum: f32 = row_heights.iter().sum();
    let total_h = 12.0 + rows_sum + extra_bottom;
    if !is_visible_band(st, y, total_h) {
        return total_h;
    }
    let rect = RectF::new(cx, y, cw, total_h);
    st.surface.fill_rounded_rect(rect, 18.0, SURFACE_STEP);
    st.surface
        .draw_rounded_rect(rect, 18.0, HAIRLINE, 1.0, None);
    let mut dy = y + 6.0;
    for (i, &rh) in row_heights.iter().enumerate() {
        dy += rh;
        if i + 1 < row_heights.len() || (extra_bottom > 0.0 && divider_before_extra) {
            st.surface
                .fill_rect(cx + 18.0, dy, cw - 36.0, 1.0, HAIRLINE);
        }
    }
    total_h
}

pub(super) fn draw_switch_row(
    st: &mut SettingsState,
    rect: RectF,
    label: &str,
    hint: Option<&str>,
    on: bool,
    act: SettingAction,
) {
    if !is_visible_band(st, rect.y, rect.h) {
        return;
    }
    let RectF { x, y, w, h } = rect;
    let lw = (w - 60.0).max(40.0);
    if let Some(hint_text) = hint {
        st.surface.draw_text(
            &st.factories,
            label,
            RectF::new(x, y + 10.0, lw, 19.0),
            TextStyle::new(FontKind::Ui, 13.5, TEXT_PRIMARY)
                .align(HAlign::Left, VAlign::Center)
                .ellipsis(),
        );
        if h >= 70.0 {
            st.surface.draw_text(
                &st.factories,
                hint_text,
                RectF::new(x, y + 31.0, lw, 34.0),
                TextStyle::new(FontKind::Ui, 11.5, TEXT_HINT)
                    .align(HAlign::Left, VAlign::Top)
                    .wrap(),
            );
        } else {
            st.surface.draw_text(
                &st.factories,
                hint_text,
                RectF::new(x, y + 31.0, lw, 18.0),
                TextStyle::new(FontKind::Ui, 11.5, TEXT_HINT)
                    .align(HAlign::Left, VAlign::Center)
                    .ellipsis(),
            );
        }
    } else {
        st.surface.draw_text(
            &st.factories,
            label,
            RectF::new(x, y, lw, h),
            TextStyle::new(FontKind::Ui, 13.5, TEXT_PRIMARY)
                .align(HAlign::Left, VAlign::Center)
                .ellipsis(),
        );
    }
    let hovered = st.hover_action.as_ref() == Some(&act);
    let sx = x + w - 42.0;
    let sy = y + (h - 22.0) * 0.5;
    let bg = match (on, hovered) {
        (true, true) => SIGNAL_AMBER.lerp(TEXT_PRIMARY, 0.14),
        (true, false) => SIGNAL_AMBER,
        (false, true) => HOVER_FILL,
        (false, false) => SURFACE_HI,
    };
    let switch_rect = RectF::new(sx, sy, 42.0, 22.0);
    st.surface.fill_rounded_rect(switch_rect, 11.0, bg);
    if !on {
        st.surface
            .draw_rounded_rect(switch_rect, 11.0, HAIRLINE, 1.0, None);
    }
    let thumb_x = if on { sx + 23.0 } else { sx + 3.0 };
    let thumb_col = if on { SIGNAL_INK } else { TEXT_SECONDARY };
    st.surface
        .fill_ellipse(thumb_x + 8.0, sy + 11.0, 8.0, 8.0, thumb_col);
    st.hits.push((switch_rect, act));
}

pub(super) fn draw_pill_row(
    st: &mut SettingsState,
    rect: RectF,
    label: &str,
    btn_label: &str,
    act: SettingAction,
) {
    if !is_visible_band(st, rect.y, rect.h) {
        return;
    }
    let RectF { x, y, w, h } = rect;
    let max_bw = (w * 0.48).max(120.0);
    let bw = (st
        .factories
        .measure_text(btn_label, max_bw, TextStyle::measure(FontKind::Ui, 12.0))
        .0
        + 28.0)
        .clamp(72.0, max_bw);
    st.surface.draw_text(
        &st.factories,
        label,
        RectF::new(x, y, (w - bw - 14.0).max(40.0), h),
        TextStyle::new(FontKind::Ui, 13.5, TEXT_PRIMARY)
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );
    draw_pill_btn_at(
        st,
        RectF::new(x + w - bw, y + (h - 28.0) * 0.5, bw, 28.0),
        btn_label,
        act,
    );
}

pub(super) fn draw_pill_btn_at(
    st: &mut SettingsState,
    rect: RectF,
    label: &str,
    act: SettingAction,
) {
    if !is_visible_band(st, rect.y, rect.h) {
        return;
    }
    let hovered = st.hover_action.as_ref() == Some(&act);
    let r = rect.h / 2.0;
    st.surface
        .fill_rounded_rect(rect, r, if hovered { HOVER_FILL } else { SURFACE_HI });
    st.surface.draw_rounded_rect(rect, r, HAIRLINE, 1.0, None);
    st.surface.draw_text(
        &st.factories,
        label,
        rect,
        TextStyle::new(FontKind::Ui, 12.0, TEXT_PRIMARY)
            .align(HAlign::Center, VAlign::Center)
            .ellipsis(),
    );
    st.hits.push((rect, act));
}

pub(super) fn draw_stepper_row(
    st: &mut SettingsState,
    rect: RectF,
    label: &str,
    val_str: &str,
    dec: SettingAction,
    inc: SettingAction,
) {
    if !is_visible_band(st, rect.y, rect.h) {
        return;
    }
    let RectF { x, y, w, h } = rect;
    st.surface.draw_text(
        &st.factories,
        label,
        RectF::new(x, y, (w - 140.0).max(40.0), h),
        TextStyle::new(FontKind::Ui, 13.5, TEXT_PRIMARY)
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );
    let rx = x + w - 124.0;
    let ry = y + (h - 28.0) * 0.5;
    let pill_rect = RectF::new(rx, ry, 124.0, 28.0);
    st.surface.fill_rounded_rect(pill_rect, 14.0, SURFACE_HI);

    let dec_hover = st.hover_action.as_ref() == Some(&dec);
    let inc_hover = st.hover_action.as_ref() == Some(&inc);
    if dec_hover {
        st.surface
            .fill_rounded_rect(RectF::new(rx + 1.0, ry + 1.0, 27.0, 26.0), 13.0, HOVER_FILL);
    }
    if inc_hover {
        st.surface.fill_rounded_rect(
            RectF::new(rx + 96.0, ry + 1.0, 27.0, 26.0),
            13.0,
            HOVER_FILL,
        );
    }
    st.surface
        .draw_rounded_rect(pill_rect, 14.0, HAIRLINE, 1.0, None);
    st.surface
        .fill_rect(rx + 28.0, ry + 5.0, 1.0, 18.0, HAIRLINE);
    st.surface
        .fill_rect(rx + 96.0, ry + 5.0, 1.0, 18.0, HAIRLINE);

    st.surface.draw_svg_icon(
        &st.factories,
        "lucide:minus",
        (rx + 8.0, ry + 8.0),
        12.0,
        if dec_hover {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        },
        1.75,
    );
    st.hits.push((RectF::square(rx, ry, 28.0), dec));

    st.surface.draw_text(
        &st.factories,
        val_str,
        RectF::new(rx + 28.0, ry + 0.5, 68.0, 28.0),
        TextStyle::new(FontKind::Num, 12.5, TEXT_PRIMARY)
            .align(HAlign::Center, VAlign::Center)
            .tabular(),
    );

    st.surface.draw_svg_icon(
        &st.factories,
        "lucide:plus",
        (rx + 104.0, ry + 8.0),
        12.0,
        if inc_hover {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        },
        1.75,
    );
    st.hits.push((RectF::square(rx + 96.0, ry, 28.0), inc));
}
