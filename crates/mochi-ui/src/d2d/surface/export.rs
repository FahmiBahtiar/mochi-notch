use std::path::Path;

use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    IWICImagingFactory, WICBitmapEncoderNoCache,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows_core::PCWSTR;

use mochi_winrt::native::to_wide;

use super::D2dSurface;

impl D2dSurface {
    /// Trims transparent borders and writes the surface to a PNG file via Windows WIC.
    pub fn save_trimmed_png(&self, path: &Path) -> Result<(), String> {
        let bits = self.software_bits();
        if bits.is_null() || self.pixel_w <= 0 || self.pixel_h <= 0 {
            return Err("empty surface".to_string());
        }
        let w = self.pixel_w as usize;
        let h = self.pixel_h as usize;
        let stride = self.cap_w as usize;
        // SAFETY: `bits` points to `stride * cap_h * 4` bytes of DIB memory.
        let bgra = unsafe { std::slice::from_raw_parts(bits, stride * (self.cap_h as usize) * 4) };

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

        let mut straight_bgra = vec![0u8; cw * ch * 4];
        for row in 0..ch {
            for col in 0..cw {
                let si = ((y0 + row) * stride + (x0 + col)) * 4;
                let di = (row * cw + col) * 4;
                let b = bgra[si];
                let g = bgra[si + 1];
                let r = bgra[si + 2];
                let a = bgra[si + 3];
                if a == 0 {
                    straight_bgra[di..di + 4].fill(0);
                } else if a == 255 {
                    straight_bgra[di] = b;
                    straight_bgra[di + 1] = g;
                    straight_bgra[di + 2] = r;
                    straight_bgra[di + 3] = 255;
                } else {
                    let af = f32::from(a) / 255.0;
                    straight_bgra[di] = (f32::from(b) / af).round().clamp(0.0, 255.0) as u8;
                    straight_bgra[di + 1] = (f32::from(g) / af).round().clamp(0.0, 255.0) as u8;
                    straight_bgra[di + 2] = (f32::from(r) / af).round().clamp(0.0, 255.0) as u8;
                    straight_bgra[di + 3] = a;
                }
            }
        }

        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let path_w = to_wide(&path.to_string_lossy());
        let out_stride = u32::try_from(cw.checked_mul(4).ok_or("stride overflow")?)
            .map_err(|e| e.to_string())?;

        // SAFETY: COM is initialized on the UI/test thread; WIC encodes `straight_bgra` directly to PNG.
        unsafe {
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| e.to_string())?;
            let stream = wic.CreateStream().map_err(|e| e.to_string())?;
            stream
                .InitializeFromFilename(PCWSTR(path_w.as_ptr()), GENERIC_WRITE.0)
                .map_err(|e| e.to_string())?;
            let encoder = wic
                .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
                .map_err(|e| e.to_string())?;
            encoder
                .Initialize(&stream, WICBitmapEncoderNoCache)
                .map_err(|e| e.to_string())?;
            let mut frame = None;
            encoder
                .CreateNewFrame(&raw mut frame, std::ptr::null_mut())
                .map_err(|e| e.to_string())?;
            let frame = frame.ok_or_else(|| "WIC CreateNewFrame returned null".to_string())?;
            frame.Initialize(None).map_err(|e| e.to_string())?;
            frame
                .SetSize(cw as u32, ch as u32)
                .map_err(|e| e.to_string())?;
            let mut fmt = GUID_WICPixelFormat32bppBGRA;
            frame
                .SetPixelFormat(&raw mut fmt)
                .map_err(|e| e.to_string())?;
            frame
                .WritePixels(ch as u32, out_stride, &straight_bgra)
                .map_err(|e| e.to_string())?;
            frame.Commit().map_err(|e| e.to_string())?;
            encoder.Commit().map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
