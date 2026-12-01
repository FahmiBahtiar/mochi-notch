use chrono::Local;

use mochi_winrt::mochi_prayer::port::{PrayerMethod, format_hm};

use crate::d2d::{D2dFactories, D2dSurface, FontKind, HAlign, VAlign};
use crate::features::widgets::place_picker::{PlacePickerTargets, draw_place_picker};
use crate::render::{HitMap, RectF};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{Color, HOVER_FILL, TEXT_PRIMARY, TEXT_SECONDARY};

use super::horizon::draw_prayer_hero;

const PRAY_PICKER_TARGETS: PlacePickerTargets = PlacePickerTargets {
    search_input: HoverTarget::PraySearchInput,
    search_btn: HoverTarget::PraySearchBtn,
    locate_btn: HoverTarget::PrayLocateBtn,
    close_btn: HoverTarget::PrayClosePicker,
    pick_place: HoverTarget::PrayPickPlace,
};

#[expect(clippy::too_many_arguments, reason = "renders prayer times page")]
pub(crate) fn draw_pray_page(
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
    let wx = px + 16.0;
    let wy = py + 4.0;
    let ww = pw - 32.0;
    let wh = (ph - 12.0).max(110.0);
    let s = app.lang.strings();

    let emerald = Color::argb(0xFF, 0x34, 0xD3, 0x99);
    let gold = Color::argb(0xFF, 0xFB, 0xBF, 0x24);
    let sunset = Color::argb(0xFF, 0xFB, 0x92, 0x3C);
    let dusk_violet = Color::argb(0xFF, 0xA7, 0x8B, 0xFA);

    if app.pray_picker_open {
        draw_place_picker(
            app,
            factories,
            surf,
            hits,
            wx,
            wy,
            ww,
            wh,
            emerald,
            &app.pray_search_input,
            app.pray_search_focused,
            &app.pray_places,
            true,
            &PRAY_PICKER_TARGETS,
            interactive,
        );
        return;
    }

    if app.pray_schedule.is_none() {
        app.recompute_prayer_schedule();
    }
    let Some(sched) = app.pray_schedule.clone() else {
        return;
    };
    let now = Local::now().naive_local();
    let (_, _, place_name) = app.pray_coords_and_place();
    let method = PrayerMethod::from_str_lossy(&app.store.data.settings.pray_method);

    let hero_w = 312.0_f32;
    draw_prayer_hero(
        app,
        factories,
        surf,
        hits,
        &sched,
        now,
        &place_name,
        wx,
        wy,
        hero_w,
        wh,
        emerald,
        gold,
        sunset,
        dusk_violet,
        interactive,
    );

    let rx = wx + hero_w + 12.0;
    let rw = (ww - hero_w - 12.0).max(260.0);

    let hijri_w = factories
        .measure_text(&sched.hijri, FontKind::Ui, 11.0, true, false, 180.0, false)
        .0
        .min(180.0);
    surf.draw_text(
        factories,
        &sched.hijri,
        rx + 2.0,
        wy + 2.0,
        hijri_w + 4.0,
        20.0,
        FontKind::Ui,
        11.0,
        true,
        TEXT_PRIMARY.with_alpha(0.92),
        HAlign::Left,
        VAlign::Center,
        false,
        false,
        true,
        false,
    );

    let meth_lbl = method.label();
    let meth_w = (factories
        .measure_text(meth_lbl, FontKind::Ui, 10.0, true, false, 100.0, false)
        .0
        + 14.0)
        .max(56.0);
    let meth_x = rx + hijri_w + 10.0;
    let meth_hov = app.hover == HoverTarget::PrayMethodCycle;
    surf.fill_rounded_rect(
        meth_x,
        wy + 3.0,
        meth_w,
        18.0,
        9.0,
        9.0,
        if meth_hov {
            HOVER_FILL
        } else {
            Color::argb(0x14, 0xFF, 0xFF, 0xFF)
        },
    );
    surf.draw_text(
        factories,
        meth_lbl,
        meth_x,
        wy + 3.0,
        meth_w,
        18.0,
        FontKind::Ui,
        10.0,
        true,
        TEXT_SECONDARY.lerp(TEXT_PRIMARY, if meth_hov { 1.0 } else { 0.2 }),
        HAlign::Center,
        VAlign::Center,
        false,
        false,
        false,
        false,
    );
    if interactive {
        hits.push(
            RectF {
                x: meth_x,
                y: wy + 3.0,
                w: meth_w,
                h: 18.0,
            },
            HoverTarget::PrayMethodCycle,
        );
    }

    let syuruq_s = format!("Syuruq {}", format_hm(sched.sunrise));
    surf.draw_text(
        factories,
        &syuruq_s,
        rx + rw - 100.0,
        wy + 2.0,
        98.0,
        20.0,
        FontKind::Ui,
        10.5,
        false,
        TEXT_SECONDARY,
        HAlign::Right,
        VAlign::Center,
        true,
        false,
        false,
        false,
    );

    let pills_y = wy + 26.0;
    let pills_h = (wh - 26.0).max(80.0);
    let gap = 6.0_f32;
    let pill_w = ((rw - 4.0 * gap) / 5.0).max(52.0);
    let all_passed_today = sched.next_time.date() > sched.date;

    for (i, entry) in sched.prayers.iter().enumerate() {
        let px_i = rx + (i as f32) * (pill_w + gap);
        let is_next = i == sched.next_idx;
        let is_past = !is_next && (all_passed_today || entry.time <= now);
        let muted = app.is_prayer_muted(&entry.name);
        let card_op = if is_past { 0.48 } else { 1.0 };

        if is_next {
            surf.fill_rounded_rect_radial_glow(
                px_i,
                pills_y,
                pill_w,
                pills_h,
                14.0,
                px_i + pill_w * 0.5,
                pills_y + 10.0,
                pill_w * 0.85,
                pills_h * 0.75,
                gold.with_alpha(0.24),
                Color::argb(0, 0, 0, 0),
            );
            surf.fill_rounded_rect(
                px_i,
                pills_y,
                pill_w,
                pills_h,
                14.0,
                14.0,
                emerald.with_alpha(0.14),
            );
            surf.draw_rounded_rect(
                px_i,
                pills_y,
                pill_w,
                pills_h,
                14.0,
                14.0,
                gold.lerp(emerald, 0.4).with_alpha(0.60),
                1.2,
                None,
            );
        } else {
            surf.fill_rounded_rect(
                px_i,
                pills_y,
                pill_w,
                pills_h,
                14.0,
                14.0,
                Color::argb(0x0E, 0xFF, 0xFF, 0xFF).with_alpha(card_op),
            );
            surf.draw_rounded_rect(
                px_i,
                pills_y,
                pill_w,
                pills_h,
                14.0,
                14.0,
                Color::argb(0x1A, 0xFF, 0xFF, 0xFF).with_alpha(card_op),
                1.0,
                None,
            );
        }

        surf.draw_text(
            factories,
            &entry.name,
            px_i + 4.0,
            pills_y + 10.0,
            pill_w - 8.0,
            16.0,
            FontKind::Ui,
            10.5,
            is_next,
            if is_next {
                gold.lerp(TEXT_PRIMARY, 0.35)
            } else {
                TEXT_SECONDARY.with_alpha(card_op)
            },
            HAlign::Center,
            VAlign::Center,
            false,
            false,
            true,
            false,
        );

        let hm = format_hm(entry.time);
        surf.draw_text(
            factories,
            &hm,
            px_i + 4.0,
            pills_y + (pills_h - 22.0) * 0.5,
            pill_w - 8.0,
            22.0,
            FontKind::Ui,
            if is_next { 14.5 } else { 13.0 },
            true,
            TEXT_PRIMARY.with_alpha(card_op),
            HAlign::Center,
            VAlign::Center,
            true,
            false,
            false,
            false,
        );

        let bell_y = pills_y + pills_h - 24.0;
        let bell_hov = app.hover == HoverTarget::PrayMuteToggle(i);
        if bell_hov {
            surf.fill_rounded_rect(
                px_i + (pill_w - 28.0) * 0.5,
                bell_y,
                28.0,
                18.0,
                9.0,
                9.0,
                HOVER_FILL,
            );
        }
        if is_next && !bell_hov && !muted {
            surf.draw_text(
                factories,
                s.pray_next,
                px_i + 4.0,
                bell_y,
                pill_w - 8.0,
                18.0,
                FontKind::Ui,
                9.5,
                true,
                emerald.lerp(TEXT_PRIMARY, 0.25),
                HAlign::Center,
                VAlign::Center,
                false,
                false,
                false,
                false,
            );
        } else if is_past && !bell_hov && !muted {
            surf.draw_text(
                factories,
                s.pray_done,
                px_i + 4.0,
                bell_y,
                pill_w - 8.0,
                18.0,
                FontKind::Ui,
                9.5,
                false,
                TEXT_SECONDARY.with_alpha(0.7),
                HAlign::Center,
                VAlign::Center,
                false,
                false,
                false,
                false,
            );
        } else {
            surf.draw_text(
                factories,
                if muted { "\u{E7ED}" } else { "\u{EA8F}" },
                px_i + (pill_w - 16.0) * 0.5,
                bell_y,
                16.0,
                18.0,
                FontKind::Icon,
                10.0,
                false,
                if muted {
                    TEXT_SECONDARY.with_alpha(0.55)
                } else if is_next {
                    emerald
                } else {
                    TEXT_SECONDARY
                },
                HAlign::Center,
                VAlign::Center,
                false,
                false,
                false,
                false,
            );
        }
        if interactive {
            hits.push(
                RectF {
                    x: px_i + 6.0,
                    y: bell_y - 2.0,
                    w: pill_w - 12.0,
                    h: 22.0,
                },
                HoverTarget::PrayMuteToggle(i),
            );
        }
    }
}
