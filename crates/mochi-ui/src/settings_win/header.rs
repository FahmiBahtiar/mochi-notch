use mochi_winrt::strings::Strings;

use crate::d2d::{FontKind, HAlign, RectF, TextStyle, VAlign};
use crate::features::companion::render::draw_companion_sprite;
use crate::features::companion::state::CompanionAnimator;
use crate::theme::{
    GROUND, HAIRLINE, SIGNAL_AMBER, SURFACE_HI, SURFACE_STEP, TEXT_HINT, TEXT_PRIMARY,
    TEXT_SECONDARY,
};

use super::SettingsState;
use super::actions::SettingAction;
use super::widgets::{
    ROW_SINGLE_H, draw_card_frame, draw_pill_row, draw_switch_row, switch_row_height,
};

fn nav_notices_label(s: &Strings) -> &str {
    if s.settings_notices.eq_ignore_ascii_case("Notch notices") {
        return "Notices";
    }
    if s.settings_notices.eq_ignore_ascii_case("Notifikasi notch") {
        return "Notifikasi";
    }
    s.settings_notices
}

pub(super) fn draw_top_bar(st: &mut SettingsState, s: &Strings, w: f32, top_h: f32) {
    st.surface.fill_rect(0.0, 0.0, w, top_h, GROUND);
    st.surface.fill_rect(0.0, top_h - 1.0, w, 1.0, HAIRLINE);

    let mochi_style = TextStyle::new(FontKind::Display, 18.0, TEXT_PRIMARY)
        .semibold()
        .align(HAlign::Left, VAlign::Center);
    let mochi_w = st.factories.measure_text("Mochi", 120.0, mochi_style).0;
    st.surface.draw_text(
        &st.factories,
        "Mochi",
        RectF::new(24.0, 0.0, mochi_w + 4.0, top_h),
        mochi_style,
    );
    let ver = format!("v{}", env!("CARGO_PKG_VERSION"));
    let ver_style = TextStyle::new(FontKind::Num, 11.5, TEXT_HINT)
        .align(HAlign::Left, VAlign::Center)
        .tabular();
    let ver_w = st.factories.measure_text(&ver, 80.0, ver_style).0;
    let ver_x = 24.0 + mochi_w + 8.0;
    st.surface.draw_text(
        &st.factories,
        &ver,
        RectF::new(ver_x, 1.5, ver_w + 4.0, top_h),
        ver_style,
    );
    let brand_right = ver_x + ver_w + 14.0;

    let nav_titles = [
        s.settings_general,
        s.settings_updates,
        s.settings_media,
        "Google",
        s.settings_weather,
        nav_notices_label(s),
        s.settings_activities,
        s.focus_focus,
        s.settings_water,
        "Mochi",
        s.settings_agents,
    ];
    let mut text_ws = [0.0_f32; 11];
    let nav_measure = TextStyle::measure(FontKind::Ui, 11.5).semibold();
    for (i, title) in nav_titles.iter().enumerate() {
        text_ws[i] = st.factories.measure_text(title, 120.0, nav_measure).0;
    }

    let avail_w = (w - 24.0 - brand_right).max(220.0);
    let outer_pad = 6.0_f32;
    let mut pad_x = 14.0_f32;
    let mut gap = 2.0_f32;
    let raw_sum: f32 = text_ws.iter().sum();
    let mut total_nav_w = raw_sum + 11.0 * pad_x + 10.0 * gap + outer_pad;
    if total_nav_w > avail_w {
        let min_pad = 6.0_f32;
        let min_gap = 1.0_f32;
        let min_total = raw_sum + 11.0 * min_pad + 10.0 * min_gap + outer_pad;
        if min_total <= avail_w {
            let extra = avail_w - min_total;
            let max_extra = 11.0 * (pad_x - min_pad) + 10.0 * (gap - min_gap);
            let t = (extra / max_extra).clamp(0.0, 1.0);
            pad_x = min_pad + (pad_x - min_pad) * t;
            gap = min_gap + (gap - min_gap) * t;
        } else {
            pad_x = min_pad;
            gap = min_gap;
        }
        total_nav_w = raw_sum + 11.0 * pad_x + 10.0 * gap + outer_pad;
    }

    let mut pill_ws = [0.0_f32; 11];
    for i in 0..11 {
        pill_ws[i] = text_ws[i] + pad_x;
    }
    if total_nav_w > avail_w {
        let usable = (avail_w - outer_pad - 10.0 * gap).max(110.0);
        let sum_pills: f32 = pill_ws.iter().sum();
        let scale = usable / sum_pills.max(1.0);
        for pw in &mut pill_ws {
            *pw *= scale;
        }
        total_nav_w = pill_ws.iter().sum::<f32>() + 10.0 * gap + outer_pad;
    }

    let nav_x = (w - 24.0 - total_nav_w).max(brand_right);
    let nav_y = (top_h - 32.0) * 0.5;
    let nav_h = 32.0_f32;
    let nav_rect = RectF::new(nav_x, nav_y, total_nav_w, nav_h);
    st.surface.fill_rounded_rect(nav_rect, 16.0, SURFACE_STEP);
    st.surface
        .draw_rounded_rect(nav_rect, 16.0, HAIRLINE, 1.0, None);

    let mut px_nav = nav_x + 3.0;
    for (i, title) in nav_titles.iter().enumerate() {
        let pw = pill_ws[i];
        let active = st.active_section == i;
        let hovered = st.hover_action.as_ref() == Some(&SettingAction::Nav(i));
        let pill_rect = RectF::new(px_nav, nav_y + 3.0, pw, 26.0);
        if active {
            st.surface.fill_rounded_rect(pill_rect, 13.0, SURFACE_HI);
            st.surface
                .draw_rounded_rect(pill_rect, 13.0, HAIRLINE, 1.0, None);
        } else if hovered {
            st.surface.fill_rounded_rect(pill_rect, 13.0, SURFACE_HI);
        }
        st.surface.draw_text(
            &st.factories,
            title,
            pill_rect,
            TextStyle::new(
                FontKind::Ui,
                11.5,
                if active {
                    SIGNAL_AMBER
                } else if hovered {
                    TEXT_PRIMARY
                } else {
                    TEXT_SECONDARY
                },
            )
            .with_semibold(active)
            .align(HAlign::Center, VAlign::Center)
            .ellipsis(),
        );
        st.hits.push((pill_rect, SettingAction::Nav(i)));
        px_nav += pw + gap;
    }
}

