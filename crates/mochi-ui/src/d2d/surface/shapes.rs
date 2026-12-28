use super::super::RectF;
use super::D2dSurface;
use super::GlassGradientKey;
use crate::theme::{Color, GLASS_SPECULAR};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F, D2D1_GRADIENT_STOP};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_ROUNDED_RECT, ID2D1Geometry, ID2D1LinearGradientBrush, ID2D1SolidColorBrush,
    ID2D1StrokeStyle,
};
use windows_numerics::Vector2;

fn pack_color(c: Color) -> u32 {
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u32;
    let a = (c.a.clamp(0.0, 1.0) * 255.0).round() as u32;
    (a << 24) | (r << 16) | (g << 8) | b
}

fn d2d_color(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

impl D2dSurface {
    pub fn brush(&self, c: Color) -> Option<ID2D1SolidColorBrush> {
        let d2d_c = D2D1_COLOR_F {
            r: c.r,
            g: c.g,
            b: c.b,
            a: c.a,
        };
        if let Some(ref b) = self.solid_brush {
            // SAFETY: `b` is a valid solid color brush owned by `self.rt`.
            unsafe { b.SetColor(&d2d_c) };
            return Some(b.clone());
        }
        // SAFETY: `self.rt` is valid.
        unsafe { self.rt.CreateSolidColorBrush(&d2d_c, None) }.ok()
    }

    pub fn fill_rect(&self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        if c.a <= 0.001 || w <= 0.0 || h <= 0.0 {
            return;
        }
        if let Some(b) = self.brush(c) {
            let r = D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            };
            // SAFETY: `self.rt` and `b` are valid.
            unsafe { self.rt.FillRectangle(&r, &b) };
        }
    }

    pub fn fill_rounded_rect(&self, rect: RectF, r: f32, c: Color) {
        if c.a <= 0.001 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        if let Some(b) = self.brush(c) {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: rect.x,
                    top: rect.y,
                    right: rect.x + rect.w,
                    bottom: rect.y + rect.h,
                },
                radiusX: r,
                radiusY: r,
            };
            // SAFETY: `self.rt` and `b` are valid.
            unsafe { self.rt.FillRoundedRectangle(&rr, &b) };
        }
    }

    pub fn draw_rounded_rect(
        &self,
        rect: RectF,
        r: f32,
        c: Color,
        stroke_w: f32,
        stroke_style: Option<&ID2D1StrokeStyle>,
    ) {
        if c.a <= 0.001 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        if let Some(b) = self.brush(c) {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: rect.x,
                    top: rect.y,
                    right: rect.x + rect.w,
                    bottom: rect.y + rect.h,
                },
                radiusX: r,
                radiusY: r,
            };
            // SAFETY: `self.rt` and `b` are valid.
            unsafe {
                self.rt
                    .DrawRoundedRectangle(&rr, &b, stroke_w, stroke_style)
            };
        }
    }

    /// Cached two-stop vertical gradient brush for Liquid Glass fills.
    ///
    /// Endpoints are expressed in the same coordinate space as the geometry
    /// being filled (i.e. pre-transform), matching how `FillGeometry` applies
    /// the current render-target transform to both geometry and brush.
    pub fn vertical_gradient_brush(
        &self,
        top: Color,
        bottom: Color,
        y0: f32,
        y1: f32,
    ) -> Option<ID2D1LinearGradientBrush> {
        if y1 <= y0 {
            return None;
        }
        let key: GlassGradientKey = (pack_color(top), pack_color(bottom));
        if let Some(b) = self.glass_cache.borrow_mut().get(&key) {
            // SAFETY: `b` is a valid linear gradient brush owned by `self.rt`.
            unsafe {
                b.SetStartPoint(Vector2::new(0.0, y0));
                b.SetEndPoint(Vector2::new(0.0, y1));
            }
            return Some(b);
        }
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: d2d_color(top),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: d2d_color(bottom),
            },
        ];
        // SAFETY: `self.rt` is valid; creating the gradient stop collection and brush.
        let brush = unsafe {
            let col = self
                .rt
                .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .ok()?;
            self.rt
                .CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: Vector2::new(0.0, y0),
                        endPoint: Vector2::new(0.0, y1),
                    },
                    None,
                    &col,
                )
                .ok()?
        };
        self.glass_cache.borrow_mut().insert(key, brush.clone());
        Some(brush)
    }

    /// Fills `geom` with a vertical glass gradient. `y0`/`y1` are in the
    /// geometry's local space (before the current transform).
    pub fn fill_geometry_gradient(
        &self,
        geom: &ID2D1Geometry,
        top: Color,
        bottom: Color,
        y0: f32,
        y1: f32,
    ) {
        if top.a <= 0.001 && bottom.a <= 0.001 {
            return;
        }
        if let Some(brush) = self.vertical_gradient_brush(top, bottom, y0, y1) {
            // SAFETY: `self.rt`, `geom`, and `brush` are valid.
            unsafe { self.rt.FillGeometry(geom, &brush, None) };
        }
    }

    /// Fills a rounded rect (absolute coordinates) with a vertical glass gradient.
    pub fn fill_rounded_rect_gradient(&self, rect: RectF, r: f32, top: Color, bottom: Color) {
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        if let Some(brush) = self.vertical_gradient_brush(top, bottom, rect.y, rect.y + rect.h) {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: rect.x,
                    top: rect.y,
                    right: rect.x + rect.w,
                    bottom: rect.y + rect.h,
                },
                radiusX: r,
                radiusY: r,
            };
            // SAFETY: `self.rt` and `brush` are valid.
            unsafe { self.rt.FillRoundedRectangle(&rr, &brush) };
        }
    }

    /// Specular sheen along the top of a rounded rect: a white gradient that
    /// fades to transparent over the upper portion. `strength` scales alpha.
    pub fn fill_glass_specular_rounded(&self, rect: RectF, r: f32, strength: f32) {
        if rect.w <= 0.0 || rect.h <= 0.5 || strength <= 0.001 {
            return;
        }
        let top = GLASS_SPECULAR.with_alpha(strength);
        let fade = GLASS_SPECULAR.with_alpha(0.0);
        let y1 = rect.y + (rect.h * 0.55).max(1.0);
        if let Some(brush) = self.vertical_gradient_brush(top, fade, rect.y, y1) {
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: rect.x,
                    top: rect.y,
                    right: rect.x + rect.w,
                    bottom: rect.y + rect.h,
                },
                radiusX: r,
                radiusY: r,
            };
            // SAFETY: `self.rt` and `brush` are valid.
            unsafe { self.rt.FillRoundedRectangle(&rr, &brush) };
        }
    }

    pub fn fill_ellipse(&self, cx: f32, cy: f32, rx: f32, ry: f32, c: Color) {
        if c.a <= 0.001 || rx <= 0.0 || ry <= 0.0 {
            return;
        }
        if let Some(b) = self.brush(c) {
            let el = D2D1_ELLIPSE {
                point: Vector2::new(cx, cy),
                radiusX: rx,
                radiusY: ry,
            };
            // SAFETY: `self.rt` and `b` are valid.
            unsafe { self.rt.FillEllipse(&el, &b) };
        }
    }

    pub fn draw_ellipse(&self, cx: f32, cy: f32, rx: f32, ry: f32, c: Color, stroke_w: f32) {
        if c.a <= 0.001 || rx <= 0.0 || ry <= 0.0 {
            return;
        }
        if let Some(b) = self.brush(c) {
            let el = D2D1_ELLIPSE {
                point: Vector2::new(cx, cy),
                radiusX: rx,
                radiusY: ry,
            };
            // SAFETY: `self.rt` and `b` are valid.
            unsafe { self.rt.DrawEllipse(&el, &b, stroke_w, None) };
        }
    }

    pub fn fill_geometry(&self, geom: &ID2D1Geometry, c: Color) {
        if c.a <= 0.001 {
            return;
        }
        if let Some(b) = self.brush(c) {
            // SAFETY: `self.rt`, `geom`, and `b` are valid.
            unsafe { self.rt.FillGeometry(geom, &b, None) };
        }
    }

    pub fn draw_geometry(
        &self,
        geom: &ID2D1Geometry,
        c: Color,
        stroke_w: f32,
        stroke_style: Option<&ID2D1StrokeStyle>,
    ) {
        if c.a <= 0.001 {
            return;
        }
        if let Some(b) = self.brush(c) {
            // SAFETY: `self.rt`, `geom`, and `b` are valid.
            unsafe { self.rt.DrawGeometry(geom, &b, stroke_w, stroke_style) };
        }
    }

    pub fn draw_line(
        &self,
        p0: (f32, f32),
        p1: (f32, f32),
        c: Color,
        stroke_w: f32,
        stroke_style: Option<&ID2D1StrokeStyle>,
    ) {
        if c.a <= 0.001 {
            return;
        }
        if let Some(b) = self.brush(c) {
            // SAFETY: `self.rt` and `b` are valid.
            unsafe {
                self.rt.DrawLine(
                    Vector2::new(p0.0, p0.1),
                    Vector2::new(p1.0, p1.1),
                    &b,
                    stroke_w,
                    stroke_style,
                );
            }
        }
    }
}
