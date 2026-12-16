use std::fmt::Write as _;

use mochi_winrt::strings::{fmt1, fmt2};

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::features::widgets::place_picker::{
    PlacePickerState, PlacePickerTargets, draw_place_picker,
};
use crate::render::{RectF, RenderCtx};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{
    Color, HAIRLINE, SIGNAL_AMBER, SIGNAL_SOFT, SURFACE_HI, SURFACE_STEP, TEXT_HINT, TEXT_PRIMARY,
    TEXT_SECONDARY,
};

use super::scene::draw_weather_scene;

const WEATHER_PICKER_TARGETS: PlacePickerTargets = PlacePickerTargets {
    search_input: HoverTarget::WeatherSearchInput,
    search_btn: HoverTarget::WeatherSearchBtn,
    locate_btn: HoverTarget::WeatherLocateBtn,
    close_btn: HoverTarget::WeatherClosePicker,
    pick_place: HoverTarget::WeatherPickPlace,
};

pub(crate) fn draw_weather_page(app: &mut NotchApp, ctx: &mut RenderCtx<'_>, rect: RectF) {
    let wx = rect.x + 20.0;
    let wy = rect.y + 4.0;
    let ww = rect.w - 40.0;
    let wh = (rect.h - 12.0).max(110.0);
    let s = app.lang.strings();

    if app.weather_report.is_none() || app.weather_picker_open {
        draw_place_picker(
            app,
            ctx,
            RectF::new(wx, wy, ww, wh),
            PlacePickerState {
                search_input: &app.weather_search_input,
                search_focused: app.weather_search_focused,
                places: &app.weather_places,
                show_close: app.weather_report.is_some(),
                targets: &WEATHER_PICKER_TARGETS,
            },
        );
        return;
    }

    let Some(rep) = app.weather_report.clone() else {
        return;
    };

    // Left Column: City Pill + Hero Temp & Lucide Icon + Wind/Humidity Telemetry
    let left_w = 204.0_f32;
    let city_name = app
        .store
        .data
        .settings
        .weather_place
        .as_deref()
        .unwrap_or("Local");
    let city_w = (22.0
        + ctx
            .factories
            .measure_text(
                city_name,
                140.0,
                TextStyle::measure(FontKind::Ui, 11.5).semibold(),
            )
            .0
        + 22.0)
        .min(left_w);
    let city_hovered = app.hover == HoverTarget::WeatherCityBtn;
    let city_rect = RectF::new(wx, wy + 2.0, city_w, 22.0);
    ctx.surf.fill_rounded_rect(
        city_rect,
        11.0,
        if city_hovered {
            SURFACE_HI
        } else {
            SURFACE_STEP
        },
    );
    ctx.surf
        .draw_rounded_rect(city_rect, 11.0, HAIRLINE, 1.0, None);
    ctx.surf.draw_svg_icon(
        ctx.factories,
        "lucide:map-pin",
        (wx + 7.0, wy + 7.5),
        11.0,
        SIGNAL_AMBER,
        1.6,
    );
    ctx.surf.draw_text(
        ctx.factories,
        city_name,
        RectF::new(wx + 21.0, wy + 2.0, (city_w - 40.0).max(20.0), 22.0),
        TextStyle::new(FontKind::Ui, 11.5, TEXT_PRIMARY)
            .semibold()
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );
    ctx.surf.draw_svg_icon(
        ctx.factories,
        "lucide:search",
        (wx + city_w - 17.0, wy + 8.0),
        10.0,
        if city_hovered {
            TEXT_PRIMARY
        } else {
            TEXT_HINT
        },
        1.6,
    );
    if ctx.interactive {
        ctx.hits.push(city_rect, HoverTarget::WeatherCityBtn);
    }

    let temp_y = wy + 34.0;
    let temp_w = ctx
        .factories
        .measure_text(
            &rep.temperature_text,
            120.0,
            TextStyle::measure(FontKind::Num, 44.0).semibold().tabular(),
        )
        .0;
    ctx.surf.draw_text(
        ctx.factories,
        &rep.temperature_text,
        RectF::new(wx, temp_y, temp_w + 6.0, 48.0),
        TextStyle::new(FontKind::Num, 44.0, TEXT_PRIMARY)
            .semibold()
            .align(HAlign::Left, VAlign::Center)
            .tabular(),
    );
    draw_weather_scene(
        ctx.factories,
        ctx.surf,
        &rep.icon,
        rep.is_day,
        (wx + temp_w + 14.0, temp_y + 8.0),
        32.0,
    );

    let desc_line = if let Some(fl) = rep.feels_like {
        format!(
            "{}, {}",
            rep.description,
            fmt1(s.weather_feels, &(fl.round() as i64).to_string())
        )
    } else {
        rep.description.clone()
    };
    ctx.surf.draw_text(
        ctx.factories,
        &desc_line,
        RectF::new(wx, wy + 92.0, left_w, 18.0),
        TextStyle::new(FontKind::Ui, 12.0, TEXT_SECONDARY)
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );

    let mut meta_x = wx;
    let meta_y = wy + 118.0;
    if let Some(w) = rep.wind_kmh {
        let w_str = fmt1(s.weather_wind, &(w.round() as i64).to_string());
        ctx.surf.draw_svg_icon(
            ctx.factories,
            "lucide:wind",
            (meta_x, meta_y + 3.0),
            12.0,
            TEXT_HINT,
            1.6,
        );
        let ww_txt = ctx
            .factories
            .measure_text(
                &w_str,
                90.0,
                TextStyle::measure(FontKind::Num, 11.5).tabular(),
            )
            .0;
        ctx.surf.draw_text(
            ctx.factories,
            &w_str,
            RectF::new(meta_x + 16.0, meta_y, ww_txt + 4.0, 18.0),
            TextStyle::new(FontKind::Num, 11.5, TEXT_HINT)
                .align(HAlign::Left, VAlign::Center)
                .tabular(),
        );
        meta_x += 16.0 + ww_txt + 14.0;
    }
    if let Some(hum) = rep.humidity {
        let h_str = format!("{hum}%");
        ctx.surf.draw_svg_icon(
            ctx.factories,
            "lucide:droplets",
            (meta_x, meta_y + 3.0),
            12.0,
            TEXT_HINT,
            1.6,
        );
        ctx.surf.draw_text(
            ctx.factories,
            &h_str,
            RectF::new(meta_x + 16.0, meta_y, 48.0, 18.0),
            TextStyle::new(FontKind::Num, 11.5, TEXT_HINT)
                .align(HAlign::Left, VAlign::Center)
                .tabular(),
        );
    }

    // Vertical Hairline Divider
    let div_x = wx + left_w + 12.0;
    ctx.surf
        .fill_rect(div_x, wy + 6.0, 1.0, (wh - 12.0).max(20.0), HAIRLINE);

    // Right Column: Atmospheric Spline + Rain Pill Bars
    let cx = div_x + 18.0;
    let cw = (wx + ww - cx).max(240.0);

    ctx.surf.draw_text(
        ctx.factories,
        s.weather_hourly,
        RectF::new(cx, wy + 2.0, 200.0, 18.0),
        TextStyle::new(FontKind::Ui, 11.5, TEXT_SECONDARY)
            .align(HAlign::Left, VAlign::Center)
            .ellipsis(),
    );

    let peak_rain = rep
        .hourly
        .iter()
        .max_by_key(|h| h.rain_chance)
        .filter(|h| h.rain_chance >= 25);
    let (rain_lbl, rain_col) = if let Some(pk) = peak_rain {
        (
            fmt2(s.weather_rain_peak, &pk.rain_chance.to_string(), &pk.label),
            SIGNAL_AMBER,
        )
    } else {
        (s.weather_dry.to_string(), TEXT_HINT)
    };
    ctx.surf.draw_text(
        ctx.factories,
        &rain_lbl,
        RectF::new(cx + cw - 190.0, wy + 2.0, 190.0, 18.0),
        TextStyle::new(FontKind::Ui, 11.5, rain_col)
            .with_semibold(peak_rain.is_some())
            .align(HAlign::Right, VAlign::Center)
            .tabular()
            .ellipsis(),
    );

    let mut pts_data: [(&str, f64, i64); 6] = [("", 0.0, 0); 6];
    let n = if rep.hourly.len() >= 2 {
        let count = rep.hourly.len().min(6);
        for (i, h) in rep.hourly.iter().take(count).enumerate() {
            pts_data[i] = (h.label.as_str(), h.temp, h.rain_chance);
        }
        count
    } else {
        let base = rep.temperature;
        pts_data = [
            (s.weather_now, base, rep.rain_chance),
            ("15:00", base + 1.5, rep.rain_chance),
            ("18:00", base - 0.5, (rep.rain_chance + 20).min(90)),
            ("21:00", base - 2.5, rep.rain_chance),
            ("00:00", base - 3.5, 10),
            ("03:00", base - 4.0, 10),
        ];
        6
    };

    let pts_slice = &pts_data[..n];
    let min_t = pts_slice.iter().map(|x| x.1).fold(f64::INFINITY, f64::min);
    let max_t = pts_slice
        .iter()
        .map(|x| x.1)
        .fold(f64::NEG_INFINITY, f64::max);
    let span = (max_t - min_t).max(3.0);

    let plot_x = cx + 24.0;
    let plot_w = (cw - 48.0).max(120.0);
    let plot_top = wy + 40.0;
    let plot_bot = wy + 82.0;
    let baseline_y = wy + 92.0;

    let mut curve_pts = [(0.0_f32, 0.0_f32); 6];
    for (i, (_, temp, _)) in pts_slice.iter().enumerate() {
        let frac_x = if n > 1 {
            (i as f32) / ((n - 1) as f32)
        } else {
            0.5
        };
        let norm_y = ((*temp - min_t) / span).clamp(0.0, 1.0) as f32;
        let px_i = plot_x + frac_x * plot_w;
        let py_i = plot_bot - norm_y * (plot_bot - plot_top);
        curve_pts[i] = (px_i, py_i);
    }

    ctx.surf.draw_smooth_curve_with_fill(
        ctx.factories,
        &curve_pts[..n],
        baseline_y,
        (SIGNAL_AMBER, 2.2),
        (SIGNAL_SOFT, Color::argb(0, 0, 0, 0)),
    );

    let col_w = (cw / (n as f32)).max(40.0);
    let mut lbl_buf = String::with_capacity(16);
    for (i, (&(px_i, py_i), &(lbl, temp, rain))) in
        curve_pts[..n].iter().zip(pts_slice.iter()).enumerate()
    {
        if i == 0 {
            ctx.surf.fill_ellipse(px_i, py_i, 3.5, 3.5, TEXT_PRIMARY);
        } else {
            ctx.surf.fill_ellipse(px_i, py_i, 2.5, 2.5, SIGNAL_AMBER);
        }
        lbl_buf.clear();
        let _ = write!(lbl_buf, "{}°", temp.round() as i64);
        ctx.surf.draw_text(
            ctx.factories,
            &lbl_buf,
            RectF::new(px_i - 20.0, py_i - 18.0, 40.0, 14.0),
            TextStyle::new(
                FontKind::Num,
                11.0,
                if i == 0 { TEXT_PRIMARY } else { TEXT_SECONDARY },
            )
            .with_semibold(i == 0)
            .align(HAlign::Center, VAlign::Center)
            .tabular(),
        );

        // Rain Pill Bar + Time/Rain Label
        let cell_x = cx + (i as f32) * col_w + 4.0;
        let cell_w = (col_w - 8.0).max(24.0);
        let bar_h = (4.0 + (rain.clamp(0, 100) as f32 / 100.0) * 10.0).clamp(4.0, 14.0);
        let bar_y = wy + 114.0 - bar_h;
        let bar_col = if rain >= 25 { SIGNAL_AMBER } else { SURFACE_HI };
        ctx.surf.fill_rounded_rect(
            RectF::new(cell_x, bar_y, cell_w, bar_h),
            bar_h * 0.5,
            bar_col,
        );

        lbl_buf.clear();
        let _ = write!(lbl_buf, "{lbl} {rain}%");
        ctx.surf.draw_text(
            ctx.factories,
            &lbl_buf,
            RectF::new(cell_x - 4.0, wy + 118.0, cell_w + 8.0, 14.0),
            TextStyle::new(
                FontKind::Ui,
                10.0,
                if rain >= 25 { SIGNAL_AMBER } else { TEXT_HINT },
            )
            .with_semibold(rain >= 25)
            .align(HAlign::Center, VAlign::Center)
            .tabular()
            .ellipsis(),
        );
    }
}
