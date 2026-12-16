use super::D2dSurface;
use std::path::Path;

impl D2dSurface {
    pub fn save_trimmed_png(&self, path: &Path) -> Result<(), String> {
        if self.bits.is_null() || self.pixel_w <= 0 || self.pixel_h <= 0 {
            return Err("empty surface".to_string());
        }
        let w = self.pixel_w as usize;
        let h = self.pixel_h as usize;
        let stride = self.cap_w as usize;
        // SAFETY: `self.bits` points to `stride * cap_h * 4` bytes of DIB memory.
        let bgra =
            unsafe { std::slice::from_raw_parts(self.bits, stride * (self.cap_h as usize) * 4) };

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

        let mut rgba = vec![0u8; cw * ch * 4];
        for row in 0..ch {
            for col in 0..cw {
                let si = ((y0 + row) * stride + (x0 + col)) * 4;
                let di = (row * cw + col) * 4;
                let b = bgra[si];
                let g = bgra[si + 1];
                let r = bgra[si + 2];
                let a = bgra[si + 3];
                if a == 0 {
                    rgba[di..di + 4].fill(0);
                } else if a == 255 {
                    rgba[di] = r;
                    rgba[di + 1] = g;
                    rgba[di + 2] = b;
                    rgba[di + 3] = 255;
                } else {
                    let af = f32::from(a) / 255.0;
                    rgba[di] = (f32::from(r) / af).round().clamp(0.0, 255.0) as u8;
                    rgba[di + 1] = (f32::from(g) / af).round().clamp(0.0, 255.0) as u8;
                    rgba[di + 2] = (f32::from(b) / af).round().clamp(0.0, 255.0) as u8;
                    rgba[di + 3] = a;
                }
            }
        }

        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), cw as u32, ch as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&rgba).map_err(|e| e.to_string())?;
        Ok(())
    }
}
