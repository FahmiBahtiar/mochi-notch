use chrono::Local;

use mochi_winrt::mochi_prayer::port::{PrayerMethod, format_countdown, format_hm};

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::features::widgets::place_picker::{
    PlacePickerState, PlacePickerTargets, draw_place_picker,
};
use crate::render::{RectF, RenderCtx};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{
    HAIRLINE, HOVER_FILL, SIGNAL_AMBER, SIGNAL_SOFT, SURFACE_HI, SURFACE_STEP, TEXT_HINT,
    TEXT_PRIMARY, TEXT_SECONDARY,
};

use super::horizon::draw_prayer_horizon;

const PRAY_PICKER_TARGETS: PlacePickerTargets = PlacePickerTargets {
    search_input: HoverTarget::PraySearchInput,
    search_btn: HoverTarget::PraySearchBtn,
    locate_btn: HoverTarget::PrayLocateBtn,
    close_btn: HoverTarget::PrayClosePicker,
    pick_place: HoverTarget::PrayPickPlace,
};

pub(crate) fn draw_pray_page(app: &mut NotchApp, ctx: &mut RenderCtx<'_>, rect: RectF) {
    let wx = rect.x + 20.0;
    let wy = rect.y + 2.0;
    let ww = rect.w - 40.0;
    let wh = (rect.h - 8.0).max(110.0);
    let s = app.lang.strings();

    if app.pray_picker_open {
        draw_place_picker(
            app,
            ctx,
            RectF::new(wx, wy, ww, wh),
            PlacePickerState {
                search_input: &app.pray_search_input,
                search_focused: app.pray_search_focused,
                places: &app.pray_places,
                show_close: true,
                targets: &PRAY_PICKER_TARGETS,
            },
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

    // Top Controls Row: City Pill + Method Pill (left), Alert + Pre-Alert Pills (right)
    let city_w = (22.0
        + ctx
            .factories
            .measure_text(
                &place_name,
                150.0,
                TextStyle::measure(FontKind::Ui, 11.0).semibold(),
            )
            .0
        + 12.0)
        .min(184.0);
    let city_hov = app.hover == HoverTarget::PrayCityBtn;
    let city_rect = RectF::new(wx, wy, city_w, 22.0);
    ctx.surf.fill_rounded_rect(
        city_rect,
        11.0,
        if city_hov { SURFACE_HI } else { SURFACE_STEP },
    );
    ctx.surf
        .draw_rounded_rect(city_rect, 11.0, HAIRLINE, 1.0, None);
    ctx.surf.draw_svg_icon(
        ctx.factories,
        "lucide:map-pin",
        (wx + 7.0, wy + 5.5),
        11.0,
        SIGNAL_AMBER,
        1.6,
    );
    ctx.surf.draw_text(
        ctx.factories,
        &place_name,
        RectF::new(wx + 21.0, wy, (city_w - 28.0).max(20.0), 22.0),
        TextStyle::new(FontKind::Ui, 11.0, TEXT_PRIMARY)
            .semibold()
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );
    if ctx.interactive {
        ctx.hits.push(city_rect, HoverTarget::PrayCityBtn);
    }

    let meth_lbl = method.label();
    let meth_w = (ctx
        .factories
        .measure_text(
            meth_lbl,
            100.0,
            TextStyle::measure(FontKind::Ui, 10.5).semibold(),
        )
        .0
        + 16.0)
        .max(56.0);
    let meth_x = wx + city_w + 6.0;
    let meth_hov = app.hover == HoverTarget::PrayMethodCycle;
    let meth_rect = RectF::new(meth_x, wy, meth_w, 22.0);
    ctx.surf.fill_rounded_rect(
        meth_rect,
        11.0,
        if meth_hov { SURFACE_HI } else { SURFACE_STEP },
    );
    ctx.surf
        .draw_rounded_rect(meth_rect, 11.0, HAIRLINE, 1.0, None);
    ctx.surf.draw_text(
        ctx.factories,
        meth_lbl,
        meth_rect,
        TextStyle::new(
            FontKind::Ui,
            10.5,
            if meth_hov {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            },
        )
        .semibold()
        .align(HAlign::Center, VAlign::Center),
    );
    if ctx.interactive {
        ctx.hits.push(meth_rect, HoverTarget::PrayMethodCycle);
    }

    let alerts_on = app.store.data.settings.pray_alerts_enabled;
    let pre_mins = app.store.data.settings.pray_pre_alert_minutes;
    let pre_lbl = format!("{pre_mins}m");
    let pre_w = 36.0_f32;
    let pre_x = wx + ww - pre_w;
    let pre_hov = app.hover == HoverTarget::PrayPreAlertToggle;
    let pre_rect = RectF::new(pre_x, wy, pre_w, 22.0);
    ctx.surf.fill_rounded_rect(
        pre_rect,
        11.0,
        if pre_hov {
            HOVER_FILL
        } else if alerts_on && pre_mins > 0 {
            SIGNAL_SOFT
        } else {
            SURFACE_STEP
        },
    );
    ctx.surf.draw_text(
        ctx.factories,
        &pre_lbl,
        pre_rect,
        TextStyle::new(
            FontKind::Num,
            11.0,
            if alerts_on && pre_mins > 0 {
                SIGNAL_AMBER
            } else {
                TEXT_SECONDARY
            },
        )
        .semibold()
        .align(HAlign::Center, VAlign::Center)
        .tabular(),
    );
    if ctx.interactive {
        ctx.hits.push(pre_rect, HoverTarget::PrayPreAlertToggle);
    }

    let alert_lbl = if alerts_on {
        s.pray_alert_on
    } else {
        s.pray_alert_off
    };
    let alert_w = (22.0
        + ctx
            .factories
            .measure_text(
                alert_lbl,
                64.0,
                TextStyle::measure(FontKind::Ui, 10.5).semibold(),
            )
            .0
        + 10.0)
        .max(52.0);
    let alert_x = pre_x - 6.0 - alert_w;
    let alert_hov = app.hover == HoverTarget::PrayAlertToggle;
    let alert_rect = RectF::new(alert_x, wy, alert_w, 22.0);
    ctx.surf.fill_rounded_rect(
        alert_rect,
        11.0,
        if alert_hov {
            HOVER_FILL
        } else if alerts_on {
            SIGNAL_SOFT
        } else {
            SURFACE_STEP
        },
    );
    ctx.surf.draw_svg_icon(
        ctx.factories,
        if alerts_on {
            "lucide:bell"
        } else {
            "lucide:bell-off"
        },
        (alert_x + 7.0, wy + 5.5),
        11.0,
        if alerts_on {
            SIGNAL_AMBER
        } else {
            TEXT_SECONDARY
        },
        1.6,
    );
    ctx.surf.draw_text(
        ctx.factories,
        alert_lbl,
        RectF::new(alert_x + 21.0, wy, (alert_w - 27.0).max(16.0), 22.0),
        TextStyle::new(
            FontKind::Ui,
            10.5,
            if alerts_on {
                SIGNAL_AMBER
            } else {
                TEXT_SECONDARY
            },
        )
        .semibold()
        .align(HAlign::Left, VAlign::Center),
    );
    if ctx.interactive {
        ctx.hits.push(alert_rect, HoverTarget::PrayAlertToggle);
    }

    // Full-Width Panoramic Celestial Horizon Arc
    let arc_top = wy + 26.0;
    let arc_h = (wh - 66.0).max(72.0);
    draw_prayer_horizon(app, ctx, &sched, now, RectF::new(wx, arc_top, ww, arc_h));

    // Bottom Telemetry Strip
    let strip_y = wy + wh - 36.0;
    ctx.surf.fill_rect(wx, strip_y, ww, 1.0, HAIRLINE);
    let next_entry = &sched.prayers[sched.next_idx];
    let next_hm = format_hm(sched.next_time);
    let countdown = format_countdown(now, sched.next_time);
    let hm_w = ctx
        .factories
        .measure_text(
            &next_hm,
            120.0,
            TextStyle::measure(FontKind::Num, 26.0).semibold().tabular(),
        )
        .0;
    ctx.surf.draw_text(
        ctx.factories,
        &next_hm,
        RectF::new(wx, strip_y + 4.0, hm_w + 4.0, 32.0),
        TextStyle::new(FontKind::Num, 26.0, TEXT_PRIMARY)
            .semibold()
            .align(HAlign::Left, VAlign::Center)
            .tabular(),
    );
    let name_x = wx + hm_w + 10.0;
    let name_w = ctx
        .factories
        .measure_text(
            &next_entry.name,
            120.0,
            TextStyle::measure(FontKind::Ui, 13.0).semibold(),
        )
        .0;
    ctx.surf.draw_text(
        ctx.factories,
        &next_entry.name,
        RectF::new(name_x, strip_y + 6.0, name_w + 4.0, 28.0),
        TextStyle::new(FontKind::Ui, 13.0, SIGNAL_AMBER)
            .semibold()
            .align(HAlign::Left, VAlign::Center),
    );
    let cd_str = format!("-{countdown}");
    let cd_w = (ctx
        .factories
        .measure_text(
            &cd_str,
            96.0,
            TextStyle::measure(FontKind::Num, 11.0).semibold().tabular(),
        )
        .0
        + 16.0)
        .max(68.0);
    let cd_x = name_x + name_w + 12.0;
    let cd_y = strip_y + 9.0;
    let cd_rect = RectF::new(cd_x, cd_y, cd_w, 22.0);
    ctx.surf.fill_rounded_rect(cd_rect, 11.0, SIGNAL_SOFT);
    ctx.surf.draw_text(
        ctx.factories,
        &cd_str,
        cd_rect,
        TextStyle::new(FontKind::Num, 11.0, SIGNAL_AMBER)
            .semibold()
            .align(HAlign::Center, VAlign::Center)
            .tabular(),
    );

    let syuruq_s = format!("Syuruq {}", format_hm(sched.sunrise));
    let sy_w = ctx
        .factories
        .measure_text(
            &syuruq_s,
            120.0,
            TextStyle::measure(FontKind::Num, 11.5).tabular(),
        )
        .0;
    ctx.surf.draw_text(
        ctx.factories,
        &syuruq_s,
        RectF::new(wx + ww - sy_w - 2.0, strip_y + 6.0, sy_w + 2.0, 28.0),
        TextStyle::new(FontKind::Num, 11.5, TEXT_HINT)
            .align(HAlign::Right, VAlign::Center)
            .tabular(),
    );
    let hijri_x = cd_x + cd_w + 12.0;
    let hijri_w = (wx + ww - sy_w - 14.0 - hijri_x).max(40.0);
    ctx.surf.draw_text(
        ctx.factories,
        &sched.hijri,
        RectF::new(hijri_x, strip_y + 6.0, hijri_w, 28.0),
        TextStyle::new(FontKind::Ui, 11.5, TEXT_SECONDARY)
            .align(HAlign::Right, VAlign::Center)
            .ellipsis(),
    );
}
