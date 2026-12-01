mod factories;
mod shadow;
mod shapes;
mod surface;

pub use factories::D2dFactories;
pub use surface::D2dSurface;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontKind {
    Ui,
    Display,
    Icon,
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
        surf.push_layer(0.0, 0.0, 64.0, 64.0, 0.5, None, None);
        surf.push_layer(0.0, 0.0, 64.0, 64.0, 1.0, None, None);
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
            surf.draw_soft_shadow(0.0, 0.0, 100.0, 40.0, f64::from(i + 4), 2.0, 0.4);
        }
        assert!(surf.shadow_cache.len() <= 16);

        // Verify quad bezier cache, radial opacity helper, and 256-entry LRU layout cache
        let q1 = factories.build_quad_bezier_geometry(0.0, 10.0, 50.0, 0.0, 100.0, 10.0);
        let q2 = factories.build_quad_bezier_geometry(0.0, 10.0, 50.0, 0.0, 100.0, 10.0);
        assert!(q1.is_some() && q2.is_some());
        surf.fill_radial_glow_opacity(
            32.0,
            32.0,
            16.0,
            16.0,
            crate::theme::Color::argb(0x80, 0xFF, 0xFF, 0xFF),
            crate::theme::Color::argb(0, 0, 0, 0),
            0.5,
        );
        for i in 0..280 {
            let txt = format!("cell-{i}");
            let l = factories.create_text_layout(
                &txt,
                FontKind::Ui,
                11.0,
                false,
                40.0,
                20.0,
                HAlign::Center,
                VAlign::Center,
                true,
                false,
                false,
                false,
            );
            assert!(l.is_ok());
        }
        let hit = factories.create_text_layout(
            "cell-279",
            FontKind::Ui,
            11.0,
            false,
            40.0,
            20.0,
            HAlign::Center,
            VAlign::Center,
            true,
            false,
            false,
            false,
        );
        assert!(hit.is_ok());
        surf.end_draw();
    }
}
