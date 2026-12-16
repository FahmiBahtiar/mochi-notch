use std::cell::RefCell;
use std::ffi::c_void;
use std::path::Path;

use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP,
    D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
    D2D1_BITMAP_PROPERTIES, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_GAMMA_2_2, D2D1_LAYER_OPTIONS_NONE, D2D1_LAYER_PARAMETERS,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    ID2D1Bitmap, ID2D1DCRenderTarget, ID2D1Geometry, ID2D1Layer, ID2D1LinearGradientBrush,
    ID2D1SolidColorBrush, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC,
    HGDIOBJ, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};
use windows_core::Interface;
use windows_numerics::{Matrix3x2, Vector2};

use super::shapes::{CachedCurve, CachedLinearFill, LinearMaskKey};
use super::{D2dFactories, LruCache, RectF, TextStyle};
use crate::theme::{Color, DecodedFrame, GLASS_SPECULAR};

/// Cache key for a vertical two-stop glass gradient: packed endpoints plus the
/// rect-span endpoint coordinates the brush was built for.
type GlassGradientKey = (u32, u32, u32, u32);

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

pub struct D2dSurface {
    pub rt: ID2D1DCRenderTarget,
    hdc: HDC,
    hbmp: HBITMAP,
    old_obj: HGDIOBJ,
    bits: *mut u8,
    pub pixel_w: i32,
    pub pixel_h: i32,
    cap_w: i32,
    cap_h: i32,
    pub scale: f64,
    solid_brush: Option<ID2D1SolidColorBrush>,
    pub(super) shadow_cache: LruCache<(u32, u8), [ID2D1Bitmap; 9]>,
    image_bitmaps: LruCache<u64, ID2D1Bitmap>,
    pub(super) linear_mask_cache: RefCell<LruCache<LinearMaskKey, ID2D1LinearGradientBrush>>,
    pub(super) curve_cache: RefCell<Option<CachedCurve>>,
    pub(super) curve_fill_cache: RefCell<LruCache<CachedLinearFill, ID2D1LinearGradientBrush>>,
    pub(super) glass_cache: RefCell<LruCache<GlassGradientKey, ID2D1LinearGradientBrush>>,
    layer_pool: Vec<ID2D1Layer>,
    pub(super) active_layers: Vec<Option<ID2D1Layer>>,
}

