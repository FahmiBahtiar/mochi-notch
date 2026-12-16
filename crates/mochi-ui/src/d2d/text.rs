use std::collections::HashMap;

use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP,
    IDWriteTextFormat, IDWriteTextLayout,
};
use windows_core::PCWSTR;

use mochi_winrt::native::to_wide;

use super::{D2dFactories, FontKind, HAlign, TextStyle, VAlign};

pub(super) type FormatKey = (u8, u32, bool, u8, u8, bool, bool);

pub(super) struct CachedLayout {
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

pub(super) struct LayoutCache {
    entries: Vec<CachedLayout>,
    index: HashMap<u64, usize>,
    clock: u64,
    cap: usize,
}

impl LayoutCache {
    pub(super) fn new(cap: usize) -> Self {
        Self {
            entries: Vec::with_capacity(cap),
            index: HashMap::with_capacity(cap * 2),
            clock: 0,
            cap: cap.max(1),
        }
    }

    fn hash_key(text: &str, max_w_bits: u32, max_h_bits: u32, style: TextStyle) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mix = |h: &mut u64, b: u8| {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0100_0000_01b3);
        };
        let flags = u8::from(style.semibold)
            | (u8::from(style.tabular) << 1)
            | (u8::from(style.wrap) << 2)
            | (u8::from(style.ellipsis) << 3)
            | (u8::from(style.strikethrough) << 4);
        for b in [
            style.kind as u8,
            style.halign as u8,
            style.valign as u8,
            flags,
        ] {
            mix(&mut h, b);
        }
        for word in [style.size.to_bits(), max_w_bits, max_h_bits] {
            for b in word.to_le_bytes() {
                mix(&mut h, b);
            }
        }
        for &b in text.as_bytes() {
            mix(&mut h, b);
        }
        h
    }

    fn get(
        &mut self,
        hash: u64,
        text: &str,
        max_w_bits: u32,
        max_h_bits: u32,
        style: TextStyle,
    ) -> Option<IDWriteTextLayout> {
        let &idx = self.index.get(&hash)?;
        let e = self.entries.get_mut(idx)?;
        if e.size_bits == style.size.to_bits()
            && e.kind == style.kind as u8
            && e.semibold == style.semibold
            && e.max_w_bits == max_w_bits
            && e.max_h_bits == max_h_bits
            && e.halign == style.halign as u8
            && e.valign == style.valign as u8
            && e.tabular == style.tabular
            && e.wrap == style.wrap
            && e.ellipsis == style.ellipsis
            && e.strikethrough == style.strikethrough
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

impl D2dFactories {
    pub fn create_text_format(
        &self,
        kind: FontKind,
        size: f32,
        semibold: bool,
    ) -> windows_core::Result<IDWriteTextFormat> {
        let family = match kind {
            FontKind::Ui => self.ui_family,
            FontKind::Display => self.display_family,
            FontKind::Num => self.num_family,
            FontKind::Mono => self.mono_family,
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

    pub fn create_text_layout(
        &self,
        text: &str,
        max_w: f32,
        max_h: f32,
        style: TextStyle,
    ) -> windows_core::Result<IDWriteTextLayout> {
        let mw = max_w.max(1.0);
        let mh = max_h.max(1.0);
        let kind_u8 = style.kind as u8;
        let size_bits = style.size.to_bits();
        let mw_bits = mw.to_bits();
        let mh_bits = mh.to_bits();
        let ha_u8 = style.halign as u8;
        let va_u8 = style.valign as u8;
        let cache_hash = if text.len() <= 256 {
            let h = LayoutCache::hash_key(text, mw_bits, mh_bits, style);
            if let Some(hit) = self
                .layout_cache
                .borrow_mut()
                .get(h, text, mw_bits, mh_bits, style)
            {
                return Ok(hit);
            }
            Some(h)
        } else {
            None
        };

        let key: FormatKey = (
            kind_u8,
            size_bits,
            style.semibold,
            ha_u8,
            va_u8,
            style.wrap,
            style.ellipsis,
        );
        let cached_fmt = self.format_cache.borrow_mut().get(&key);
        let fmt = if let Some(cached) = cached_fmt {
            cached
        } else {
            let fmt = self.create_text_format(style.kind, style.size, style.semibold)?;
            // SAFETY: `fmt` is valid.
            unsafe {
                let _ = fmt.SetTextAlignment(match style.halign {
                    HAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                    HAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                    HAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
                });
                let _ = fmt.SetParagraphAlignment(match style.valign {
                    VAlign::Top => DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                    VAlign::Center => DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                });
                let _ = fmt.SetWordWrapping(if style.wrap {
                    DWRITE_WORD_WRAPPING_WRAP
                } else {
                    DWRITE_WORD_WRAPPING_NO_WRAP
                });
                if style.ellipsis {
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
        if style.tabular
            && !utf16.is_empty()
            && let Some(ref typo) = self.tabular_typo
        {
            // SAFETY: `typo` and `layout` are valid.
            unsafe {
                let _ = layout.SetTypography(typo, range);
            }
        }
        if style.strikethrough && !utf16.is_empty() {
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
                semibold: style.semibold,
                max_w_bits: mw_bits,
                max_h_bits: mh_bits,
                halign: ha_u8,
                valign: va_u8,
                tabular: style.tabular,
                wrap: style.wrap,
                ellipsis: style.ellipsis,
                strikethrough: style.strikethrough,
                layout: layout.clone(),
            });
        }
        Ok(layout)
    }

    pub fn measure_text(&self, text: &str, max_w: f32, style: TextStyle) -> (f32, f32) {
        let measure_style = style
            .align(HAlign::Left, VAlign::Top)
            .with_strikethrough(false);
        let Ok(layout) = self.create_text_layout(text, max_w, 10_000.0, measure_style) else {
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
}
