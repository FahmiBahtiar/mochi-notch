use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::Graphics::Direct2D::{
    D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_CUSTOM, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_LINE_JOIN_ROUND, D2D1_STROKE_STYLE_PROPERTIES, D2D1CreateFactory, ID2D1Factory,
    ID2D1Factory1, ID2D1Geometry, ID2D1PathGeometry, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
    DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat,
    IDWriteTypography,
};
use windows::Win32::Graphics::Imaging::{CLSID_WICImagingFactory, IWICImagingFactory};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows_core::{BOOL, Interface, PCWSTR};

use mochi_winrt::native::to_wide;

use super::LruCache;
use super::geometry::{GeomKey3, GeomKey5, GeomKey6};
use super::text::{FormatKey, LayoutCache};

pub struct D2dFactories {
    pub d2d: ID2D1Factory,
    pub d2d1: ID2D1Factory1,
    pub dwrite: IDWriteFactory,
    pub(super) wic: IWICImagingFactory,
    pub round_stroke: ID2D1StrokeStyle,
    pub dashed_stroke: ID2D1StrokeStyle,
    pub(super) ui_family: &'static str,
    pub(super) display_family: &'static str,
    pub(super) num_family: &'static str,
    pub(super) mono_family: &'static str,
    pub(super) tabular_typo: Option<IDWriteTypography>,
    pub(super) format_cache: RefCell<LruCache<FormatKey, IDWriteTextFormat>>,
    pub(super) layout_cache: RefCell<LayoutCache>,
    pub(super) utf16_scratch: RefCell<Vec<u16>>,
    pub(super) notch_cache: RefCell<LruCache<GeomKey3, ID2D1PathGeometry>>,
    pub(super) arc_cache: RefCell<LruCache<GeomKey3, ID2D1PathGeometry>>,
    pub(super) rounded_rect_cache: RefCell<LruCache<GeomKey5, ID2D1Geometry>>,
    pub(super) quad_bezier_cache: RefCell<LruCache<GeomKey6, ID2D1Geometry>>,
    pub(super) svg_cache: RefCell<HashMap<&'static str, (ID2D1Geometry, bool)>>,
}

fn has_font_family(col: Option<&IDWriteFontCollection>, name: &str) -> bool {
    let Some(col) = col else {
        return false;
    };
    let wname = to_wide(name);
    let mut idx = 0u32;
    let mut exists = BOOL(0);
    // SAFETY: `col` is valid and `wname` is NUL-terminated UTF-16.
    unsafe { col.FindFamilyName(PCWSTR(wname.as_ptr()), &raw mut idx, &raw mut exists) }.is_ok()
        && exists.as_bool()
}

impl D2dFactories {
    pub fn new() -> windows_core::Result<Self> {
        // SAFETY: D2D1CreateFactory creates a single-threaded Direct2D 1.1 factory.
        let d2d1: ID2D1Factory1 =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let d2d: ID2D1Factory = d2d1.cast()?;
        // SAFETY: DWriteCreateFactory creates a shared DirectWrite factory.
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        // SAFETY: CoCreateInstance creates the standard WIC imaging factory.
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };

        let mut sys_fonts: Option<IDWriteFontCollection> = None;
        // SAFETY: Querying system font collection for family availability checks.
        let _ = unsafe { dwrite.GetSystemFontCollection(&raw mut sys_fonts, false) };
        let col_ref = sys_fonts.as_ref();
        let ui_family = if has_font_family(col_ref, "Segoe UI Variable Text") {
            "Segoe UI Variable Text"
        } else {
            "Segoe UI"
        };
        let display_family = if has_font_family(col_ref, "Segoe UI Variable Display") {
            "Segoe UI Variable Display"
        } else {
            "Segoe UI"
        };
        let num_family = if has_font_family(col_ref, "Bahnschrift") {
            "Bahnschrift"
        } else {
            display_family
        };
        let mono_family = if has_font_family(col_ref, "Cascadia Mono") {
            "Cascadia Mono"
        } else {
            "Consolas"
        };

        let round_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            ..Default::default()
        };
        // SAFETY: `d2d` is valid.
        let round_stroke = unsafe { d2d.CreateStrokeStyle(&round_props, None)? };

        let dash_props = D2D1_STROKE_STYLE_PROPERTIES {
            dashStyle: D2D1_DASH_STYLE_CUSTOM,
            ..Default::default()
        };
        let dashes = [4.0_f32, 3.0_f32];
        // SAFETY: `d2d` is valid and `dashes` is a valid slice.
        let dashed_stroke = unsafe { d2d.CreateStrokeStyle(&dash_props, Some(&dashes))? };

        // SAFETY: Creating shared tabular-figures typography object.
        let tabular_typo = unsafe { dwrite.CreateTypography() }.ok().inspect(|typo| {
            let feat = DWRITE_FONT_FEATURE {
                nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                parameter: 1,
            };
            // SAFETY: `typo` is valid.
            unsafe {
                let _ = typo.AddFontFeature(feat);
            }
        });

        Ok(Self {
            d2d,
            d2d1,
            dwrite,
            wic,
            round_stroke,
            dashed_stroke,
            ui_family,
            display_family,
            num_family,
            mono_family,
            tabular_typo,
            format_cache: RefCell::new(LruCache::new(64)),
            layout_cache: RefCell::new(LayoutCache::new(256)),
            utf16_scratch: RefCell::new(Vec::with_capacity(128)),
            notch_cache: RefCell::new(LruCache::new(16)),
            arc_cache: RefCell::new(LruCache::new(32)),
            rounded_rect_cache: RefCell::new(LruCache::new(32)),
            quad_bezier_cache: RefCell::new(LruCache::new(32)),
            svg_cache: RefCell::new(HashMap::with_capacity(96)),
        })
    }

    pub fn create_dashed_stroke(&self, dash_offset: f32) -> Option<ID2D1StrokeStyle> {
        let props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            dashStyle: D2D1_DASH_STYLE_CUSTOM,
            dashOffset: dash_offset,
            ..Default::default()
        };
        let dashes = [5.0_f32, 4.0_f32];
        // SAFETY: `self.d2d` is valid and `dashes` is a valid slice.
        unsafe { self.d2d.CreateStrokeStyle(&props, Some(&dashes)) }.ok()
    }
}