pub(super) fn draw_preview_bento(st: &mut SettingsState, cx: f32, cw: f32, y: &mut f32) {
    let bento_h = 64.0_f32;
    let bento_rect = RectF::new(cx, *y, cw, bento_h);
    st.surface.fill_rounded_rect(bento_rect, 18.0, SURFACE_STEP);
    st.surface
        .draw_rounded_rect(bento_rect, 18.0, HAIRLINE, 1.0, None);

    let mut preview_anim = CompanionAnimator::default();
    preview_anim.perch();
    let sprite_size = 56.0_f32;
    let sprite_x = cx + 18.0;
    let sprite_y = *y + (bento_h - sprite_size) * 0.5;
    draw_companion_sprite(
        &st.factories,
        &mut st.surface,
        &preview_anim,
        sprite_x,
        sprite_y,
        sprite_size,
    );

    let badge_style = TextStyle::new(FontKind::Ui, 11.0, TEXT_SECONDARY)
        .align(HAlign::Center, VAlign::Center)
        .tabular();
    let b1_text = "100 Hz Direct2D";
    let b1_tw = st.factories.measure_text(b1_text, 160.0, badge_style).0;
    let badge1_w = (b1_tw + 22.0).ceil();

    let b2_text = "DPAPI Encrypted";
    let b2_style =
        TextStyle::new(FontKind::Ui, 11.0, TEXT_PRIMARY).align(HAlign::Left, VAlign::Center);
    let b2_tw = st.factories.measure_text(b2_text, 180.0, b2_style).0;
    let badge2_w = (11.0 + 12.0 + 6.0 + b2_tw + 11.0).ceil();

    let badge2_x = cx + cw - 16.0 - badge2_w;
    let badge1_x = badge2_x - 8.0 - badge1_w;
    let badge_y = *y + (bento_h - 26.0) * 0.5;

    let badge1_rect = RectF::new(badge1_x, badge_y, badge1_w, 26.0);
    st.surface.fill_rounded_rect(badge1_rect, 13.0, SURFACE_HI);
    st.surface
        .draw_rounded_rect(badge1_rect, 13.0, HAIRLINE, 1.0, None);
    st.surface
        .draw_text(&st.factories, b1_text, badge1_rect, badge_style);

    let badge2_rect = RectF::new(badge2_x, badge_y, badge2_w, 26.0);
    st.surface.fill_rounded_rect(badge2_rect, 13.0, SURFACE_HI);
    st.surface
        .draw_rounded_rect(badge2_rect, 13.0, HAIRLINE, 1.0, None);
    st.surface.draw_svg_icon(
        &st.factories,
        "lucide:shield",
        (badge2_x + 11.0, badge_y + 7.0),
        12.0,
        SIGNAL_AMBER,
        1.6,
    );
    st.surface.draw_text(
        &st.factories,
        b2_text,
        RectF::new(badge2_x + 29.0, badge_y, b2_tw + 2.0, 26.0),
        b2_style,
    );

    let text_x = sprite_x + sprite_size + 16.0;
    let text_w = (badge1_x - 14.0 - text_x).max(100.0);
    st.surface.draw_text(
        &st.factories,
        "Pilot Visor & Notch Preview",
        RectF::new(text_x, *y + 13.0, text_w, 19.0),
        TextStyle::new(FontKind::Ui, 13.5, TEXT_PRIMARY)
            .semibold()
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );
    st.surface.draw_text(
        &st.factories,
        "Monochrome Graphite with Aviation Amber signal",
        RectF::new(text_x, *y + 33.0, text_w, 18.0),
        TextStyle::new(FontKind::Ui, 12.0, TEXT_SECONDARY)
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );
    *y += bento_h + 12.0;
}

