use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_CAP_STYLE_ROUND,
    D2D1_DASH_STYLE_CUSTOM, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_LINE_JOIN_ROUND,
    D2D1_QUADRATIC_BEZIER_SEGMENT, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1CreateFactory, ID2D1Factory, ID2D1Geometry,
    ID2D1PathGeometry, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP,
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout, IDWriteTypography,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeMedianCut,
    WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows_core::{Interface, PCWSTR};
use windows_numerics::Vector2;

use mochi_winrt::mochi_media;
use mochi_winrt::native::to_wide;

use super::{FontKind, HAlign, LruCache, VAlign};
use crate::theme::{Color, DecodedFrame};

type FormatKey = (u8, u32, bool, u8, u8, bool, bool);
type GeomKey3 = (u32, u32, u32);
type GeomKey5 = (u32, u32, u32, u32, u32);
type GeomKey6 = (u32, u32, u32, u32, u32, u32);

struct CachedLayout {
    hash: u64,
    last_used: u64,
    text: String,
    kind: u8,
    size_bits: u32,
    semibold: bool,
    max_w_bits: u32,
    max_h_bits: u32,
    halign: u8,
    valign: u8,
    tabular: bool,
    wrap: bool,
    ellipsis: bool,
    strikethrough: bool,
    layout: IDWriteTextLayout,
}

struct LayoutCache {
    entries: Vec<CachedLayout>,
    index: HashMap<u64, usize>,
    clock: u64,
    cap: usize,
}

impl LayoutCache {
    fn new(cap: usize) -> Self {
        Self {
            entries: Vec::with_capacity(cap),
            index: HashMap::with_capacity(cap * 2),
            clock: 0,
            cap: cap.max(1),
        }
    }

    #[expect(clippy::too_many_arguments, reason = "layout cache key hash")]
    fn hash_key(
        text: &str,
        kind: u8,
        size_bits: u32,
        semibold: bool,
        max_w_bits: u32,
        max_h_bits: u32,
        halign: u8,
        valign: u8,
        tabular: bool,
        wrap: bool,
        ellipsis: bool,
        strikethrough: bool,
    ) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mix = |h: &mut u64, b: u8| {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0100_0000_01b3);
        };
        let flags = u8::from(semibold)
            | (u8::from(tabular) << 1)
            | (u8::from(wrap) << 2)
            | (u8::from(ellipsis) << 3)
            | (u8::from(strikethrough) << 4);
        for b in [kind, halign, valign, flags] {
            mix(&mut h, b);
        }
        for word in [size_bits, max_w_bits, max_h_bits] {
            for b in word.to_le_bytes() {
                mix(&mut h, b);
            }
        }
        for &b in text.as_bytes() {
            mix(&mut h, b);
        }
        h
    }

    #[expect(clippy::too_many_arguments, reason = "layout cache lookup")]
    fn get(
        &mut self,
        hash: u64,
        text: &str,
        kind: u8,
        size_bits: u32,
        semibold: bool,
        max_w_bits: u32,
        max_h_bits: u32,
        halign: u8,
        valign: u8,
        tabular: bool,
        wrap: bool,
        ellipsis: bool,
        strikethrough: bool,
    ) -> Option<IDWriteTextLayout> {
        let &idx = self.index.get(&hash)?;
        let e = self.entries.get_mut(idx)?;
        if e.size_bits == size_bits
            && e.kind == kind
            && e.semibold == semibold
            && e.max_w_bits == max_w_bits
            && e.max_h_bits == max_h_bits
            && e.halign == halign
            && e.valign == valign
            && e.tabular == tabular
            && e.wrap == wrap
            && e.ellipsis == ellipsis
            && e.strikethrough == strikethrough
            && e.text == text
        {
            self.clock = self.clock.wrapping_add(1);
            e.last_used = self.clock;
            Some(e.layout.clone())
        } else {
            None
        }
    }

    fn insert(&mut self, mut entry: CachedLayout) {
        self.clock = self.clock.wrapping_add(1);
        entry.last_used = self.clock;
        let hash = entry.hash;
        if self.entries.len() < self.cap {
            let idx = self.entries.len();
            self.entries.push(entry);
            self.index.insert(hash, idx);
        } else if let Some((evict_idx, _)) = self
            .entries
            .iter()
            .enumerate()
            .min_by_key(|(_, e)| e.last_used)
        {
            let old_hash = self.entries[evict_idx].hash;
            if self.index.get(&old_hash) == Some(&evict_idx) {
                self.index.remove(&old_hash);
            }
            self.entries[evict_idx] = entry;
            self.index.insert(hash, evict_idx);
        }
    }
}

