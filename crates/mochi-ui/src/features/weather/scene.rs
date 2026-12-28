use crate::d2d::{D2dFactories, D2dSurface};
use crate::features::widgets::render::weather_lucide_name;
use crate::theme::{SIGNAL_AMBER, TEXT_PRIMARY};

pub(super) fn draw_weather_scene(
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    icon: &str,
    is_day: bool,
    pos: (f32, f32),
    size: f32,
) {
    let name = weather_lucide_name(icon, is_day);
    let col = match name {
        "lucide:sun" | "lucide:cloud-sun" | "lucide:cloud-lightning" => SIGNAL_AMBER,
        _ => TEXT_PRIMARY,
    };
    surf.draw_svg_icon(factories, name, pos, size, col, 1.8);
}
