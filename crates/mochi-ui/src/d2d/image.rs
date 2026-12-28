use windows::Win32::Graphics::Imaging::{
    GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant,
    WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnLoad,
};

use mochi_winrt::mochi_media;

use super::D2dFactories;
use crate::theme::{Color, DecodedFrame};

impl D2dFactories {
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

    /// Extracts an accent color directly from an already-decoded PBGRA frame by
    /// subsampling a 12×12 grid, avoiding a redundant second WIC decode pass.
    pub fn extract_accent_from_frame(frame: &DecodedFrame) -> Color {
        let w = frame.width as usize;
        let h = frame.height as usize;
        if w == 0 || h == 0 || frame.bgra_premul.len() < w.saturating_mul(h).saturating_mul(4) {
            let rgb = mochi_media::port::extract_accent_color(&[]);
            return Color::rgb(rgb.r, rgb.g, rgb.b);
        }
        let mut grid = [0u8; 12 * 12 * 4];
        for gy in 0..12 {
            let sy = (gy * h + h / 24) / 12;
            let sy = sy.min(h - 1);
            for gx in 0..12 {
                let sx = (gx * w + w / 24) / 12;
                let sx = sx.min(w - 1);
                let src = (sy * w + sx) * 4;
                let dst = (gy * 12 + gx) * 4;
                grid[dst..dst + 4].copy_from_slice(&frame.bgra_premul[src..src + 4]);
            }
        }
        let rgb = mochi_media::port::extract_accent_color(&grid);
        Color::rgb(rgb.r, rgb.g, rgb.b)
    }
}
