use crate::d2d::{D2dFactories, D2dSurface};
use crate::theme::{Color, TEXT_PRIMARY, weather_runs};

pub(crate) fn draw_weather_sprite(surf: &mut D2dSurface, icon: &str, x: f32, y: f32, px: f32) {
    for (row, start, len) in weather_runs(icon) {
        surf.fill_rect(
            x + (start as f32) * px,
            y + (row as f32) * px,
            (len as f32) * px,
            px,
            TEXT_PRIMARY,
        );
    }
}

pub(super) fn weather_palette(icon: &str, is_day: bool) -> (Color, Color) {
    match icon {
        "Clear" | "MostlyClear" if is_day => (
            Color::argb(0xFF, 0xFB, 0xBF, 0x24),
            Color::argb(0xFF, 0xFB, 0x92, 0x3C),
        ),
        "Clear" | "MostlyClear" => (
            Color::argb(0xFF, 0x81, 0x8C, 0xF8),
            Color::argb(0xFF, 0x38, 0xBD, 0xF8),
        ),
        "PartlyCloudy" if is_day => (
            Color::argb(0xFF, 0xFB, 0xBF, 0x24),
            Color::argb(0xFF, 0x60, 0xA5, 0xFA),
        ),
        "PartlyCloudy" => (
            Color::argb(0xFF, 0x60, 0xA5, 0xFA),
            Color::argb(0xFF, 0x81, 0x8C, 0xF8),
        ),
        "Thunderstorm" => (
            Color::argb(0xFF, 0xA7, 0x8B, 0xFA),
            Color::argb(0xFF, 0x38, 0xBD, 0xF8),
        ),
        "Rain" | "HeavyRain" | "Drizzle" | "Showers" => (
            Color::argb(0xFF, 0x38, 0xBD, 0xF8),
            Color::argb(0xFF, 0x3B, 0x82, 0xF6),
        ),
        "Snow" => (
            Color::argb(0xFF, 0xBA, 0xE6, 0xFD),
            Color::argb(0xFF, 0x60, 0xA5, 0xFA),
        ),
        _ => (
            Color::argb(0xFF, 0x94, 0xA3, 0xB8),
            Color::argb(0xFF, 0x38, 0xBD, 0xF8),
        ),
    }
}

