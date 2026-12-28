use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_FILL_MODE_WINDING,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_ROUNDED_RECT,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, ID2D1Geometry, ID2D1PathGeometry,
};
use windows_core::Interface;
use windows_numerics::Vector2;

use super::D2dFactories;
use crate::theme::{SvgCmd, find_svg_icon};

pub(super) type GeomKey3 = (u32, u32, u32);
pub(super) type GeomKey5 = (u32, u32, u32, u32, u32);
pub(super) type GeomKey6 = (u32, u32, u32, u32, u32, u32);

impl D2dFactories {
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
            if sink.Close().is_err() {
                return None;
            }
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
            if sink.Close().is_err() {
                return None;
            }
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

    pub fn build_svg_geometry(&self, name: &str) -> Option<(ID2D1Geometry, bool)> {
        if let Some(hit) = self.svg_cache.borrow().get(name) {
            return Some(hit.clone());
        }
        let def = find_svg_icon(name)?;
        // SAFETY: `self.d2d` is valid and sink is closed before returning.
        let path = unsafe { self.d2d.CreatePathGeometry() }.ok()?;
        // SAFETY: `path` is valid.
        let sink = unsafe { path.Open() }.ok()?;
        let begin_mode = if def.filled {
            D2D1_FIGURE_BEGIN_FILLED
        } else {
            D2D1_FIGURE_BEGIN_HOLLOW
        };
        // SAFETY: Populating Direct2D path geometry from static SVG command table.
        unsafe {
            if def.filled {
                sink.SetFillMode(D2D1_FILL_MODE_WINDING);
            }
            let mut open = false;
            for cmd in def.cmds() {
                match cmd {
                    SvgCmd::MoveTo(x, y) => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        }
                        sink.BeginFigure(Vector2::new(x, y), begin_mode);
                        open = true;
                    }
                    SvgCmd::LineTo(x, y) => {
                        if open {
                            sink.AddLine(Vector2::new(x, y));
                        }
                    }
                    SvgCmd::CubicTo(x1, y1, x2, y2, x, y) => {
                        if open {
                            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                                point1: Vector2::new(x1, y1),
                                point2: Vector2::new(x2, y2),
                                point3: Vector2::new(x, y),
                            });
                        }
                    }
                    SvgCmd::Close => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                            open = false;
                        }
                    }
                    SvgCmd::EndOpen => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                            open = false;
                        }
                    }
                }
            }
            if open {
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            if sink.Close().is_err() {
                return None;
            }
        }
        let geom: ID2D1Geometry = path.cast().ok()?;
        self.svg_cache
            .borrow_mut()
            .insert(def.name, (geom.clone(), def.filled));
        Some((geom, def.filled))
    }

    pub fn build_quad_bezier_geometry(&self, pts: [(f32, f32); 3]) -> Option<ID2D1Geometry> {
        let [(x0, y0), (cx, cy), (x1, y1)] = pts;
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
}