pub(super) fn draw_welcome_card(
    st: &mut SettingsState,
    s: &Strings,
    water_reminders: bool,
    update_check: bool,
    cx: f32,
    cw: f32,
    y: &mut f32,
) {
    let card_y = *y;
    let header_h = 126.0_f32;
    let r0 = switch_row_height(st, cw, Some(s.welcome_water_hint));
    let r1 = switch_row_height(st, cw, Some(s.welcome_updates_hint));
    let r2 = ROW_SINGLE_H;
    let card_h = draw_card_frame(st, cx, card_y, cw, &[header_h, r0, r1, r2], 0.0, false);

    st.surface.draw_text(
        &st.factories,
        s.welcome_title,
        RectF::new(cx + 18.0, card_y + 16.0, cw - 36.0, 24.0),
        TextStyle::new(FontKind::Display, 18.0, TEXT_PRIMARY).align(HAlign::Left, VAlign::Center),
    );
    for (ti, tip) in [
        s.welcome_tip1,
        s.welcome_tip2,
        s.welcome_tip3,
        s.welcome_tip4,
    ]
    .iter()
    .enumerate()
    {
        st.surface.draw_text(
            &st.factories,
            tip,
            RectF::new(
                cx + 18.0,
                card_y + 46.0 + (ti as f32) * 20.0,
                cw - 36.0,
                18.0,
            ),
            TextStyle::new(FontKind::Ui, 12.5, TEXT_HINT)
                .align(HAlign::Left, VAlign::Center)
                .ellipsis(),
        );
    }
    let mut ry = card_y + 6.0 + header_h;
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, ry, cw - 36.0, r0),
        s.welcome_water,
        Some(s.welcome_water_hint),
        water_reminders,
        SettingAction::ToggleWaterReminders,
    );
    ry += r0;
    draw_switch_row(
        st,
        RectF::new(cx + 18.0, ry, cw - 36.0, r1),
        s.settings_update_check,
        Some(s.welcome_updates_hint),
        update_check,
        SettingAction::ToggleUpdateCheck,
    );
    ry += r1;
    draw_pill_row(
        st,
        RectF::new(cx + 18.0, ry, cw - 36.0, r2),
        s.welcome_google,
        s.welcome_done,
        SettingAction::WelcomeDone,
    );
    *y += card_h + 12.0;
}
