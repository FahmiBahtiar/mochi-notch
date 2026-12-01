use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

use super::D2dSurface;

impl D2dSurface {
    #[expect(clippy::too_many_arguments, reason = "9-slice soft shadow helper")]
    pub fn draw_soft_shadow(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        blur_radius: f64,
        depth: f64,
        opacity: f64,
    ) {
        let pad = blur_radius.ceil();
        let op_key = (opacity * 255.0).round().clamp(0.0, 255.0) as u8;
        let key = (pad as u32, op_key);
        let slices = if let Some(cached) = self.shadow_cache.get(&key) {
            cached
        } else if let Some(built) = self.build_shadow_slices(pad, opacity) {
            self.shadow_cache.insert(key, built.clone());
            built
        } else {
            return;
        };
        let corner = (pad + 20.0) as f32;
        let outer_left = -(pad as f32);
        let outer_top = -(pad as f32) + (depth as f32);
        let outer_w = w + 2.0 * (pad as f32);
        let outer_h = h + 2.0 * (pad as f32);
        let cx = corner.min(outer_w / 2.0);
        let cy = corner.min(outer_h / 2.0);
        let xs = [
            outer_left,
            outer_left + cx,
            outer_left + outer_w - cx,
            outer_left + outer_w,
        ];
        let ys = [
            outer_top,
            outer_top + cy,
            outer_top + outer_h - cy,
            outer_top + outer_h,
        ];
        for row in 0..3 {
            for col in 0..3 {
                if row == 1 && col == 1 {
                    continue;
                }
                // Top-middle edge is either above the DIB (y < 0) or covered by opaque notch fill.
                if row == 0 && col == 1 && y == 0.0 && w >= 40.0 && h >= 26.0 {
                    continue;
                }
                let dx = xs[col] + x;
                let dy = ys[row] + y;
                let dw = xs[col + 1] - xs[col];
                let dh = ys[row + 1] - ys[row];
                if dw > 0.0 && dh > 0.0 {
                    if row == 1 || col == 1 {
                        self.draw_bitmap_nearest(&slices[row * 3 + col], dx, dy, dw, dh, 1.0);
                    } else {
                        self.draw_bitmap(&slices[row * 3 + col], dx, dy, dw, dh, 1.0);
                    }
                }
            }
        }
    }

    fn build_shadow_slices(&self, pad: f64, opacity: f64) -> Option<[ID2D1Bitmap; 9]> {
        const CORNER: usize = 20;
        const MIDDLE: usize = 2;
        let p = pad as usize;
        let corner = p + CORNER;
        let size = 2 * corner + MIDDLE;
        let mut alpha = vec![0.0_f32; size * size];

        let r = CORNER as f32;
        let x0 = p as f32;
        let y0 = p as f32;
        let x1 = (size - p) as f32;
        let y1 = (size - p) as f32;
        for py in 0..size {
            for px in 0..size {
                let fx = px as f32 + 0.5;
                let fy = py as f32 + 0.5;
                let cx = fx.clamp(x0 + r, x1 - r);
                let cy = fy.clamp(y0 + r, y1 - r);
                let dx = fx - cx;
                let dy = fy - cy;
                let dist = (dx * dx + dy * dy).sqrt() - r;
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                alpha[py * size + px] = cov * (opacity as f32);
            }
        }

        let sigma = (pad as f32 / 2.5).max(1.0);
        let k_rad = p.max(1);
        let mut kernel = Vec::with_capacity(2 * k_rad + 1);
        let mut ksum = 0.0_f32;
        for i in -(k_rad as isize)..=(k_rad as isize) {
            let v = (-((i * i) as f32) / (2.0 * sigma * sigma)).exp();
            kernel.push(v);
            ksum += v;
        }
        for v in &mut kernel {
            *v /= ksum;
        }

        let mut tmp = vec![0.0_f32; size * size];
        for y in 0..size {
            for x in 0..size {
                let mut acc = 0.0_f32;
                for (ki, &kv) in kernel.iter().enumerate() {
                    let sx = x as isize + ki as isize - k_rad as isize;
                    if sx >= 0 && (sx as usize) < size {
                        acc += alpha[y * size + sx as usize] * kv;
                    }
                }
                tmp[y * size + x] = acc;
            }
        }
        let mut blurred = vec![0.0_f32; size * size];
        for y in 0..size {
            for x in 0..size {
                let mut acc = 0.0_f32;
                for (ki, &kv) in kernel.iter().enumerate() {
                    let sy = y as isize + ki as isize - k_rad as isize;
                    if sy >= 0 && (sy as usize) < size {
                        acc += tmp[sy as usize * size + x] * kv;
                    }
                }
                blurred[y * size + x] = acc;
            }
        }

        let starts = [0, corner, corner + MIDDLE];
        let lengths = [corner, MIDDLE, corner];
        let mut out: Vec<ID2D1Bitmap> = Vec::with_capacity(9);
        for row in 0..3 {
            for col in 0..3 {
                let sw = lengths[col];
                let sh = lengths[row];
                let mut bgra = vec![0u8; sw * sh * 4];
                for sy in 0..sh {
                    for sx in 0..sw {
                        let a = (blurred[(starts[row] + sy) * size + (starts[col] + sx)] * 255.0)
                            .round()
                            .clamp(0.0, 255.0) as u8;
                        bgra[(sy * sw + sx) * 4 + 3] = if a < 3 { 0 } else { a };
                    }
                }
                out.push(self.bitmap_from_bgra(sw as u32, sh as u32, &bgra)?);
            }
        }
        out.try_into().ok()
    }
}