pub struct D2dFactories {
    pub d2d: ID2D1Factory,
    pub dwrite: IDWriteFactory,
    pub wic: IWICImagingFactory,
    pub round_stroke: ID2D1StrokeStyle,
    pub dashed_stroke: ID2D1StrokeStyle,
    pub pointer_geom: ID2D1PathGeometry,
    pub unit_sparkle_geom: ID2D1PathGeometry,
    tabular_typo: Option<IDWriteTypography>,
    format_cache: RefCell<LruCache<FormatKey, IDWriteTextFormat>>,
    layout_cache: RefCell<LayoutCache>,
    utf16_scratch: RefCell<Vec<u16>>,
    notch_cache: RefCell<LruCache<GeomKey3, ID2D1PathGeometry>>,
    arc_cache: RefCell<LruCache<GeomKey3, ID2D1PathGeometry>>,
    rounded_rect_cache: RefCell<LruCache<GeomKey5, ID2D1Geometry>>,
    quad_bezier_cache: RefCell<LruCache<GeomKey6, ID2D1Geometry>>,
}

impl D2dFactories {
    pub fn new() -> windows_core::Result<Self> {
        // SAFETY: D2D1CreateFactory creates a single-threaded Direct2D factory.
        let d2d: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        // SAFETY: DWriteCreateFactory creates a shared DirectWrite factory.
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        // SAFETY: CoCreateInstance creates the standard WIC imaging factory.
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };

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

        let pointer_geom = build_pointer_geometry(&d2d)?;
        let unit_sparkle_geom = build_unit_sparkle_geometry(&d2d)?;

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
            dwrite,
            wic,
            round_stroke,
            dashed_stroke,
            pointer_geom,
            unit_sparkle_geom,
            tabular_typo,
            format_cache: RefCell::new(LruCache::new(64)),
            layout_cache: RefCell::new(LayoutCache::new(256)),
            utf16_scratch: RefCell::new(Vec::with_capacity(128)),
            notch_cache: RefCell::new(LruCache::new(16)),
            arc_cache: RefCell::new(LruCache::new(32)),
            rounded_rect_cache: RefCell::new(LruCache::new(32)),
            quad_bezier_cache: RefCell::new(LruCache::new(32)),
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

    pub fn create_text_format(
        &self,
        kind: FontKind,
        size: f32,
        semibold: bool,
    ) -> windows_core::Result<IDWriteTextFormat> {
        let family = match kind {
            FontKind::Ui => "Segoe UI Variable Text",
            FontKind::Display => "Segoe UI Variable Display",
            FontKind::Icon => "Segoe Fluent Icons",
        };
        let wfamily = to_wide(family);
        let wlocale = to_wide("en-US");
        let weight = if semibold {
            DWRITE_FONT_WEIGHT_SEMI_BOLD
        } else {
            DWRITE_FONT_WEIGHT_NORMAL
        };
        // SAFETY: `dwrite` is valid and strings are NUL-terminated UTF-16.
        unsafe {
            self.dwrite.CreateTextFormat(
                PCWSTR(wfamily.as_ptr()),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                PCWSTR(wlocale.as_ptr()),
            )
        }
    }

