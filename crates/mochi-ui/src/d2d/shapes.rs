use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW,
    D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, ID2D1Geometry,
    ID2D1LinearGradientBrush, ID2D1StrokeStyle,
};
use windows_core::Interface;
use windows_numerics::{Matrix3x2, Vector2};

use super::{D2dFactories, D2dSurface, RectF};
use crate::theme::Color;

pub(super) struct CachedCurve {
    points: Vec<(u32, u32)>,
    baseline_bits: u32,
    fill_geom: ID2D1Geometry,
    stroke_geom: ID2D1Geometry,
}

#[derive(PartialEq, Eq)]
pub(super) struct CachedLinearFill {
    min_y_bits: u32,
    baseline_bits: u32,
    top_rgba: u32,
    bot_rgba: u32,
}

pub(super) type LinearMaskKey = (u32, u32, u32, u32, Vec<(u32, u32)>);

fn pack_color(c: Color) -> u32 {
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u32;
    let a = (c.a.clamp(0.0, 1.0) * 255.0).round() as u32;
    (a << 24) | (r << 16) | (g << 8) | b
}

impl D2dSurface {
    pub fn draw_quad_bezier_styled(
        &self,
        factories: &D2dFactories,
        pts: [(f32, f32); 3],
        c: Color,
        stroke_w: f32,
        stroke_style: Option<&ID2D1StrokeStyle>,
    ) {
        if c.a <= 0.001 {
            return;
        }
        if let Some(geom) = factories.build_quad_bezier_geometry(pts) {
            self.draw_geometry(&geom, c, stroke_w, stroke_style);
        }
    }

