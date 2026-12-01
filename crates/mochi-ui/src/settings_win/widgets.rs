use crate::d2d::{FontKind, HAlign, VAlign};
use crate::render::RectF;
use crate::theme::{
    Color, HOVER_FILL, INVERSE_FILL, INVERSE_TEXT, PILL_FILL, PILL_FOREGROUND, TEXT_HINT,
    TEXT_PRIMARY, TRACK,
};

use super::SettingsState;
use super::actions::SettingAction;

#[expect(clippy::too_many_arguments, reason = "renders settings switch row")]
pub(super) fn draw_switch_row(
    st: &mut SettingsState,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    hint: Option<&str>,
    on: bool,
    act: SettingAction,
) {
    let lw = (w - 60.0).max(40.0);
    if let Some(h) = hint {
        st.surface.draw_text(
            &st.factories,
            label,
            x,
            y + 6.0,
            lw,
            20.0,
            FontKind::Ui,
            14.0,
            false,
            TEXT_PRIMARY,
            HAlign::Left,
            VAlign::Top,
            false,
            false,
            true,
            false,
        );
        st.surface.draw_text(
            &st.factories,
            h,
            x,
            y + 26.0,
            lw,
            20.0,
            FontKind::Ui,
            12.0,
            false,
            TEXT_HINT,
            HAlign::Left,
            VAlign::Top,
            false,
            false,
            true,
            false,
        );
    } else {
        st.surface.draw_text(
            &st.factories,
            label,
            x,
            y,
            lw,
            50.0,
            FontKind::Ui,
            14.0,
            false,
            TEXT_PRIMARY,
            HAlign::Left,
            VAlign::Center,
            false,
            false,
            true,
            false,
        );
    }
    let sx = x + w - 42.0;
    let sy = y + 14.0;
    let bg = if on { INVERSE_FILL } else { TRACK };
    st.surface
        .fill_rounded_rect(sx, sy, 42.0, 22.0, 11.0, 11.0, bg);
    let thumb_x = if on { sx + 23.0 } else { sx + 3.0 };
    let thumb_col = if on {
        INVERSE_TEXT
    } else {
        Color::argb(0xB3, 0xFF, 0xFF, 0xFF)
    };
    st.surface
        .fill_ellipse(thumb_x + 8.0, sy + 11.0, 8.0, 8.0, thumb_col);
    st.hits.push((
        RectF {
            x: sx,
            y: sy,
            w: 42.0,
            h: 22.0,
        },
        act,
    ));
}

pub(super) fn draw_pill_row(
    st: &mut SettingsState,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    btn_label: &str,
    act: SettingAction,
) {
    let bw = (st
        .factories
        .measure_text(btn_label, FontKind::Ui, 12.0, false, false, 200.0, false)
        .0
        + 24.0)
        .clamp(64.0, 200.0);
    st.surface.draw_text(
        &st.factories,
        label,
        x,
        y,
        (w - bw - 12.0).max(40.0),
        50.0,
        FontKind::Ui,
        14.0,
        false,
        TEXT_PRIMARY,
        HAlign::Left,
        VAlign::Center,
        false,
        false,
        true,
        false,
    );
    draw_pill_btn_at(st, x + w - bw, y + 11.0, bw, 28.0, btn_label, act);
}

pub(super) fn draw_pill_btn_at(
    st: &mut SettingsState,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    label: &str,
    act: SettingAction,
) {
    let hovered = st.hover_action.as_ref() == Some(&act);
    st.surface.fill_rounded_rect(
        x,
        y,
        w,
        h,
        h / 2.0,
        h / 2.0,
        if hovered { HOVER_FILL } else { PILL_FILL },
    );
    st.surface.draw_text(
        &st.factories,
        label,
        x,
        y,
        w,
        h,
        FontKind::Ui,
        12.0,
        false,
        PILL_FOREGROUND,
        HAlign::Center,
        VAlign::Center,
        false,
        false,
        true,
        false,
    );
    st.hits.push((RectF { x, y, w, h }, act));
}

#[expect(clippy::too_many_arguments, reason = "renders stepper row")]
pub(super) fn draw_stepper_row(
    st: &mut SettingsState,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    val_str: &str,
    dec: SettingAction,
    inc: SettingAction,
) {
    st.surface.draw_text(
        &st.factories,
        label,
        x,
        y,
        (w - 140.0).max(40.0),
        50.0,
        FontKind::Ui,
        14.0,
        false,
        TEXT_PRIMARY,
        HAlign::Left,
        VAlign::Center,
        false,
        false,
        true,
        false,
    );
    let rx = x + w - 124.0;
    let ry = y + 11.0;
    st.surface
        .fill_rounded_rect(rx, ry, 28.0, 28.0, 14.0, 14.0, PILL_FILL);
    st.surface.draw_text(
        &st.factories,
        "−",
        rx,
        ry,
        28.0,
        28.0,
        FontKind::Ui,
        14.0,
        false,
        TEXT_PRIMARY,
        HAlign::Center,
        VAlign::Center,
        false,
        false,
        false,
        false,
    );
    st.hits.push((
        RectF {
            x: rx,
            y: ry,
            w: 28.0,
            h: 28.0,
        },
        dec,
    ));

    st.surface.draw_text(
        &st.factories,
        val_str,
        rx + 28.0,
        ry,
        68.0,
        28.0,
        FontKind::Ui,
        13.0,
        false,
        TEXT_PRIMARY,
        HAlign::Center,
        VAlign::Center,
        true,
        false,
        false,
        false,
    );

    st.surface
        .fill_rounded_rect(rx + 96.0, ry, 28.0, 28.0, 14.0, 14.0, PILL_FILL);
    st.surface.draw_text(
        &st.factories,
        "+",
        rx + 96.0,
        ry,
        28.0,
        28.0,
        FontKind::Ui,
        14.0,
        false,
        TEXT_PRIMARY,
        HAlign::Center,
        VAlign::Center,
        false,
        false,
        false,
        false,
    );
    st.hits.push((
        RectF {
            x: rx + 96.0,
            y: ry,
            w: 28.0,
            h: 28.0,
        },
        inc,
    ));
}