    #[expect(clippy::too_many_arguments, reason = "DirectWrite layout helper")]
    pub fn create_text_layout(
        &self,
        text: &str,
        kind: FontKind,
        size: f32,
        semibold: bool,
        max_w: f32,
        max_h: f32,
        halign: HAlign,
        valign: VAlign,
        tabular: bool,
        wrap: bool,
        ellipsis: bool,
        strikethrough: bool,
    ) -> windows_core::Result<IDWriteTextLayout> {
        let mw = max_w.max(1.0);
        let mh = max_h.max(1.0);
        let kind_u8 = kind as u8;
        let size_bits = size.to_bits();
        let mw_bits = mw.to_bits();
        let mh_bits = mh.to_bits();
        let ha_u8 = halign as u8;
        let va_u8 = valign as u8;
        let cache_hash = if text.len() <= 256 {
            let h = LayoutCache::hash_key(
                text,
                kind_u8,
                size_bits,
                semibold,
                mw_bits,
                mh_bits,
                ha_u8,
                va_u8,
                tabular,
                wrap,
                ellipsis,
                strikethrough,
            );
            if let Some(hit) = self.layout_cache.borrow_mut().get(
                h,
                text,
                kind_u8,
                size_bits,
                semibold,
                mw_bits,
                mh_bits,
                ha_u8,
                va_u8,
                tabular,
                wrap,
                ellipsis,
                strikethrough,
            ) {
                return Ok(hit);
            }
            Some(h)
        } else {
            None
        };

        let key: FormatKey = (kind_u8, size_bits, semibold, ha_u8, va_u8, wrap, ellipsis);
        let cached_fmt = self.format_cache.borrow_mut().get(&key);
        let fmt = if let Some(cached) = cached_fmt {
            cached
        } else {
            let fmt = self.create_text_format(kind, size, semibold)?;
            // SAFETY: `fmt` is valid.
            unsafe {
                let _ = fmt.SetTextAlignment(match halign {
                    HAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                    HAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                    HAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
                });
                let _ = fmt.SetParagraphAlignment(match valign {
                    VAlign::Top => DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                    VAlign::Center => DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                });
                let _ = fmt.SetWordWrapping(if wrap {
                    DWRITE_WORD_WRAPPING_WRAP
                } else {
                    DWRITE_WORD_WRAPPING_NO_WRAP
                });
                if ellipsis {
                    let trim = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    if let Ok(sign) = self.dwrite.CreateEllipsisTrimmingSign(&fmt) {
                        let _ = fmt.SetTrimming(&trim, &sign);
                    }
                }
            }
            self.format_cache.borrow_mut().insert(key, fmt.clone());
            fmt
        };
        let mut utf16 = self.utf16_scratch.borrow_mut();
        utf16.clear();
        utf16.extend(text.encode_utf16());
        // SAFETY: `dwrite` and `fmt` are valid.
        let layout = unsafe { self.dwrite.CreateTextLayout(&utf16, &fmt, mw, mh)? };
        let range = DWRITE_TEXT_RANGE {
            startPosition: 0,
            length: utf16.len() as u32,
        };
        if tabular
            && !utf16.is_empty()
            && let Some(ref typo) = self.tabular_typo
        {
            // SAFETY: `typo` and `layout` are valid.
            unsafe {
                let _ = layout.SetTypography(typo, range);
            }
        }
        if strikethrough && !utf16.is_empty() {
            // SAFETY: `layout` is valid.
            unsafe {
                let _ = layout.SetStrikethrough(true, range);
            }
        }
        drop(utf16);
        if let Some(hash) = cache_hash {
            self.layout_cache.borrow_mut().insert(CachedLayout {
                hash,
                last_used: 0,
                text: text.to_string(),
                kind: kind_u8,
                size_bits,
                semibold,
                max_w_bits: mw_bits,
                max_h_bits: mh_bits,
                halign: ha_u8,
                valign: va_u8,
                tabular,
                wrap,
                ellipsis,
                strikethrough,
                layout: layout.clone(),
            });
        }
        Ok(layout)
    }

