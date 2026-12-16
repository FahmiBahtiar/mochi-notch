use super::D2dSurface;
use crate::theme::DecodedFrame;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
    D2D1_BITMAP_PROPERTIES, ID2D1Bitmap,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

impl D2dSurface {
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
