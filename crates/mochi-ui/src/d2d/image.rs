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
