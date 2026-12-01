use std::fmt::Write as _;

use mochi_winrt::strings::{fmt1, fmt2};

use crate::d2d::{D2dFactories, D2dSurface, FontKind, HAlign, VAlign};
use crate::features::widgets::place_picker::{PlacePickerTargets, draw_place_picker};
use crate::render::{HitMap, RectF};
use crate::state::{HoverTarget, NotchApp};
use crate::theme::{Color, HOVER_FILL, TEXT_PRIMARY, TEXT_SECONDARY, WATER_BRUSH};

pub(crate) use super::scene::draw_weather_sprite;
use super::scene::{draw_weather_scene, weather_palette};

const WEATHER_PICKER_TARGETS: PlacePickerTargets = PlacePickerTargets {
    search_input: HoverTarget::WeatherSearchInput,
    search_btn: HoverTarget::WeatherSearchBtn,
    locate_btn: HoverTarget::WeatherLocateBtn,
    close_btn: HoverTarget::WeatherClosePicker,
    pick_place: HoverTarget::WeatherPickPlace,
};

#[expect(
    clippy::too_many_arguments,
    reason = "renders Atmospheric Horizon weather page"
)]
pub(crate) fn draw_weather_page(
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

    if app.weather_report.is_none() || app.weather_picker_open {
        draw_place_picker(
            app,
            factories,
            surf,
            hits,
            wx,
            wy,
            ww,
            wh,
            app.accent,
            &app.weather_search_input,
            app.weather_search_focused,
            &app.weather_places,
            app.weather_report.is_some(),
            &WEATHER_PICKER_TARGETS,
            interactive,
        );
        return;
    }

    let Some(rep) = app.weather_report.clone() else {
        return;
    };
    let (glow_a, glow_b) = weather_palette(&rep.icon, rep.is_day);

    let hero_w = 296.0_f32;
    surf.fill_rounded_rect_radial_glow(
        wx,
        wy,
        hero_w,
        wh,
        16.0,
        wx + hero_w * 0.78,
        wy + wh * 0.28,
        hero_w * 0.65,
        wh * 0.95,
        glow_a.with_alpha(0.24),
        Color::argb(0, 0, 0, 0),
    );
    surf.fill_rounded_rect_radial_glow(
        wx,
        wy,
        hero_w,
        wh,
        16.0,
        wx + hero_w * 0.18,
        wy + wh * 0.85,
        hero_w * 0.55,
        wh * 0.75,
        glow_b.with_alpha(0.14),
        Color::argb(0, 0, 0, 0),
    );
    surf.fill_rounded_rect(
        wx,
        wy,
        hero_w,
        wh,
        16.0,
        16.0,
        Color::argb(0x10, 0xFF, 0xFF, 0xFF),
    );
    surf.draw_rounded_rect(
        wx,
        wy,
        hero_w,
        wh,
        16.0,
        16.0,
        glow_a.lerp(TEXT_PRIMARY, 0.25).with_alpha(0.28),
        1.0,
        None,
    );

    let city_name = app
        .store
        .data
        .settings
        .weather_place
        .as_deref()
        .unwrap_or("Local");
    let city_w = (22.0
        + factories
            .measure_text(city_name, FontKind::Ui, 12.0, true, false, 170.0, false)
            .0
        + 22.0)
        .min(200.0);
    let city_hovered = app.hover == HoverTarget::WeatherCityBtn;
    surf.fill_rounded_rect(
        wx + 12.0,
        wy + 10.0,
        city_w,
        22.0,
        11.0,
        11.0,
        if city_hovered {
            HOVER_FILL
        } else {
            Color::argb(0x18, 0x00, 0x00, 0x00)
        },
    );
    surf.draw_text(
        factories,
        "\u{E707}",
        wx + 18.0,
        wy + 10.0,
        12.0,
        22.0,
        FontKind::Icon,
        10.5,
        false,
        glow_a,
        HAlign::Center,
        VAlign::Center,
        false,
        false,
        false,
        false,
    );
    surf.draw_text(
        factories,
        city_name,
        wx + 32.0,
        wy + 10.0,
        (city_w - 42.0).max(20.0),
        22.0,
        FontKind::Ui,
        11.5,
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
        "\u{E721}",
        wx + 12.0 + city_w - 18.0,
        wy + 10.0,
        12.0,
        22.0,
        FontKind::Icon,
        9.5,
        false,
        if city_hovered {
            TEXT_PRIMARY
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
    if interactive {
        hits.push(
            RectF {
                x: wx + 12.0,
                y: wy + 10.0,
                w: city_w,
                h: 22.0,
            },
            HoverTarget::WeatherCityBtn,
        );
    }

    let hl = match (rep.high, rep.low) {
        (Some(h), Some(l)) => format!(
            "{} · H:{}° L:{}°",
            rep.description,
            h.round() as i64,
            l.round() as i64
        ),
        _ => rep.description.clone(),
    };
    surf.draw_text(
        factories,
        &hl,
        wx + 14.0,
        wy + 36.0,
        hero_w - 84.0,
        18.0,
        FontKind::Ui,
        11.5,
        false,
        TEXT_PRIMARY.with_alpha(0.82),
        HAlign::Left,
        VAlign::Center,
        false,
        false,
        true,
        false,
    );

    draw_weather_scene(
        factories,
        surf,
        &rep.icon,
        rep.is_day,
        app.weather_anim_phase as f32,
        wx + hero_w - 68.0,
        wy + 10.0,
        56.0,
    );

    surf.draw_text(
        factories,
        &rep.temperature_text,
        wx + 14.0,
        wy + wh - 52.0,
        104.0,
        44.0,
        FontKind::Display,
        36.0,
        true,
        TEXT_PRIMARY,
        HAlign::Left,
        VAlign::Center,
        true,
        false,
        false,
        false,
    );

    let mut chips: Vec<String> = Vec::new();
    if let Some(fl) = rep.feels_like {
        chips.push(fmt1(s.weather_feels, &(fl.round() as i64).to_string()));
    }
    if let Some(w) = rep.wind_kmh {
        chips.push(fmt1(s.weather_wind, &(w.round() as i64).to_string()));
    }
    if let Some(hum) = rep.humidity {
        chips.push(format!("{hum}%"));
    }
    let mut chip_x = wx + hero_w - 12.0;
    let chip_y = wy + wh - 32.0;
    for chip in chips.iter().rev().take(3) {
        let cw = (factories
            .measure_text(chip, FontKind::Ui, 10.5, false, true, 100.0, false)
            .0
            + 14.0)
            .max(36.0);
        chip_x -= cw;
        if chip_x < wx + 108.0 {
            break;
        }
        surf.fill_rounded_rect(
            chip_x,
            chip_y,
            cw,
            20.0,
            10.0,
            10.0,
            Color::argb(0x38, 0x00, 0x00, 0x00),
        );
        surf.draw_rounded_rect(
            chip_x,
            chip_y,
            cw,
            20.0,
            10.0,
            10.0,
            Color::argb(0x1A, 0xFF, 0xFF, 0xFF),
            1.0,
            None,
        );
        surf.draw_text(
            factories,
            chip,
            chip_x,
            chip_y,
            cw,
            20.0,
            FontKind::Ui,
            10.5,
            false,
            TEXT_PRIMARY.with_alpha(0.88),
            HAlign::Center,
            VAlign::Center,
            true,
            false,
            false,
            false,
        );
        chip_x -= 5.0;
    }

    let cx = wx + hero_w + 12.0;
    let cw = (ww - hero_w - 12.0).max(240.0);
    surf.fill_rounded_rect(
        cx,
        wy,
        cw,
        wh,
        16.0,
        16.0,
        Color::argb(0x0E, 0xFF, 0xFF, 0xFF),
    );
    surf.draw_rounded_rect(
        cx,
        wy,
        cw,
        wh,
        16.0,
        16.0,
        Color::argb(0x1A, 0xFF, 0xFF, 0xFF),
        1.0,
        None,
    );

    surf.draw_text(
        factories,
        s.weather_hourly,
        cx + 14.0,
        wy + 8.0,
        160.0,
        18.0,
        FontKind::Ui,
        11.0,
        true,
        TEXT_SECONDARY,
        HAlign::Left,
        VAlign::Center,
        false,
        false,
        true,
        false,
    );

    let peak_rain = rep
        .hourly
        .iter()
        .max_by_key(|h| h.rain_chance)
        .filter(|h| h.rain_chance >= 25);
    let (rain_lbl, rain_col) = if let Some(pk) = peak_rain {
        (
            fmt2(s.weather_rain_peak, &pk.rain_chance.to_string(), &pk.label),
            WATER_BRUSH,
        )
    } else {
        (s.weather_dry.to_string(), TEXT_SECONDARY)
    };
    surf.draw_text(
        factories,
        &rain_lbl,
        cx + cw - 190.0,
        wy + 8.0,
        176.0,
        18.0,
        FontKind::Ui,
        11.0,
        peak_rain.is_some(),
        rain_col,
        HAlign::Right,
        VAlign::Center,
        true,
        false,
        true,
        false,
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

    let plot_x = cx + 28.0;
    let plot_w = (cw - 56.0).max(120.0);
    let plot_top = wy + 42.0;
    let plot_bot = wy + 82.0;
    let baseline_y = wy + 90.0;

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

    surf.draw_smooth_curve_with_fill(
        factories,
        &curve_pts[..n],
        baseline_y,
        glow_a,
        2.2,
        glow_a.with_alpha(0.30),
        glow_b.with_alpha(0.0),
    );

    let mut lbl_buf = String::with_capacity(16);
    for (i, (&(px_i, py_i), &(lbl, temp, rain))) in
        curve_pts[..n].iter().zip(pts_slice.iter()).enumerate()
    {
        if i == 0 {
            surf.fill_ellipse(px_i, py_i, 5.5, 5.5, glow_a.with_alpha(0.35));
            surf.fill_ellipse(px_i, py_i, 3.5, 3.5, TEXT_PRIMARY);
        } else {
            surf.fill_ellipse(px_i, py_i, 3.0, 3.0, glow_a.lerp(glow_b, (i as f32) / 5.0));
        }
        lbl_buf.clear();
        let _ = write!(lbl_buf, "{}°", temp.round() as i64);
        surf.draw_text(
            factories,
            &lbl_buf,
            px_i - 20.0,
            py_i - 18.0,
            40.0,
            14.0,
            FontKind::Ui,
            11.0,
            i == 0,
            if i == 0 {
                TEXT_PRIMARY
            } else {
                TEXT_PRIMARY.with_alpha(0.85)
            },
            HAlign::Center,
            VAlign::Center,
            true,
            false,
            false,
            false,
        );

        surf.draw_text(
            factories,
            lbl,
            px_i - 24.0,
            wy + 93.0,
            48.0,
            14.0,
            FontKind::Ui,
            10.0,
            i == 0,
            if i == 0 { TEXT_PRIMARY } else { TEXT_SECONDARY },
            HAlign::Center,
            VAlign::Center,
            true,
            false,
            false,
            false,
        );

        let r_col = if rain >= 25 {
            WATER_BRUSH
        } else {
            TEXT_SECONDARY.with_alpha(0.65)
        };
        lbl_buf.clear();
        let _ = write!(lbl_buf, "{rain}%");
        surf.draw_text(
            factories,
            &lbl_buf,
            px_i - 20.0,
            wy + 108.0,
            40.0,
            13.0,
            FontKind::Ui,
            9.5,
            rain >= 25,
            r_col,
            HAlign::Center,
            VAlign::Center,
            true,
            false,
            false,
            false,
        );
    }
}
