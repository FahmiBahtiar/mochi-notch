use std::cell::RefCell;
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1DCRenderTarget, ID2D1Layer, ID2D1LinearGradientBrush, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::Gdi::{HBITMAP, HDC, HGDIOBJ};

use super::LruCache;
use super::shapes::{CachedCurve, CachedLinearFill, LinearMaskKey};

mod bitmap;
mod core;
mod export;
mod shapes;
mod text_layer;

type GlassGradientKey = (u32, u32, u32, u32);

pub struct D2dSurface {
    pub rt: ID2D1DCRenderTarget,
    pub(super) hdc: HDC,
    pub(super) hbmp: HBITMAP,
    pub(super) old_obj: HGDIOBJ,
    pub(super) bits: *mut u8,
    pub pixel_w: i32,
    pub pixel_h: i32,
    pub(super) cap_w: i32,
    pub(super) cap_h: i32,
    pub scale: f64,
    pub(super) solid_brush: Option<ID2D1SolidColorBrush>,
    pub(super) shadow_cache: LruCache<(u32, u8), [ID2D1Bitmap; 9]>,
    pub(super) image_bitmaps: LruCache<u64, ID2D1Bitmap>,
    pub(super) linear_mask_cache: RefCell<LruCache<LinearMaskKey, ID2D1LinearGradientBrush>>,
    pub(super) curve_cache: RefCell<Option<CachedCurve>>,
    pub(super) curve_fill_cache: RefCell<LruCache<CachedLinearFill, ID2D1LinearGradientBrush>>,
    pub(super) glass_cache: RefCell<LruCache<GlassGradientKey, ID2D1LinearGradientBrush>>,
    pub(super) layer_pool: Vec<ID2D1Layer>,
    pub(super) active_layers: Vec<Option<ID2D1Layer>>,
}

impl Drop for D2dSurface {
    fn drop(&mut self) {
        self.free_dib();
    }
}
