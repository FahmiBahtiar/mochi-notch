use std::cell::{Cell, RefCell};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1Bitmap1, ID2D1DCRenderTarget, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1,
    ID2D1Layer, ID2D1LinearGradientBrush, ID2D1RenderTarget, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::Direct3D11::ID3D11Device;
use windows::Win32::Graphics::DirectComposition::{
    IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::IDXGISwapChain1;
use windows::Win32::Graphics::Gdi::{DeleteDC, DeleteObject, HBITMAP, HDC, HGDIOBJ, SelectObject};

use super::LruCache;
use super::shapes::{CachedCurve, LinearMaskKey};

mod bitmap;
mod core;
mod export;
mod shapes;
mod text_layer;

type GlassGradientKey = (u32, u32);

pub(super) struct SoftwareSurface {
    pub(super) dc_rt: ID2D1DCRenderTarget,
    pub(super) hdc: HDC,
    pub(super) hbmp: HBITMAP,
    pub(super) old_obj: HGDIOBJ,
    pub(super) bits: *mut u8,
}

impl SoftwareSurface {
    pub(super) fn free_dib(&mut self) {
        if !self.hbmp.is_invalid() {
            // SAFETY: Restoring previous GDI object and deleting DIB owned by this surface.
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
}

impl Drop for SoftwareSurface {
    fn drop(&mut self) {
        self.free_dib();
        if !self.hdc.is_invalid() {
            // SAFETY: `self.hdc` was created via `CreateCompatibleDC(None)`.
            unsafe {
                let _ = DeleteDC(self.hdc);
            }
            self.hdc = HDC::default();
        }
    }
}

pub(super) struct DirectCompResources {
    pub(super) _d3d_device: ID3D11Device,
    pub(super) _d2d_device: ID2D1Device,
    pub(super) d2d_ctx: ID2D1DeviceContext,
    pub(super) swap_chain: IDXGISwapChain1,
    pub(super) dcomp_device: IDCompositionDevice,
    pub(super) _dcomp_target: IDCompositionTarget,
    pub(super) _dcomp_visual: IDCompositionVisual,
    pub(super) target_bitmap: Option<ID2D1Bitmap1>,
    pub(super) last_window_rect: (i32, i32, i32, i32),
    pub(super) is_hardware: bool,
}

pub(super) struct DirectCompSurface {
    pub(super) hwnd: HWND,
    pub(super) d2d1_factory: ID2D1Factory1,
    pub(super) res: Option<DirectCompResources>,
}

pub(super) enum SurfaceBackend {
    SoftwareDc(SoftwareSurface),
    DirectComp(Box<DirectCompSurface>),
}

pub struct D2dSurface {
    pub rt: ID2D1RenderTarget,
    pub(super) backend: SurfaceBackend,
    pub pixel_w: i32,
    pub pixel_h: i32,
    pub(super) cap_w: i32,
    pub(super) cap_h: i32,
    pub scale: f64,
    pub(super) clipped_to_viewport: Cell<bool>,
    pub(super) solid_brush: Option<ID2D1SolidColorBrush>,
    pub(super) shadow_cache: LruCache<u32, [ID2D1Bitmap; 9]>,
    pub(super) image_bitmaps: LruCache<u64, ID2D1Bitmap>,
    pub(super) linear_mask_cache: RefCell<LruCache<LinearMaskKey, ID2D1LinearGradientBrush>>,
    pub(super) curve_cache: RefCell<LruCache<u64, CachedCurve>>,
    pub(super) glass_cache: RefCell<LruCache<GlassGradientKey, ID2D1LinearGradientBrush>>,
    pub(super) layer_pool: Vec<ID2D1Layer>,
    pub(super) active_layers: Vec<Option<ID2D1Layer>>,
}
