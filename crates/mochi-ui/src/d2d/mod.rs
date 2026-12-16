mod factories;
mod geometry;
mod image;
mod shadow;
mod shapes;
mod surface;
mod text;

pub use factories::D2dFactories;
pub use surface::D2dSurface;

use crate::theme::{Color, TEXT_PRIMARY};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub const fn square(x: f32, y: f32, size: f32) -> Self {
        Self {
            x,
            y,
            w: size,
            h: size,
        }
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontKind {
    Ui,
    Display,
    Num,
    Mono,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VAlign {
    Top,
    Center,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    pub kind: FontKind,
    pub size: f32,
    pub semibold: bool,
    pub color: Color,
    pub halign: HAlign,
    pub valign: VAlign,
    pub tabular: bool,
    pub wrap: bool,
    pub ellipsis: bool,
    pub strikethrough: bool,
}

impl TextStyle {
    pub const fn new(kind: FontKind, size: f32, color: Color) -> Self {
        Self {
            kind,
            size,
            semibold: false,
            color,
            halign: HAlign::Left,
            valign: VAlign::Top,
            tabular: false,
            wrap: false,
            ellipsis: false,
            strikethrough: false,
        }
    }

    pub const fn measure(kind: FontKind, size: f32) -> Self {
        Self::new(kind, size, TEXT_PRIMARY)
    }

    pub const fn semibold(mut self) -> Self {
        self.semibold = true;
        self
    }

    pub const fn with_semibold(mut self, semibold: bool) -> Self {
        self.semibold = semibold;
        self
    }

    pub const fn align(mut self, halign: HAlign, valign: VAlign) -> Self {
        self.halign = halign;
        self.valign = valign;
        self
    }

    pub const fn tabular(mut self) -> Self {
        self.tabular = true;
        self
    }

    pub const fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }

    pub const fn ellipsis(mut self) -> Self {
        self.ellipsis = true;
        self
    }

    pub const fn strikethrough(mut self) -> Self {
        self.strikethrough = true;
        self
    }

    pub const fn with_strikethrough(mut self, strikethrough: bool) -> Self {
        self.strikethrough = strikethrough;
        self
    }
}

pub(super) struct LruCache<K, V> {
    entries: Vec<(K, V)>,
    cap: usize,
}

impl<K, V: Clone> LruCache<K, V> {
    pub(super) fn new(cap: usize) -> Self {
        Self {
            entries: Vec::with_capacity(cap),
            cap: cap.max(1),
        }
    }

    pub(super) fn get_by(&mut self, pred: impl Fn(&K) -> bool) -> Option<V> {
        let pos = self.entries.iter().position(|(k, _)| pred(k))?;
        let last = self.entries.len() - 1;
        if pos != last {
            let item = self.entries.remove(pos);
            self.entries.push(item);
        }
        self.entries.last().map(|(_, v)| v.clone())
    }

    pub(super) fn get(&mut self, key: &K) -> Option<V>
    where
        K: PartialEq,
    {
        self.get_by(|k| k == key)
    }

    pub(super) fn insert(&mut self, key: K, val: V)
    where
        K: PartialEq,
    {
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == &key) {
            self.entries.remove(pos);
        } else if self.entries.len() >= self.cap {
            self.entries.remove(0);
        }
        self.entries.push((key, val));
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_stack_and_linear_mask_cache_stay_balanced() {
        // SAFETY: Initializing COM STA for WIC factory in unit test.
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            );
        }
        let factories = D2dFactories::new().expect("D2D factories");
        let mut surf = D2dSurface::new(&factories, 128, 128, 1.0).expect("D2D surface");
        assert!(surf.begin_draw());
        surf.push_layer(RectF::new(0.0, 0.0, 64.0, 64.0), 0.5, None, None);
        surf.push_layer(RectF::new(0.0, 0.0, 64.0, 64.0), 1.0, None, None);
        assert_eq!(surf.active_layers.len(), 2);
        surf.pop_layer();
        surf.pop_layer();
        assert!(surf.active_layers.is_empty());

        let stops = [(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)];
        let m1 = surf.create_linear_mask(0.0, 0.0, 0.0, 64.0, &stops);
        let m1_hit = surf.create_linear_mask(0.0, 0.0, 0.0, 64.0, &stops);
        let m2 = surf.create_linear_mask(0.0, 10.0, 0.0, 74.0, &stops);
        assert!(m1.is_some() && m1_hit.is_some() && m2.is_some());
        assert_eq!(surf.linear_mask_cache.borrow().len(), 2);

        for i in 0..24 {
            surf.draw_soft_shadow(
                RectF::new(0.0, 0.0, 100.0, 40.0),
                f64::from(i + 4),
                2.0,
                0.4,
            );
        }
        assert!(surf.shadow_cache.len() <= 16);

        let q1 = factories.build_quad_bezier_geometry([(0.0, 10.0), (50.0, 0.0), (100.0, 10.0)]);
        let q2 = factories.build_quad_bezier_geometry([(0.0, 10.0), (50.0, 0.0), (100.0, 10.0)]);
        assert!(q1.is_some() && q2.is_some());
        let style = TextStyle::measure(FontKind::Ui, 11.0)
            .align(HAlign::Center, VAlign::Center)
            .tabular();
        for i in 0..280 {
            let txt = format!("cell-{i}");
            let l = factories.create_text_layout(&txt, 40.0, 20.0, style);
            assert!(l.is_ok());
        }
        let hit = factories.create_text_layout("cell-279", 40.0, 20.0, style);
        assert!(hit.is_ok());
        // Liquid Glass gradient fills: cache hit + specular path stay bounded.
        surf.fill_rounded_rect_gradient(
            RectF::new(0.0, 0.0, 100.0, 36.0),
            18.0,
            crate::theme::GLASS_BODY_TOP,
            crate::theme::GLASS_BODY_BOTTOM,
        );
        surf.fill_rounded_rect_gradient(
            RectF::new(0.0, 0.0, 100.0, 36.0),
            18.0,
            crate::theme::GLASS_BODY_TOP,
            crate::theme::GLASS_BODY_BOTTOM,
        );
        surf.fill_glass_specular_rounded(RectF::new(0.0, 0.0, 100.0, 36.0), 18.0, 0.5);
        let g1 = surf.vertical_gradient_brush(
            crate::theme::GLASS_PILL_TOP,
            crate::theme::GLASS_BODY_BOTTOM,
            4.0,
            28.0,
        );
        let g2 = surf.vertical_gradient_brush(
            crate::theme::GLASS_PILL_TOP,
            crate::theme::GLASS_BODY_BOTTOM,
            4.0,
            28.0,
        );
        assert!(g1.is_some() && g2.is_some());
        assert!(surf.glass_cache.borrow().len() <= 3);
        surf.end_draw();
    }

    #[test]
    fn bundled_svg_icons_build_and_render_cleanly() {
        // SAFETY: Initializing COM STA for WIC factory in unit test.
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            );
        }
        let factories = D2dFactories::new().expect("D2D factories");
        let surf = D2dSurface::new(&factories, 256, 256, 2.0).expect("D2D surface");
        assert!(!crate::theme::SVG_ICONS.is_empty());
        assert!(surf.begin_draw());
        for icon in crate::theme::SVG_ICONS {
            let geom = factories.build_svg_geometry(icon.name);
            assert!(geom.is_some(), "missing SVG geometry for {}", icon.name);
            surf.draw_svg_icon(
                &factories,
                icon.name,
                (12.0, 12.0),
                16.0,
                crate::theme::TEXT_PRIMARY,
                1.6,
            );
        }
        for kind in [
            FontKind::Num,
            FontKind::Mono,
            FontKind::Display,
            FontKind::Ui,
        ] {
            let style = TextStyle::new(kind, 14.0, crate::theme::SIGNAL_AMBER)
                .semibold()
                .align(HAlign::Left, VAlign::Center)
                .tabular();
            let (w, h) = factories.measure_text("12:34", 120.0, style);
            assert!(w > 0.0 && h > 0.0);
            surf.draw_text(
                &factories,
                "12:34",
                RectF::new(10.0, 40.0, 100.0, 24.0),
                style,
            );
        }
        surf.end_draw();
    }
}
