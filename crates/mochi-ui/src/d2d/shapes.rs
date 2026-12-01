use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, ID2D1Geometry,
    ID2D1LinearGradientBrush, ID2D1RadialGradientBrush, ID2D1StrokeStyle,
};
use windows_core::Interface;
use windows_numerics::{Matrix3x2, Vector2};

use super::{D2dFactories, D2dSurface};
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

pub(super) type RadialBrushKey = (u32, u32, u32, u32, u32, u32);
pub(super) type LinearMaskKey = (u32, u32, u32, u32, Vec<(u32, u32)>);

fn pack_color(c: Color) -> u32 {
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u32;
    let a = (c.a.clamp(0.0, 1.0) * 255.0).round() as u32;
    (a << 24) | (r << 16) | (g << 8) | b
}

impl D2dSurface {
    #[expect(
        clippy::too_many_arguments,
        reason = "Direct2D quadratic Bezier curve helper"
    )]
    pub fn draw_quad_bezier(
        &self,
        factories: &D2dFactories,
        x0: f32,
        y0: f32,
        cx: f32,
        cy: f32,
        x1: f32,
        y1: f32,
        c: Color,
        stroke_w: f32,
    ) {
        self.draw_quad_bezier_styled(
            factories,
            x0,
            y0,
            cx,
            cy,
            x1,
            y1,
            c,
            stroke_w,
            Some(&factories.round_stroke),
        );
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Direct2D styled quadratic Bezier curve helper"
    )]
    pub fn draw_quad_bezier_styled(
        &self,
        factories: &D2dFactories,
        x0: f32,
        y0: f32,
        cx: f32,
        cy: f32,
        x1: f32,
        y1: f32,
        c: Color,
        stroke_w: f32,
        stroke_style: Option<&ID2D1StrokeStyle>,
    ) {
        if c.a <= 0.001 {
            return;
        }
        if let Some(geom) = factories.build_quad_bezier_geometry(x0, y0, cx, cy, x1, y1) {
            self.draw_geometry(&geom, c, stroke_w, stroke_style);
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Direct2D smooth Bezier curve with vertical gradient fill"
    )]
    pub fn draw_smooth_curve_with_fill(
        &self,
        factories: &D2dFactories,
        points: &[(f32, f32)],
        baseline_y: f32,
        stroke_color: Color,
        stroke_w: f32,
        fill_top: Color,
        fill_bottom: Color,
    ) {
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
            let (Ok(fsink), Ok(ssink)) = (unsafe { (fill_path.Open(), stroke_path.Open()) }) else {
                return;
            };
            // SAFETY: Building closed fill path and open stroke path from `points`.
            unsafe {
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
                let _ = fsink.Close();
                let _ = ssink.Close();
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
            stroke_color.with_alpha(0.24),
            stroke_w * 2.8,
            Some(&factories.round_stroke),
        );
        self.draw_geometry(
            &sgeom,
            stroke_color,
            stroke_w,
            Some(&factories.round_stroke),
        );
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Direct2D sculpted squircle eye helper"
    )]
    pub fn fill_sculpted_eye(
        &self,
        factories: &D2dFactories,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        drop_l: f32,
        drop_r: f32,
        c: Color,
    ) {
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

    pub fn fill_sparkle(
        &self,
        factories: &D2dFactories,
        cx: f32,
        cy: f32,
        r: f32,
        rot_deg: f32,
        c: Color,
    ) {
        if c.a <= 0.001 || r <= 0.5 {
            return;
        }
        let mut prev = Matrix3x2::identity();
        // SAFETY: `self.rt` is valid.
        unsafe { self.rt.GetTransform(&raw mut prev) };
        let m = Matrix3x2::scale(r, r)
            * Matrix3x2::rotation(rot_deg)
            * Matrix3x2::translation(cx, cy)
            * prev;
        self.set_transform(m);
        if let Ok(geom) = factories.unit_sparkle_geom.cast::<ID2D1Geometry>() {
            self.fill_geometry(&geom, c);
        }
        self.set_transform(prev);
    }

    pub fn create_radial_glow(
        &self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        inner: Color,
        outer: Color,
    ) -> Option<ID2D1RadialGradientBrush> {
        if rx <= 0.5 || ry <= 0.5 || (inner.a <= 0.001 && outer.a <= 0.001) {
            return None;
        }
        let key: RadialBrushKey = (
            cx.to_bits(),
            cy.to_bits(),
            rx.to_bits(),
            ry.to_bits(),
            pack_color(inner),
            pack_color(outer),
        );
        if let Some(brush) = self.radial_brush_cache.borrow_mut().get(&key) {
            return Some(brush);
        }
        let mid = inner.lerp(outer, 0.55).with_alpha(0.45);
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: D2D1_COLOR_F {
                    r: inner.r,
                    g: inner.g,
                    b: inner.b,
                    a: inner.a,
                },
            },
            D2D1_GRADIENT_STOP {
                position: 0.5,
                color: D2D1_COLOR_F {
                    r: mid.r,
                    g: mid.g,
                    b: mid.b,
                    a: mid.a,
                },
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: D2D1_COLOR_F {
                    r: outer.r,
                    g: outer.g,
                    b: outer.b,
                    a: outer.a,
                },
            },
        ];
        // SAFETY: `self.rt` is valid.
        let brush = unsafe {
            let col = self
                .rt
                .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .ok()?;
            self.rt
                .CreateRadialGradientBrush(
                    &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center: Vector2::new(cx, cy),
                        gradientOriginOffset: Vector2::new(0.0, 0.0),
                        radiusX: rx,
                        radiusY: ry,
                    },
                    None,
                    &col,
                )
                .ok()?
        };
        self.radial_brush_cache
            .borrow_mut()
            .insert(key, brush.clone());
        Some(brush)
    }

    pub fn fill_radial_glow(&self, cx: f32, cy: f32, rx: f32, ry: f32, inner: Color, outer: Color) {
        self.fill_radial_glow_opacity(cx, cy, rx, ry, inner, outer, 1.0);
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Direct2D radial glow helper with brush opacity"
    )]
    pub fn fill_radial_glow_opacity(
        &self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        inner: Color,
        outer: Color,
        opacity: f32,
    ) {
        if opacity <= 0.001 {
            return;
        }
        if let Some(brush) = self.create_radial_glow(cx, cy, rx, ry, inner, outer) {
            let el = D2D1_ELLIPSE {
                point: Vector2::new(cx, cy),
                radiusX: rx,
                radiusY: ry,
            };
            // SAFETY: `self.rt` and `brush` are valid.
            unsafe {
                brush.SetOpacity(opacity);
                self.rt.FillEllipse(&el, &brush);
            }
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Direct2D rounded rect radial glow helper"
    )]
    pub fn fill_rounded_rect_radial_glow(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        inner: Color,
        outer: Color,
    ) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        if let Some(brush) = self.create_radial_glow(cx, cy, rx, ry, inner, outer) {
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
            // SAFETY: `self.rt` and `brush` are valid.
            unsafe {
                brush.SetOpacity(1.0);
                self.rt.FillRoundedRectangle(&rr, &brush);
            }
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