    pub fn draw_smooth_curve_with_fill(
        &self,
        factories: &D2dFactories,
        points: &[(f32, f32)],
        baseline_y: f32,
        stroke: (Color, f32),
        fill: (Color, Color),
    ) {
        let (stroke_color, stroke_w) = stroke;
        let (fill_top, fill_bottom) = fill;
        if points.len() < 2 {
            return;
        }
        let min_y = points
            .iter()
            .map(|p| p.1)
            .fold(f32::INFINITY, f32::min)
            .min(baseline_y - 1.0);

        let base_bits = baseline_y.to_bits();
        let cached_geoms = {
            let guard = self.curve_cache.borrow();
            guard.as_ref().and_then(|c| {
                if c.baseline_bits == base_bits
                    && c.points.len() == points.len()
                    && c.points
                        .iter()
                        .zip(points)
                        .all(|(&(cx, cy), &(px, py))| cx == px.to_bits() && cy == py.to_bits())
                {
                    Some((c.fill_geom.clone(), c.stroke_geom.clone()))
                } else {
                    None
                }
            })
        };

        let (fgeom, sgeom) = if let Some(pair) = cached_geoms {
            pair
        } else {
            // SAFETY: `factories.d2d` is valid and `fill_path`/`stroke_path` are newly created geometries.
            let (Ok(fill_path), Ok(stroke_path)) = (unsafe {
                (
                    factories.d2d.CreatePathGeometry(),
                    factories.d2d.CreatePathGeometry(),
                )
            }) else {
                return;
            };
            // SAFETY: `fill_path` and `stroke_path` are valid newly created path geometries.
            let (Ok(fsink), Ok(ssink)) = (unsafe { (fill_path.Open(), stroke_path.Open()) }) else {
                return;
            };
            // SAFETY: Building closed fill path and open stroke path from `points`.
            let closed_ok = unsafe {
                fsink.BeginFigure(
                    Vector2::new(points[0].0, baseline_y),
                    D2D1_FIGURE_BEGIN_FILLED,
                );
                fsink.AddLine(Vector2::new(points[0].0, points[0].1));
                ssink.BeginFigure(
                    Vector2::new(points[0].0, points[0].1),
                    D2D1_FIGURE_BEGIN_HOLLOW,
                );
                for w in points.windows(2) {
                    let p0 = w[0];
                    let p1 = w[1];
                    let mid_x = (p0.0 + p1.0) * 0.5;
                    let seg = D2D1_BEZIER_SEGMENT {
                        point1: Vector2::new(mid_x, p0.1),
                        point2: Vector2::new(mid_x, p1.1),
                        point3: Vector2::new(p1.0, p1.1),
                    };
                    fsink.AddBezier(&seg);
                    ssink.AddBezier(&seg);
                }
                let last = points[points.len() - 1];
                fsink.AddLine(Vector2::new(last.0, baseline_y));
                fsink.EndFigure(D2D1_FIGURE_END_CLOSED);
                ssink.EndFigure(D2D1_FIGURE_END_OPEN);
                fsink.Close().is_ok() && ssink.Close().is_ok()
            };
            if !closed_ok {
                return;
            }
            let (Ok(fg), Ok(sg)) = (
                fill_path.cast::<ID2D1Geometry>(),
                stroke_path.cast::<ID2D1Geometry>(),
            ) else {
                return;
            };
            let pts_key: Vec<(u32, u32)> = points
                .iter()
                .map(|&(x, y)| (x.to_bits(), y.to_bits()))
                .collect();
            *self.curve_cache.borrow_mut() = Some(CachedCurve {
                points: pts_key,
                baseline_bits: base_bits,
                fill_geom: fg.clone(),
                stroke_geom: sg.clone(),
            });
            (fg, sg)
        };

        let fill_key = CachedLinearFill {
            min_y_bits: min_y.to_bits(),
            baseline_bits: base_bits,
            top_rgba: pack_color(fill_top),
            bot_rgba: pack_color(fill_bottom),
        };
        let cached_brush = self.curve_fill_cache.borrow_mut().get(&fill_key);
        let brush = if let Some(b) = cached_brush {
            Some(b)
        } else {
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: D2D1_COLOR_F {
                        r: fill_top.r,
                        g: fill_top.g,
                        b: fill_top.b,
                        a: fill_top.a,
                    },
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: D2D1_COLOR_F {
                        r: fill_bottom.r,
                        g: fill_bottom.g,
                        b: fill_bottom.b,
                        a: fill_bottom.a,
                    },
                },
            ];
            // SAFETY: Creating vertical linear gradient brush for area fill.
            let created = unsafe {
                self.rt
                    .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                    .ok()
                    .and_then(|col| {
                        self.rt
                            .CreateLinearGradientBrush(
                                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                                    startPoint: Vector2::new(0.0, min_y),
                                    endPoint: Vector2::new(0.0, baseline_y),
                                },
                                None,
                                &col,
                            )
                            .ok()
                    })
            };
            if let Some(ref b) = created {
                self.curve_fill_cache
                    .borrow_mut()
                    .insert(fill_key, b.clone());
            }
            created
        };
        if let Some(brush) = brush {
            // SAFETY: `self.rt`, `fgeom`, and `brush` are valid.
            unsafe { self.rt.FillGeometry(&fgeom, &brush, None) };
        }

        self.draw_geometry(
            &sgeom,
            stroke_color,
            stroke_w,
            Some(&factories.round_stroke),
        );
    }

    pub fn draw_svg_icon(
        &self,
        factories: &D2dFactories,
        name: &str,
        pos: (f32, f32),
        size: f32,
        color: Color,
        stroke_w: f32,
    ) -> bool {
        if color.a <= 0.001 || size <= 0.5 {
            return false;
        }
        let Some((geom, filled)) = factories.build_svg_geometry(name) else {
            return false;
        };
        let scale = size / 24.0;
        let mut prev = Matrix3x2::identity();
        // SAFETY: `self.rt` is valid.
        unsafe { self.rt.GetTransform(&raw mut prev) };
        let m = Matrix3x2::scale(scale, scale) * Matrix3x2::translation(pos.0, pos.1) * prev;
        self.set_transform(m);
        if filled {
            self.fill_geometry(&geom, color);
        } else {
            let sw = if stroke_w > 0.0 {
                stroke_w / scale
            } else {
                2.0
            };
            self.draw_geometry(&geom, color, sw, Some(&factories.round_stroke));
        }
        self.set_transform(prev);
        true
    }

    pub fn draw_notch_contour(
        &self,
        geom: &ID2D1Geometry,
        rect: RectF,
        ear: f32,
        color: Color,
        stroke_w: f32,
    ) {
        if color.a <= 0.001 {
            return;
        }
        let mut prev = Matrix3x2::identity();
        // SAFETY: `self.rt` is valid.
        unsafe { self.rt.GetTransform(&raw mut prev) };
        self.push_clip(rect.x - 1.0, 0.5, rect.w + 2.0 * ear + 2.0, rect.h + 1.0);
        self.set_transform(Matrix3x2::translation(rect.x, 0.0) * prev);
        self.draw_geometry(geom, color, stroke_w, None);
        self.set_transform(prev);
        self.pop_clip();
    }

    pub fn fill_sculpted_eye(
        &self,
        factories: &D2dFactories,
        rect: RectF,
        r: f32,
        drop: (f32, f32),
        c: Color,
    ) {
        let RectF { x, y, w, h } = rect;
        let (drop_l, drop_r) = drop;
        if c.a <= 0.001 || w <= 0.5 || h <= 0.5 {
            return;
        }
        let max_drop = drop_l.max(drop_r).clamp(0.0, (h - 1.0).max(0.0));
        let dl = drop_l.clamp(0.0, max_drop);
        let dr = drop_r.clamp(0.0, max_drop);
        let rad = r.min(w * 0.45).min(((h - dl).min(h - dr)) * 0.45).max(0.2);
        let k = 0.552_284_8_f32;
        let kr = rad * (1.0 - k);

        // SAFETY: `factories.d2d` is valid and sink is closed before drawing.
        let Ok(path) = (unsafe { factories.d2d.CreatePathGeometry() }) else {
            return;
        };
        // SAFETY: `path` is valid.
        let Ok(sink) = (unsafe { path.Open() }) else {
            return;
        };
        // SAFETY: Building closed sculpted squircle eye figure.
        unsafe {
            sink.BeginFigure(Vector2::new(x, y + dl + rad), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: Vector2::new(x, y + dl + kr),
                point2: Vector2::new(x + kr, y + dl),
                point3: Vector2::new(x + rad, y + dl),
            });
            sink.AddLine(Vector2::new(x + w - rad, y + dr));
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: Vector2::new(x + w - kr, y + dr),
                point2: Vector2::new(x + w, y + dr + kr),
                point3: Vector2::new(x + w, y + dr + rad),
            });
            sink.AddLine(Vector2::new(x + w, y + h - rad));
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: Vector2::new(x + w, y + h - kr),
                point2: Vector2::new(x + w - kr, y + h),
                point3: Vector2::new(x + w - rad, y + h),
            });
            sink.AddLine(Vector2::new(x + rad, y + h));
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: Vector2::new(x + kr, y + h),
                point2: Vector2::new(x, y + h - kr),
                point3: Vector2::new(x, y + h - rad),
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            if sink.Close().is_err() {
                return;
            }
        }
        if let Ok(geom) = path.cast::<ID2D1Geometry>() {
            self.fill_geometry(&geom, c);
        }
    }

    pub fn fill_crescent_eye(
        &self,
        factories: &D2dFactories,
        cx: f32,
        cy: f32,
        w: f32,
        h: f32,
        c: Color,
    ) {
        if c.a <= 0.001 || w <= 0.5 || h <= 0.5 {
            return;
        }
        let hw = w * 0.5;
        // SAFETY: `factories.d2d` is valid and sink is closed before drawing.
        let Ok(path) = (unsafe { factories.d2d.CreatePathGeometry() }) else {
            return;
        };
        // SAFETY: `path` is valid.
        let Ok(sink) = (unsafe { path.Open() }) else {
            return;
        };
        // SAFETY: Building closed thick crescent eye figure.
        unsafe {
            sink.BeginFigure(
                Vector2::new(cx - hw, cy + h * 0.35),
                D2D1_FIGURE_BEGIN_FILLED,
            );
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: Vector2::new(cx - hw * 0.55, cy - h * 0.65),
                point2: Vector2::new(cx + hw * 0.55, cy - h * 0.65),
                point3: Vector2::new(cx + hw, cy + h * 0.35),
            });
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: Vector2::new(cx + hw * 0.95, cy + h * 0.65),
                point2: Vector2::new(cx + hw * 0.55, cy + h * 0.55),
                point3: Vector2::new(cx + hw * 0.45, cy + h * 0.35),
            });
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: Vector2::new(cx + hw * 0.25, cy - h * 0.05),
                point2: Vector2::new(cx - hw * 0.25, cy - h * 0.05),
                point3: Vector2::new(cx - hw * 0.45, cy + h * 0.35),
            });
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: Vector2::new(cx - hw * 0.55, cy + h * 0.55),
                point2: Vector2::new(cx - hw * 0.95, cy + h * 0.65),
                point3: Vector2::new(cx - hw, cy + h * 0.35),
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            if sink.Close().is_err() {
                return;
            }
        }
        if let Ok(geom) = path.cast::<ID2D1Geometry>() {
            self.fill_geometry(&geom, c);
        }
    }

    pub fn create_linear_mask(
        &self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        stops: &[(f32, f32)],
    ) -> Option<ID2D1LinearGradientBrush> {
        let x0b = x0.to_bits();
        let y0b = y0.to_bits();
        let x1b = x1.to_bits();
        let y1b = y1.to_bits();
        if let Some(brush) = self.linear_mask_cache.borrow_mut().get_by(|k| {
            k.0 == x0b
                && k.1 == y0b
                && k.2 == x1b
                && k.3 == y1b
                && k.4.len() == stops.len()
                && k.4
                    .iter()
                    .zip(stops)
                    .all(|(&(kp, ka), &(sp, sa))| kp == sp.to_bits() && ka == sa.to_bits())
        }) {
            return Some(brush);
        }
        let d2d_stops: Vec<D2D1_GRADIENT_STOP> = stops
            .iter()
            .map(|&(pos, alpha)| D2D1_GRADIENT_STOP {
                position: pos,
                color: D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: alpha,
                },
            })
            .collect();
        // SAFETY: `self.rt` is valid.
        let brush = unsafe {
            let col = self
                .rt
                .CreateGradientStopCollection(&d2d_stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .ok()?;
            self.rt
                .CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: Vector2::new(x0, y0),
                        endPoint: Vector2::new(x1, y1),
                    },
                    None,
                    &col,
                )
                .ok()?
        };
        let key: LinearMaskKey = (
            x0b,
            y0b,
            x1b,
            y1b,
            stops
                .iter()
                .map(|&(p, a)| (p.to_bits(), a.to_bits()))
                .collect(),
        );
        self.linear_mask_cache
            .borrow_mut()
            .insert(key, brush.clone());
        Some(brush)
    }
}
