include!(concat!(env!("OUT_DIR"), "/assets_gen.rs"));

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn argb(a: u8, r: u8, g: u8, b: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::argb(255, r, g, b)
    }

    pub fn with_alpha(self, alpha: f32) -> Self {
        Self {
            a: (self.a * alpha).clamp(0.0, 1.0),
            ..self
        }
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }
}

// Monochrome Graphite + Warm Alabaster + Single Aviation Amber (#E5A93C)

/// The notch body fill, plus the settings window backdrop.
///
/// Physical camera housings read as pure black, so this is pushed as close to
/// black as the layered-window alpha path allows: it must stay opaque enough to
/// hide the desktop behind the notch, but anything lighter makes the notch's
/// silhouette visible against the bezel instead of blending into it.
pub const BEZEL_BLACK: Color = Color::rgb(0x00, 0x00, 0x00);
pub const GROUND: Color = BEZEL_BLACK;
pub const BOARD_BG: Color = BEZEL_BLACK;

/// Card and panel bases that sit on top of GROUND.
///
/// The panels keep a faint graphite lift so their edge stays readable against a
/// now pure-black notch; with both at black the panels would dissolve into it.
pub const PANEL_BASE: Color = Color::rgb(0x0A, 0x0B, 0x0D);
pub const SURFACE_STEP: Color = Color::rgb(0x1B, 0x1D, 0x22);
pub const SURFACE_HI: Color = Color::rgb(0x24, 0x27, 0x2E);
pub const RECESSED_BG: Color = Color::rgb(0x0D, 0x0E, 0x11);

pub const SIGNAL_AMBER: Color = Color::rgb(0xE5, 0xA9, 0x3C);
pub const SIGNAL_SOFT: Color = Color::argb(0x24, 0xE5, 0xA9, 0x3C);
pub const SIGNAL_INK: Color = Color::rgb(0x14, 0x11, 0x0A);

pub const HAIRLINE: Color = Color::argb(0x14, 0xF2, 0xF0, 0xEB);
pub const EDGE_STROKE: Color = Color::argb(0x1C, 0xF2, 0xF0, 0xEB);

pub const TEXT_PRIMARY: Color = Color::rgb(0xF2, 0xF0, 0xEB);
pub const TEXT_SECONDARY: Color = Color::rgb(0xB4, 0xB6, 0xBC);
pub const TEXT_HINT: Color = Color::rgb(0x78, 0x7B, 0x84);
pub const TEXT_PLACEHOLDER: Color = Color::argb(0x80, 0xB4, 0xB6, 0xBC);
pub const PILL_FOREGROUND: Color = TEXT_PRIMARY;
pub const LYRIC_DIM: Color = TEXT_HINT;

pub const WINDOW_BG: Color = BOARD_BG;

pub const HOVER_FILL: Color = SURFACE_HI;
pub const PRESSED_FILL: Color = Color::rgb(0x2D, 0x31, 0x3A);
pub const PILL_FILL: Color = SURFACE_STEP;
pub const PILL_FILL_PRESSED: Color = SURFACE_HI;
pub const PILL_HOVER_OVERLAY: Color = Color::argb(0x14, 0xF2, 0xF0, 0xEB);
pub const INVERSE_HOVER_OVERLAY: Color = Color::argb(0x1A, 0x14, 0x11, 0x0A);
pub const INVERSE_FILL: Color = SIGNAL_AMBER;
pub const INVERSE_FILL_PRESSED: Color = Color::rgb(0xCC, 0x94, 0x30);
pub const INVERSE_TEXT: Color = SIGNAL_INK;
pub const OVERLAY_BUTTON_FILL: Color = Color::argb(0xE6, 0x1B, 0x1D, 0x22);

pub const CAMERA_BRUSH: Color = TEXT_PRIMARY;
pub const MICROPHONE_BRUSH: Color = SIGNAL_AMBER;
pub const WARNING_BRUSH: Color = SIGNAL_AMBER;

// Liquid Glass material (Direct2D translation of the iOS 26 material):
// a real backdrop blur is unavailable on the `WS_EX_LAYERED` surface, so the
// translucency is faked with a vertical gradient tint strong enough to stay
// readable over any wallpaper, a specular band along the top edge, a bright
// rim stroke, and a faint cool cast. `GLASS_BODY_*` replaces the pure-black
// `GROUND` fill for the notch shell and its sibling panels; `GLASS_PILL_*`
// does the same for raised controls (tab dock, header capsules). The amber
// accent stays SIGNAL_AMBER — glass tints modulate it, never replace it.
pub const GLASS_BODY_TOP: Color = Color::argb(0xF0, 0x2E, 0x33, 0x3C);
pub const GLASS_BODY_BOTTOM: Color = Color::argb(0xE6, 0x0A, 0x0B, 0x0D);
pub const GLASS_PANEL_TOP: Color = Color::argb(0xED, 0x30, 0x34, 0x3E);
pub const GLASS_PANEL_BOTTOM: Color = Color::argb(0xE0, 0x0C, 0x0D, 0x11);
pub const GLASS_PILL_TOP: Color = Color::argb(0xD9, 0x3A, 0x3F, 0x48);
pub const GLASS_PILL_BOTTOM: Color = Color::argb(0xCC, 0x1B, 0x1D, 0x22);
pub const GLASS_PILL_HI_TOP: Color = Color::argb(0xE6, 0x46, 0x4B, 0x55);
pub const GLASS_PILL_HI_BOTTOM: Color = Color::argb(0xD9, 0x24, 0x27, 0x2E);
/// Specular highlight swept across the top edge of a glass surface.
pub const GLASS_SPECULAR: Color = Color::argb(0x59, 0xFF, 0xFF, 0xFF);
/// Bright refractive rim tracing the glass silhouette.
pub const GLASS_RIM: Color = Color::argb(0x40, 0xF2, 0xF0, 0xEB);
/// Amber-tinted glass used for prominent/active controls.
pub const GLASS_TINT_TOP: Color = Color::argb(0xE6, 0x59, 0x44, 0x1C);
pub const GLASS_TINT_BOTTOM: Color = Color::argb(0xD9, 0x14, 0x11, 0x0A);

pub const DEFAULT_ACCENT: Color = SIGNAL_AMBER;
pub const MONOCHROME_ACCENT: Color = SIGNAL_AMBER;

pub const PURE_EYE_WHITE: Color = TEXT_PRIMARY;
pub const PURE_EYE_AMBER: Color = SIGNAL_AMBER;

#[derive(Debug, Clone)]
pub struct DecodedFrame {
    pub width: u32,
    pub height: u32,
    pub bgra_premul: Vec<u8>,
}
