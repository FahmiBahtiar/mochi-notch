use super::super::{D2dFactories, RectF, TextStyle};
use super::D2dSurface;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    D2D1_LAYER_OPTIONS_NONE, D2D1_LAYER_PARAMETERS, ID2D1Geometry, ID2D1LinearGradientBrush,
};
use windows_core::Interface;
use windows_numerics::{Matrix3x2, Vector2};

impl D2dSurface {
    pub fn draw_text(&self, factories: &D2dFactories, text: &str, rect: RectF, style: TextStyle) {
        if text.is_empty() || style.color.a <= 0.001 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let Ok(layout) = factories.create_text_layout(text, rect.w, rect.h, style) else {
            return;
        };
        if let Some(b) = self.brush(style.color) {
            // SAFETY: `self.rt`, `layout`, and `b` are valid.
            unsafe {
                self.rt.DrawTextLayout(
                    Vector2::new(rect.x, rect.y),
                    &layout,
                    &b,
                    Default::default(),
                );
            }
        }
    }

    pub fn set_transform(&self, m: Matrix3x2) {
        // SAFETY: `self.rt` is valid.
        unsafe { self.rt.SetTransform(&m) };
    }

    pub fn push_clip(&self, x: f32, y: f32, w: f32, h: f32) {
        let r = D2D_RECT_F {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        // SAFETY: `self.rt` is valid.
        unsafe {
            self.rt.PushAxisAlignedClip(
                &r,
                windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }
    }

    pub fn pop_clip(&self) {
        // SAFETY: Matches `push_clip`.
        unsafe { self.rt.PopAxisAlignedClip() };
    }

    pub fn push_layer(
        &mut self,
        rect: RectF,
        opacity: f32,
        mask_geom: Option<&ID2D1Geometry>,
        mask_brush: Option<&ID2D1LinearGradientBrush>,
    ) {
        self.push_layer_masked(rect, opacity, mask_geom, Matrix3x2::identity(), mask_brush);
    }

    pub fn push_layer_masked(
        &mut self,
        rect: RectF,
        opacity: f32,
        mask_geom: Option<&ID2D1Geometry>,
        mask_transform: Matrix3x2,
        mask_brush: Option<&ID2D1LinearGradientBrush>,
    ) {
        if opacity >= 0.999 && mask_geom.is_none() && mask_brush.is_none() {
            self.active_layers.push(None);
            return;
        }
        let layer = if let Some(l) = self.layer_pool.pop() {
            l
        } else {
            // SAFETY: `self.rt` is valid.
            let Ok(l) = (unsafe { self.rt.CreateLayer(None) }) else {
                self.active_layers.push(None);
                return;
            };
            l
        };
        let params = D2D1_LAYER_PARAMETERS {
            contentBounds: D2D_RECT_F {
                left: rect.x,
                top: rect.y,
                right: rect.x + rect.w,
                bottom: rect.y + rect.h,
            },
            geometricMask: std::mem::ManuallyDrop::new(mask_geom.cloned()),
            maskAntialiasMode:
                windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: mask_transform,
            opacity,
            opacityBrush: std::mem::ManuallyDrop::new(mask_brush.and_then(|b| b.cast().ok())),
            layerOptions: D2D1_LAYER_OPTIONS_NONE,
        };
        // SAFETY: `self.rt` and `layer` are valid; ManuallyDrop fields are dropped cleanly after PushLayer.
        unsafe {
            self.rt.PushLayer(&params, &layer);
        }
        let _ = std::mem::ManuallyDrop::into_inner(params.geometricMask);
        let _ = std::mem::ManuallyDrop::into_inner(params.opacityBrush);
        self.active_layers.push(Some(layer));
    }

    pub fn pop_layer(&mut self) {
        if let Some(Some(layer)) = self.active_layers.pop() {
            // SAFETY: Matches `PushLayer` above.
            unsafe { self.rt.PopLayer() };
            if self.layer_pool.len() < 4 {
                self.layer_pool.push(layer);
            }
        }
    }
}
