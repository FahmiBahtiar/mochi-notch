use std::cell::RefCell;
use std::ffi::c_void;

use windows::Win32::Foundation::COLORREF;
use windows::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_FEATURE_LEVEL_DEFAULT, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_RENDER_TARGET_USAGE_NONE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, HDC};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteObject, HBITMAP, HGDIOBJ, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};

use super::super::{D2dFactories, LruCache};
use super::D2dSurface;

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

    pub(super) fn alloc_dib(&mut self, new_cw: i32, new_ch: i32) {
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

    pub(super) fn free_dib(&mut self) {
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
}