#[expect(clippy::too_many_arguments, reason = "renders animated weather scene")]
pub(super) fn draw_weather_scene(
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    icon: &str,
    is_day: bool,
    phase: f32,
    x: f32,
    y: f32,
    size: f32,
) {
    let cx = x + size * 0.5;
    let cy = y + size * 0.5;
    let (primary, secondary) = weather_palette(icon, is_day);
    let drift = phase.sin() * 2.2;

    surf.push_clip(x - 4.0, y - 4.0, size + 8.0, size + 8.0);
    surf.fill_radial_glow(
        cx,
        cy,
        size * 0.55,
        size * 0.55,
        primary.with_alpha(0.28),
        Color::argb(0, 0, 0, 0),
    );

    let has_sun = is_day && matches!(icon, "Clear" | "MostlyClear" | "PartlyCloudy");
    let has_moon = !is_day && matches!(icon, "Clear" | "MostlyClear" | "PartlyCloudy");
    let has_cloud = !matches!(icon, "Clear");
    let has_rain = matches!(
        icon,
        "Rain" | "HeavyRain" | "Drizzle" | "Showers" | "Thunderstorm"
    );
    let has_storm = icon == "Thunderstorm";
    let has_snow = icon == "Snow";

    if has_sun {
        let sx = if has_cloud { cx - 7.0 } else { cx };
        let sy = if has_cloud { cy - 7.0 } else { cy };
        let r = if has_cloud { 9.0 } else { 12.0 };
        let ray_r1 = r + 3.5;
        let ray_r2 = r + 7.0 + 1.2 * (phase * 1.5).sin();
        for k in 0..8 {
            let ang = (k as f32) * (std::f32::consts::TAU / 8.0) + phase * 0.25;
            surf.draw_line(
                sx + ang.cos() * ray_r1,
                sy + ang.sin() * ray_r1,
                sx + ang.cos() * ray_r2,
                sy + ang.sin() * ray_r2,
                primary.with_alpha(0.85),
                1.8,
                None,
            );
        }
        surf.fill_ellipse(sx, sy, r, r, primary);
        surf.fill_ellipse(
            sx - r * 0.25,
            sy - r * 0.25,
            r * 0.45,
            r * 0.45,
            Color::argb(0x55, 0xFF, 0xFF, 0xFF),
        );
    }

    if has_moon {
        let mx = if has_cloud { cx - 7.0 } else { cx };
        let my = if has_cloud { cy - 6.0 } else { cy };
        let r = if has_cloud { 8.5 } else { 11.5 };
        surf.fill_ellipse(mx, my, r, r, Color::argb(0xFF, 0xE0, 0xE7, 0xFF));
        surf.fill_ellipse(
            mx + r * 0.42,
            my - r * 0.28,
            r * 0.82,
            r * 0.82,
            Color::argb(0xFF, 0x12, 0x14, 0x1E),
        );
        let tw1 = 0.45 + 0.55 * (phase * 1.7).sin().abs();
        let tw2 = 0.45 + 0.55 * (phase * 1.3 + 1.4).cos().abs();
        surf.fill_sparkle(
            factories,
            mx + 14.0,
            my - 10.0,
            3.2,
            phase * 12.0,
            secondary.with_alpha(tw1),
        );
        surf.fill_sparkle(
            factories,
            mx - 14.0,
            my + 8.0,
            2.4,
            -phase * 10.0,
            TEXT_PRIMARY.with_alpha(tw2),
        );
    }

    if has_cloud {
        let cl_x = cx + drift;
        let cl_y = if has_rain || has_snow {
            cy - 2.0
        } else {
            cy + 4.0
        };
        let cloud_col = if has_storm {
            Color::argb(0xFF, 0x94, 0xA3, 0xB8)
        } else if has_rain {
            Color::argb(0xFF, 0xCB, 0xD5, 0xE1)
        } else {
            Color::argb(0xFF, 0xF1, 0xF5, 0xF9)
        };
        surf.fill_ellipse(cl_x - 8.0, cl_y + 1.0, 8.5, 7.5, cloud_col.with_alpha(0.92));
        surf.fill_ellipse(cl_x + 1.0, cl_y - 3.0, 10.5, 9.5, cloud_col);
        surf.fill_ellipse(
            cl_x + 10.0,
            cl_y + 2.0,
            7.5,
            6.5,
            cloud_col.with_alpha(0.95),
        );
        surf.fill_rounded_rect(cl_x - 16.0, cl_y + 1.0, 33.0, 9.0, 4.5, 4.5, cloud_col);
    }

    if has_rain {
        let drops = if icon == "HeavyRain" || has_storm {
            5
        } else {
            3
        };
        for d in 0..drops {
            let t = ((phase * 0.55 + (d as f32) * 0.27) % 1.0 + 1.0) % 1.0;
            let dx = cx - 11.0 + (d as f32) * (22.0 / (drops.max(2) - 1) as f32) + drift * 0.5;
            let dy = cy + 9.0 + t * 14.0;
            let op = (1.0 - t).clamp(0.15, 0.95);
            surf.draw_line(
                dx,
                dy,
                dx - 2.2,
                dy + 5.5,
                secondary.with_alpha(op),
                1.8,
                None,
            );
        }
    }

    if has_storm {
        let flash = ((phase * 1.8).sin() > 0.72) as i32 as f32;
        let bolt_col = Color::argb(0xFF, 0xFD, 0xE0, 0x47).with_alpha(0.55 + 0.45 * flash);
        surf.draw_line(cx + 1.0, cy + 7.0, cx - 3.0, cy + 14.0, bolt_col, 2.0, None);
        surf.draw_line(
            cx - 3.0,
            cy + 14.0,
            cx + 2.0,
            cy + 14.0,
            bolt_col,
            2.0,
            None,
        );
        surf.draw_line(
            cx + 2.0,
            cy + 14.0,
            cx - 2.0,
            cy + 22.0,
            bolt_col,
            2.0,
            None,
        );
    }

    if has_snow {
        for d in 0..4 {
            let t = ((phase * 0.35 + (d as f32) * 0.25) % 1.0 + 1.0) % 1.0;
            let dx = cx - 11.0 + (d as f32) * 7.5 + (phase + d as f32).sin() * 2.0;
            let dy = cy + 9.0 + t * 14.0;
            surf.fill_ellipse(dx, dy, 1.8, 1.8, primary.with_alpha(1.0 - t * 0.7));
        }
    }

    surf.pop_clip();
}