    #[expect(clippy::too_many_arguments, reason = "DirectWrite measure helper")]
    pub fn measure_text(
        &self,
        text: &str,
        kind: FontKind,
        size: f32,
        semibold: bool,
        tabular: bool,
        max_w: f32,
        wrap: bool,
    ) -> (f32, f32) {
        let Ok(layout) = self.create_text_layout(
            text,
            kind,
            size,
            semibold,
            max_w,
            10_000.0,
            HAlign::Left,
            VAlign::Top,
            tabular,
            wrap,
            false,
            false,
        ) else {
            return (0.0, 0.0);
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: `layout` is valid.
        if unsafe { layout.GetMetrics(&raw mut metrics) }.is_ok() {
            (metrics.widthIncludingTrailingWhitespace, metrics.height)
        } else {
            (0.0, 0.0)
        }
    }

    pub fn build_notch_geometry(
        &self,
        width: f64,
        height: f64,
        radius: f64,
    ) -> Option<ID2D1PathGeometry> {
        let w = (if width.is_finite() { width } else { 120.0 }).max(24.0) as f32;
        let h = (if height.is_finite() { height } else { 30.0 }).max(14.0) as f32;
        let r = (if radius.is_finite() { radius } else { 15.0 })
            .clamp(0.0, f64::from(w.min(h)) / 2.0) as f32;
        let key = (w.to_bits(), h.to_bits(), r.to_bits());
        if let Some(geom) = self.notch_cache.borrow_mut().get(&key) {
            return Some(geom);
        }
        let e = 8.0_f32;
        let ear_h = 6.0_f32;

        // SAFETY: `d2d` is valid.
        let path = unsafe { self.d2d.CreatePathGeometry() }.ok()?;
        // SAFETY: `path` is valid and sink is closed before returning.
        let sink = unsafe { path.Open() }.ok()?;
        // SAFETY: Drawing closed notch figure matching MainWindow.BuildNotchGeometry.
        unsafe {
            sink.BeginFigure(Vector2::new(0.0, 0.0), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(Vector2::new(w + 2.0 * e, 0.0));
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: Vector2::new(w + e + 0.55 * e, 0.0),
                point2: Vector2::new(w + e, 0.45 * ear_h),
                point3: Vector2::new(w + e, ear_h),
            });
            sink.AddLine(Vector2::new(w + e, h - r));
            if r > 0.01 {
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: Vector2::new(w + e - r, h),
                    size: D2D_SIZE_F {
                        width: r,
                        height: r,
                    },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
            }
            sink.AddLine(Vector2::new(e + r, h));
            if r > 0.01 {
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: Vector2::new(e, h - r),
                    size: D2D_SIZE_F {
                        width: r,
                        height: r,
                    },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
            }
            sink.AddLine(Vector2::new(e, ear_h));
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: Vector2::new(e, 0.45 * ear_h),
                point2: Vector2::new(0.45 * e, 0.0),
                point3: Vector2::new(0.0, 0.0),
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            let _ = sink.Close();
        }
        self.notch_cache.borrow_mut().insert(key, path.clone());
        Some(path)
    }