impl D2dSurface {
    pub fn new(
        factories: &D2dFactories,
        pixel_w: i32,
        pixel_h: i32,
        scale: f64,
    ) -> windows_core::Result<Self> {
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: (96.0 * scale) as f32,
            dpiY: (96.0 * scale) as f32,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        // SAFETY: `factories.d2d` is valid.
        let rt = unsafe { factories.d2d.CreateDCRenderTarget(&props)? };
        // SAFETY: Creating reusable solid color brush.
        let solid_brush = unsafe {
            rt.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                },
                None,
            )
        }
        .ok();
        // SAFETY: Creating memory DC for DIB section.
        let hdc = unsafe { CreateCompatibleDC(None) };
        let mut surf = Self {
            rt,
            hdc,
            hbmp: HBITMAP::default(),
            old_obj: HGDIOBJ::default(),
            bits: std::ptr::null_mut(),
            pixel_w: 0,
            pixel_h: 0,
            cap_w: 0,
            cap_h: 0,
            scale,
            solid_brush,
            shadow_cache: LruCache::new(16),
            image_bitmaps: LruCache::new(32),
            linear_mask_cache: RefCell::new(LruCache::new(16)),
            curve_cache: RefCell::new(None),
            curve_fill_cache: RefCell::new(LruCache::new(8)),
            glass_cache: RefCell::new(LruCache::new(16)),
            layer_pool: Vec::new(),
            active_layers: Vec::new(),
        };
        surf.ensure_size(pixel_w.max(1), pixel_h.max(1), scale);
        Ok(surf)
    }

    pub fn ensure_size(&mut self, pixel_w: i32, pixel_h: i32, scale: f64) {
        let pw = pixel_w.max(1);
        let ph = pixel_h.max(1);
        if (scale - self.scale).abs() > 0.001 {
            self.scale = scale;
            let dpi = (96.0 * scale) as f32;
            // SAFETY: `self.rt` is valid.
            unsafe {
                self.rt.SetDpi(dpi, dpi);
            }
        }
        self.pixel_w = pw;
        self.pixel_h = ph;
        if pw <= self.cap_w && ph <= self.cap_h && !self.hbmp.is_invalid() {
            return;
        }
        let new_cw = pw.max(self.cap_w);
        let new_ch = ph.max(self.cap_h);
        self.alloc_dib(new_cw, new_ch);
    }

    /// Shrinks the backing DIBSection when the settled window is less than half the peak area.
    pub fn shrink_to_fit(&mut self, pixel_w: i32, pixel_h: i32) {
        let pw = pixel_w.max(1);
        let ph = pixel_h.max(1);
        let cur_area = i64::from(self.cap_w) * i64::from(self.cap_h);
        let need_area = i64::from(pw) * i64::from(ph);
        if cur_area > need_area * 2 && !self.hbmp.is_invalid() {
            self.pixel_w = pw;
            self.pixel_h = ph;
            self.alloc_dib(pw, ph);
        }
    }

    fn alloc_dib(&mut self, new_cw: i32, new_ch: i32) {
        self.free_dib();
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: new_cw,
                biHeight: -new_ch,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: Creating top-down 32-bit BGRA DIB section.
        if let Ok(hbmp) = unsafe {
            CreateDIBSection(Some(self.hdc), &bmi, DIB_RGB_COLORS, &raw mut bits, None, 0)
        } {
            // SAFETY: Selecting DIB into memory DC.
            let old = unsafe { SelectObject(self.hdc, hbmp.into()) };
            self.hbmp = hbmp;
            self.old_obj = old;
            self.bits = bits.cast();
            self.cap_w = new_cw;
            self.cap_h = new_ch;
        }
    }

    fn free_dib(&mut self) {
        if !self.hbmp.is_invalid() {
            // SAFETY: Restoring previous GDI object and deleting DIB.
            unsafe {
                if !self.old_obj.is_invalid() {
                    let _ = SelectObject(self.hdc, self.old_obj);
                }
                let _ = DeleteObject(self.hbmp.into());
            }
            self.hbmp = HBITMAP::default();
            self.old_obj = HGDIOBJ::default();
            self.bits = std::ptr::null_mut();
        }
    }

    pub fn begin_draw(&self) -> bool {
        let rect = RECT {
            left: 0,
            top: 0,
            right: self.pixel_w,
            bottom: self.pixel_h,
        };
        // SAFETY: `self.rt` and `self.hdc` are valid and sized to `rect`.
        unsafe {
            if self.rt.BindDC(self.hdc, &rect).is_err() {
                return false;
            }
            self.rt.BeginDraw();
            self.rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
        }
        true
    }

    pub fn end_draw(&self) -> bool {
        // SAFETY: Matches `begin_draw`.
        unsafe { self.rt.EndDraw(None, None) }.is_ok()
    }

    pub fn mem_dc(&self) -> HDC {
        self.hdc
    }

    pub fn present_layered(&self, hwnd: HWND, x: i32, y: i32) {
        let pt_dst = POINT { x, y };
        let sz = SIZE {
            cx: self.pixel_w,
            cy: self.pixel_h,
        };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // SAFETY: `hwnd` and `self.hdc` are valid and sized to `sz`.
        unsafe {
            let _ = UpdateLayeredWindow(
                hwnd,
                None,
                Some(&pt_dst),
                Some(&sz),
                Some(self.hdc),
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
    }

    pub fn save_trimmed_png(&self, path: &Path) -> Result<(), String> {
        if self.bits.is_null() || self.pixel_w <= 0 || self.pixel_h <= 0 {
            return Err("empty surface".to_string());
        }
        let w = self.pixel_w as usize;
        let h = self.pixel_h as usize;
        let stride = self.cap_w as usize;
        // SAFETY: `self.bits` points to `stride * cap_h * 4` bytes of DIB memory.
        let bgra =
            unsafe { std::slice::from_raw_parts(self.bits, stride * (self.cap_h as usize) * 4) };

        let mut left = w;
        let mut top = h;
        let mut right: isize = -1;
        let mut bottom: isize = -1;
        for y in 0..h {
            for x in 0..w {
                let a = bgra[(y * stride + x) * 4 + 3];
                if a <= 2 {
                    continue;
                }
                left = left.min(x);
                right = right.max(x as isize);
                top = top.min(y);
                bottom = bottom.max(y as isize);
            }
        }
        let (x0, y0, cw, ch) = if right < 0 {
            (0, 0, w, h)
        } else {
            (
                left,
                top,
                (right as usize) - left + 1,
                (bottom as usize) - top + 1,
            )
        };

        let mut rgba = vec![0u8; cw * ch * 4];
        for row in 0..ch {
            for col in 0..cw {
                let si = ((y0 + row) * stride + (x0 + col)) * 4;
                let di = (row * cw + col) * 4;
                let b = bgra[si];
                let g = bgra[si + 1];
                let r = bgra[si + 2];
                let a = bgra[si + 3];
                if a == 0 {
                    rgba[di..di + 4].fill(0);
                } else if a == 255 {
                    rgba[di] = r;
                    rgba[di + 1] = g;
                    rgba[di + 2] = b;
                    rgba[di + 3] = 255;
                } else {
                    let af = f32::from(a) / 255.0;
                    rgba[di] = (f32::from(r) / af).round().clamp(0.0, 255.0) as u8;
                    rgba[di + 1] = (f32::from(g) / af).round().clamp(0.0, 255.0) as u8;
                    rgba[di + 2] = (f32::from(b) / af).round().clamp(0.0, 255.0) as u8;
                    rgba[di + 3] = a;
                }
            }
        }

        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), cw as u32, ch as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&rgba).map_err(|e| e.to_string())?;
        Ok(())
    }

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
        let key: GlassGradientKey = (
            y0.to_bits(),
            y1.to_bits(),
            pack_color(top),
            pack_color(bottom),
        );
        if let Some(b) = self.glass_cache.borrow_mut().get(&key) {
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

    pub fn bitmap_from_bgra(&self, w: u32, h: u32, bgra_premul: &[u8]) -> Option<ID2D1Bitmap> {
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        // SAFETY: `self.rt` is valid and `bgra_premul` has `w * h * 4` bytes.
        unsafe {
            self.rt
                .CreateBitmap(
                    D2D_SIZE_U {
                        width: w,
                        height: h,
                    },
                    Some(bgra_premul.as_ptr().cast()),
                    w * 4,
                    &props,
                )
                .ok()
        }
    }

    pub fn get_or_upload_bgra(
        &mut self,
        id: u64,
        w: u32,
        h: u32,
        bgra_premul: &[u8],
    ) -> Option<ID2D1Bitmap> {
        if let Some(bmp) = self.image_bitmaps.get(&id) {
            return Some(bmp);
        }
        let bmp = self.bitmap_from_bgra(w, h, bgra_premul)?;
        self.image_bitmaps.insert(id, bmp.clone());
        Some(bmp)
    }

    pub fn get_or_upload_image(&mut self, id: u64, frame: &DecodedFrame) -> Option<ID2D1Bitmap> {
        self.get_or_upload_bgra(id, frame.width, frame.height, &frame.bgra_premul)
    }

    pub fn draw_bitmap(&self, bmp: &ID2D1Bitmap, x: f32, y: f32, w: f32, h: f32, opacity: f32) {
        let dst = D2D_RECT_F {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        // SAFETY: `self.rt` and `bmp` are valid.
        unsafe {
            self.rt.DrawBitmap(
                bmp,
                Some(&dst),
                opacity,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
    }

    pub fn draw_bitmap_nearest(
        &self,
        bmp: &ID2D1Bitmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        opacity: f32,
    ) {
        let dst = D2D_RECT_F {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        // SAFETY: `self.rt` and `bmp` are valid.
        unsafe {
            self.rt.DrawBitmap(
                bmp,
                Some(&dst),
                opacity,
                D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                None,
            );
        }
    }
}

impl Drop for D2dSurface {
    fn drop(&mut self) {
        self.free_dib();
        if !self.hdc.is_invalid() {
            // SAFETY: `self.hdc` was created by `CreateCompatibleDC`.
            unsafe {
                let _ = DeleteDC(self.hdc);
            }
        }
    }
}