    pub fn build_arc_geometry(
        &self,
        progress: f64,
        size: f32,
        stroke: f32,
    ) -> Option<ID2D1PathGeometry> {
        let p = progress.clamp(0.0, 0.9999);
        if p <= 0.0 {
            return None;
        }
        let key = ((p as f32).to_bits(), size.to_bits(), stroke.to_bits());
        if let Some(geom) = self.arc_cache.borrow_mut().get(&key) {
            return Some(geom);
        }
        let radius = (size - stroke) / 2.0;
        let center = size / 2.0;
        let angle = (p * 2.0 * std::f64::consts::PI) as f32;
        let start = Vector2::new(center, center - radius);
        let end = Vector2::new(center + radius * angle.sin(), center - radius * angle.cos());
        // SAFETY: `d2d` is valid.
        let path = unsafe { self.d2d.CreatePathGeometry() }.ok()?;
        // SAFETY: `path` is valid.
        let sink = unsafe { path.Open() }.ok()?;
        // SAFETY: Drawing clockwise arc from 12 o'clock.
        unsafe {
            sink.BeginFigure(start, D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: end,
                size: D2D_SIZE_F {
                    width: radius,
                    height: radius,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if p > 0.5 {
                    D2D1_ARC_SIZE_LARGE
                } else {
                    D2D1_ARC_SIZE_SMALL
                },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            let _ = sink.Close();
        }
        self.arc_cache.borrow_mut().insert(key, path.clone());
        Some(path)
    }

    pub fn build_rounded_rect_geometry(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
    ) -> Option<ID2D1Geometry> {
        let key = (
            x.to_bits(),
            y.to_bits(),
            w.to_bits(),
            h.to_bits(),
            r.to_bits(),
        );
        if let Some(geom) = self.rounded_rect_cache.borrow_mut().get(&key) {
            return Some(geom);
        }
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: r,
            radiusY: r,
        };
        // SAFETY: `self.d2d` is valid.
        let g = unsafe { self.d2d.CreateRoundedRectangleGeometry(&rr) }.ok()?;
        let geom: ID2D1Geometry = g.cast().ok()?;
        self.rounded_rect_cache
            .borrow_mut()
            .insert(key, geom.clone());
        Some(geom)
    }

    pub fn build_quad_bezier_geometry(
        &self,
        x0: f32,
        y0: f32,
        cx: f32,
        cy: f32,
        x1: f32,
        y1: f32,
    ) -> Option<ID2D1Geometry> {
        let key: GeomKey6 = (
            x0.to_bits(),
            y0.to_bits(),
            cx.to_bits(),
            cy.to_bits(),
            x1.to_bits(),
            y1.to_bits(),
        );
        if let Some(geom) = self.quad_bezier_cache.borrow_mut().get(&key) {
            return Some(geom);
        }
        // SAFETY: `self.d2d` is valid and sink is closed before returning.
        let path = unsafe { self.d2d.CreatePathGeometry() }.ok()?;
        // SAFETY: `path` is valid.
        let sink = unsafe { path.Open() }.ok()?;
        let c1x = x0 + (2.0 / 3.0) * (cx - x0);
        let c1y = y0 + (2.0 / 3.0) * (cy - y0);
        let c2x = x1 + (2.0 / 3.0) * (cx - x1);
        let c2y = y1 + (2.0 / 3.0) * (cy - y1);
        // SAFETY: Building single open cubic Bezier figure.
        unsafe {
            sink.BeginFigure(Vector2::new(x0, y0), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: Vector2::new(c1x, c1y),
                point2: Vector2::new(c2x, c2y),
                point3: Vector2::new(x1, y1),
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            if sink.Close().is_err() {
                return None;
            }
        }
        let geom: ID2D1Geometry = path.cast().ok()?;
        self.quad_bezier_cache
            .borrow_mut()
            .insert(key, geom.clone());
        Some(geom)
    }

    pub fn decode_image_bytes(&self, bytes: &[u8]) -> Option<DecodedFrame> {
        self.decode_thumbnail_bytes(bytes, 0)
    }

    pub fn decode_thumbnail_bytes(&self, bytes: &[u8], max_dim: u32) -> Option<DecodedFrame> {
        // SAFETY: Creating WIC stream and decoder from memory slice.
        unsafe {
            let stream = self.wic.CreateStream().ok()?;
            stream.InitializeFromMemory(bytes).ok()?;
            let decoder = self
                .wic
                .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
                .ok()?;
            let frame = decoder.GetFrame(0).ok()?;
            let mut w = 0u32;
            let mut h = 0u32;
            frame.GetSize(&raw mut w, &raw mut h).ok()?;
            if w == 0 || h == 0 || w > 16384 || h > 16384 {
                return None;
            }
            let effective_max = if max_dim > 0 { max_dim.min(4096) } else { 4096 };
            let (tw, th) = if w > effective_max || h > effective_max {
                if w >= h {
                    (
                        effective_max,
                        ((u64::from(h) * u64::from(effective_max)) / u64::from(w)).max(1) as u32,
                    )
                } else {
                    (
                        ((u64::from(w) * u64::from(effective_max)) / u64::from(h)).max(1) as u32,
                        effective_max,
                    )
                }
            } else {
                (w, h)
            };
            let stride = tw.checked_mul(4)?;
            let buf_len = usize::try_from(stride.checked_mul(th)?).ok()?;
            let conv = self.wic.CreateFormatConverter().ok()?;
            if tw != w || th != h {
                let scaler = self.wic.CreateBitmapScaler().ok()?;
                scaler
                    .Initialize(&frame, tw, th, WICBitmapInterpolationModeFant)
                    .ok()?;
                conv.Initialize(
                    &scaler,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeMedianCut,
                )
                .ok()?;
            } else {
                conv.Initialize(
                    &frame,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeMedianCut,
                )
                .ok()?;
            }
            let mut bgra = vec![0u8; buf_len];
            conv.CopyPixels(std::ptr::null(), stride, &mut bgra).ok()?;
            Some(DecodedFrame {
                width: tw,
                height: th,
                bgra_premul: bgra,
            })
        }
    }

    pub fn extract_accent_from_bytes(&self, bytes: &[u8]) -> Color {
        // SAFETY: Scaling image to 12x12 PBGRA via WIC and passing to mochi_media.
        let scaled = unsafe {
            (|| -> Option<Vec<u8>> {
                let stream = self.wic.CreateStream().ok()?;
                stream.InitializeFromMemory(bytes).ok()?;
                let decoder = self
                    .wic
                    .CreateDecoderFromStream(
                        &stream,
                        std::ptr::null(),
                        WICDecodeMetadataCacheOnLoad,
                    )
                    .ok()?;
                let frame = decoder.GetFrame(0).ok()?;
                let scaler = self.wic.CreateBitmapScaler().ok()?;
                scaler
                    .Initialize(&frame, 12, 12, WICBitmapInterpolationModeFant)
                    .ok()?;
                let conv = self.wic.CreateFormatConverter().ok()?;
                conv.Initialize(
                    &scaler,
                    &GUID_WICPixelFormat32bppPBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeMedianCut,
                )
                .ok()?;
                let mut bgra = vec![0u8; 12 * 12 * 4];
                conv.CopyPixels(std::ptr::null(), 12 * 4, &mut bgra).ok()?;
                Some(bgra)
            })()
        };
        let rgb = mochi_media::port::extract_accent_color(scaled.as_deref().unwrap_or(&[]));
        Color::rgb(rgb.r, rgb.g, rgb.b)
    }
}

fn build_pointer_geometry(d2d: &ID2D1Factory) -> windows_core::Result<ID2D1PathGeometry> {
    // SAFETY: `d2d` is valid.
    let path = unsafe { d2d.CreatePathGeometry()? };
    // SAFETY: `path` is valid and sink is closed before returning.
    let sink = unsafe { path.Open()? };
    // SAFETY: Building normalized 24x24 geometric cursor arrow polygon.
    unsafe {
        sink.BeginFigure(Vector2::new(5.0, 3.0), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLine(Vector2::new(20.0, 11.0));
        sink.AddLine(Vector2::new(13.0, 13.2));
        sink.AddLine(Vector2::new(10.5, 20.5));
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
    }
    Ok(path)
}

fn build_unit_sparkle_geometry(d2d: &ID2D1Factory) -> windows_core::Result<ID2D1PathGeometry> {
    // SAFETY: `d2d` is valid.
    let path = unsafe { d2d.CreatePathGeometry()? };
    // SAFETY: `path` is valid and sink is closed before returning.
    let sink = unsafe { path.Open()? };
    let w = 0.22_f32;
    // SAFETY: Building unit-radius 4-point curved sparkle figure.
    unsafe {
        sink.BeginFigure(Vector2::new(0.0, -1.0), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
            point1: Vector2::new(w, -w),
            point2: Vector2::new(1.0, 0.0),
        });
        sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
            point1: Vector2::new(w, w),
            point2: Vector2::new(0.0, 1.0),
        });
        sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
            point1: Vector2::new(-w, w),
            point2: Vector2::new(-1.0, 0.0),
        });
        sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
            point1: Vector2::new(-w, -w),
            point2: Vector2::new(0.0, -1.0),
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
    }
    Ok(path)
}
