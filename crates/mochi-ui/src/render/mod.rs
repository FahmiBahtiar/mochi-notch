mod activity_panel;
mod bubble;
mod header;
mod tab_dock;
#[cfg(test)]
mod tests;

use windows::Win32::Graphics::Direct2D::ID2D1Geometry;
use windows_core::Interface;
use windows_numerics::Matrix3x2;

use mochi_winrt::mochi_spring;

pub(crate) use crate::d2d::RectF;
use crate::d2d::{D2dFactories, D2dSurface, FontKind, HAlign, TextStyle, VAlign};
use crate::features::companion::render::{draw_companion_sprite, draw_robo_visor};
use crate::features::companion::state::CompanionAnimator;
use crate::features::hud::render::{draw_compact_view, draw_hud_view, draw_news_view};
use crate::state::{
    BUBBLE_GAP, EAR, EXPANDED_SHORT, EXPANDED_WIDE, EXPANDED_WIDTH, HoverTarget, NotchApp,
    NotchPage,
};
use crate::theme::{
    CAMERA_BRUSH, GLASS_BODY_BOTTOM, GLASS_BODY_TOP, GLASS_RIM, MICROPHONE_BRUSH, SIGNAL_AMBER,
    TEXT_PRIMARY, TEXT_SECONDARY,
};

use activity_panel::draw_activity_panel;
use bubble::draw_bubble;
use header::draw_expanded_view;

pub(crate) struct RenderCtx<'a> {
    pub factories: &'a D2dFactories,
    pub surf: &'a mut D2dSurface,
    pub hits: &'a mut HitMap,
    pub interactive: bool,
}

/// The window geometry a `HitMap` was built at, in client DIP coordinates.
///
/// `hit_test` callers may run without a render having just happened (OS-level
/// `WM_NCHITTEST`, timer-driven click-through sync), so a map describing
/// rectangles from a previous size/position would report hover targets that are
/// no longer under the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HitMapOrigin {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub scale: f64,
}

impl HitMapOrigin {
    pub fn from_window(x: i32, y: i32, window_w: f64, window_h: f64, scale: f64) -> Self {
        Self {
            x,
            y,
            w: window_w.max(1.0).round() as i32,
            h: window_h.max(1.0).round() as i32,
            scale,
        }
    }

    pub fn matches(&self, x: i32, y: i32, w: i32, h: i32, scale: f64) -> bool {
        self.x == x
            && self.y == y
            && self.w == w
            && self.h == h
            && (self.scale - scale).abs() <= 0.001
    }
}

/// True when `hit_test` must refuse to answer because the map is stale.
///
/// Hit testing is only meaningful while the notch window has actually rendered
/// at its current geometry; during the expand/collapse spring the map still
/// holds targets from the frame that is animating away.
pub fn hits_are_usable(
    origin: &HitMapOrigin,
    window_w: f64,
    window_h: f64,
    window_origin: (i32, i32),
    window_scale: f64,
    animating: bool,
) -> bool {
    origin.matches(
        window_origin.0,
        window_origin.1,
        (window_w.max(1.0)).round() as i32,
        (window_h.max(1.0)).round() as i32,
        window_scale,
    ) && !animating
}

#[derive(Default)]
pub struct HitMap {
    pub items: Vec<(RectF, HoverTarget)>,
    pub notch_rect: Option<RectF>,
    pub bubble_rect: Option<RectF>,
    pub panel_rect: Option<RectF>,
    pub progress_rect: Option<RectF>,
    pub action_vol_rect: Option<RectF>,
    pub action_bright_rect: Option<RectF>,
    pub scroll_rect: Option<RectF>,
}

impl HitMap {
    pub fn clear(&mut self) {
        self.items.clear();
        self.notch_rect = None;
        self.bubble_rect = None;
        self.panel_rect = None;
        self.progress_rect = None;
        self.action_vol_rect = None;
        self.action_bright_rect = None;
        self.scroll_rect = None;
    }

    pub fn push(&mut self, rect: RectF, target: HoverTarget) {
        self.items.push((rect, target));
    }

    pub fn hit_test(&self, x: f32, y: f32) -> HoverTarget {
        for &(r, t) in self.items.iter().rev() {
            if r.contains(x, y) {
                return t;
            }
        }
        if self.bubble_rect.is_some_and(|r| r.contains(x, y)) {
            return HoverTarget::Bubble;
        }
        if self.panel_rect.is_some_and(|r| r.contains(x, y)) {
            return HoverTarget::ActivityPanel;
        }
        if self.notch_rect.is_some_and(|r| r.contains(x, y)) {
            return HoverTarget::Notch;
        }
        HoverTarget::None
    }
}

pub fn render_notch(app: &mut NotchApp, factories: &D2dFactories, surf: &mut D2dSurface) -> HitMap {
    let mut hits = HitMap::default();
    render_notch_into(app, factories, surf, &mut hits);
    hits
}

pub fn render_notch_into(
    app: &mut NotchApp,
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    hits: &mut HitMap,
) {
    hits.clear();
    let cx = (app.window_w / 2.0) as f32;
    let width = app.width.value.max(24.0);
    let height = app.height.value.max(14.0);
    let radius = app.radius.value.clamp(0.0, width.min(height) / 2.0);
    let w = width as f32;
    let h = height as f32;
    let notch_x = cx - w / 2.0;
    let notch_outer_x = notch_x - EAR as f32;
    let no_shadow = app.bench_variant.as_deref() == Some("no-shadow");

    let progress = app.expand.value.clamp(0.0, 1.0);
    let op = mochi_spring::port::compute_frame_opacities(
        progress,
        app.hud.value,
        app.ambient.value,
        app.overlay_is_news,
    );
    let compact_opacity = op.compact_opacity as f32;
    let expanded_opacity = op.expanded_opacity as f32;

    let overlay = app.hud.value.clamp(0.0, 1.0) as f32;
    let ambient = app.ambient.value.clamp(0.0, 1.0) as f32;
    let under_overlay = compact_opacity * (1.0 - overlay);

    // 1. Bubble (drawn first so it slides out from under the notch)
    {
        let mut ctx = RenderCtx {
            factories,
            surf,
            hits,
            interactive: progress > 0.7,
        };
        draw_bubble(app, &mut ctx, cx, width, compact_opacity, no_shadow);

        // 2. ActivityPanel (beside or below open notch)
        draw_activity_panel(
            app,
            &mut ctx,
            RectF::new(notch_x, 0.0, w, h),
            width,
            progress,
            no_shadow,
        );
    }

    // 3. Main Notch Shadow + Shape
    let notch_rect = RectF::new(notch_x, 0.0, w, h);
    let mut notch_hit = RectF {
        x: notch_outer_x,
        y: 0.0,
        w: w + 2.0 * EAR as f32,
        h,
    };
    // The `EAR` inflation covers the sculpted notch shoulders, but it also bleeds
    // into the bands where the bubble and activity panel live. Trim those bands
    // so panel/bubble controls near the seam keep winning `hit_test`.
    if app.bubble.value > 0.7
        && let Some(bub) = hits.bubble_rect
    {
        notch_hit.w = (bub.x - notch_hit.x).max(w);
    }
    if !app.activities.is_empty() && progress > 0.5 && !app.panel_below {
        let seam = notch_x + w;
        let panel_left = seam + BUBBLE_GAP as f32;
        notch_hit.x = notch_hit.x.min(panel_left);
        notch_hit.w = (notch_hit.x + notch_hit.w).min(panel_left) - notch_hit.x;
    }
    hits.notch_rect = Some(notch_hit);
    if !no_shadow {
        surf.draw_soft_shadow(notch_rect, 22.0, 5.0, 0.55);
    }
    let notch_geom = factories.build_notch_geometry(width, height, radius);
    if let Some(ref geom) = notch_geom
        && let Ok(g) = geom.cast::<ID2D1Geometry>()
    {
        surf.set_transform(Matrix3x2::translation(notch_outer_x, 0.0));
        surf.fill_geometry_gradient(&g, GLASS_BODY_TOP, GLASS_BODY_BOTTOM, 0.0, h);
        surf.set_transform(Matrix3x2::identity());
        surf.draw_notch_contour(
            &g,
            RectF::new(notch_outer_x, 0.0, w, h),
            EAR as f32,
            GLASS_RIM,
            1.0,
        );
        // No specular fill on the notch silhouette itself: a vertical-only fade
        // leaves hard side edges against the sculpted ears. The body gradient
        // plus the rim stroke carry the glass read here; specular sheen is
        // reserved for the axis-aligned dock/pill surfaces.
    }

    // Clip ContentHost to rounded notch geometry when transitioning/sliding/dropping, or fast axis-aligned clip when settled
    let approach_vis = (app.drag_approach as f32).clamp(0.0, 1.0) * compact_opacity;
    let need_geom_mask = app.animating
        || (app.expand.value > 0.001 && !app.expanded)
        || (app.expanded && (app.page_slide_t < 1.0 || app.drop_hinting || app.drag_anim > 0.01))
        || app.hud.value > 0.001
        || app.compact_swap_phase > 0.0
        || approach_vis > 0.01
        || app.drop_burst_t < 0.55;
    let used_geom_mask = if need_geom_mask
        && let Some(ref geom) = notch_geom
        && let Ok(g) = geom.cast::<ID2D1Geometry>()
    {
        surf.push_layer_masked(
            notch_rect,
            1.0,
            Some(&g),
            Matrix3x2::translation(notch_outer_x, 0.0),
            None,
        );
        true
    } else {
        surf.push_clip(notch_x, 0.0, w, h);
        false
    };

    // 4. CompactView
    let compact_fade = (1.0 - approach_vis * 2.2).clamp(0.0, 1.0);
    let compact_vis = under_overlay * (1.0 - ambient) * compact_fade;
    if compact_vis > 0.001 {
        surf.push_layer(notch_rect, compact_vis, None, None);
        draw_compact_view(app, factories, surf, notch_x, w, h);
        surf.pop_layer();
    }

    // 5. AmbientView (Pure Eyes + Kaomoji + Zzz)
    let ambient_vis = under_overlay * ambient;
    if ambient_vis > 0.001 {
        surf.push_layer(notch_rect, ambient_vis, None, None);
        draw_robo_visor(app, factories, surf, notch_x, w, h);
        if app.visor_sleeping {
            let z_y = 1.0 + (3.0 - app.zzz_step as f32);
            let z_op = (1.0 - (app.zzz_step as f32) / 9.0).clamp(0.0, 1.0);
            surf.draw_text(
                factories,
                "z",
                RectF::new(notch_x + w - 18.0, z_y, 12.0, 14.0),
                TextStyle::new(FontKind::Ui, 9.0, TEXT_SECONDARY.with_alpha(z_op))
                    .semibold()
                    .align(HAlign::Right, VAlign::Top),
            );
        }
        surf.pop_layer();
    }

    // 5b. Magnetic Drag Approach (when dragging a file toward the collapsed notch)
    if approach_vis > 0.01 {
        draw_drag_approach(
            app,
            factories,
            surf,
            notch_geom.as_ref(),
            notch_outer_x,
            notch_rect,
            approach_vis,
        );
    }

    // 5c. Drop Celebration Rim Flash on Notch Contour
    if app.drop_burst_t < 0.55
        && let Some(ref geom) = notch_geom
        && let Ok(g) = geom.cast::<ID2D1Geometry>()
    {
        let rim_t = (app.drop_burst_t as f32 / 0.55).clamp(0.0, 1.0);
        let rim_alpha = (1.0 - rim_t).powi(2) * 0.85;
        let rim_col = app.accent.lerp(TEXT_PRIMARY, 0.45).with_alpha(rim_alpha);
        surf.push_clip(notch_outer_x, 1.5, w + 2.0 * EAR as f32, h);
        surf.set_transform(Matrix3x2::translation(notch_outer_x, 0.0));
        surf.draw_geometry(&g, rim_col, 2.0, None);
        surf.set_transform(Matrix3x2::identity());
        surf.pop_clip();
    }

    // 6. PrivacyDots
    let dots_op = compact_opacity
        * if app.overlay_is_news {
            1.0 - overlay
        } else {
            1.0
        };
    if app.privacy_shown() && dots_op > 0.001 {
        let mut dx = notch_x + 14.0;
        let dy = 13.0;
        if !app.camera_apps.is_empty() {
            surf.fill_ellipse(
                dx + 3.0,
                dy + 3.0,
                3.0,
                3.0,
                CAMERA_BRUSH.with_alpha(dots_op),
            );
            dx += 9.0;
        }
        if !app.mic_apps.is_empty() {
            let mc = MICROPHONE_BRUSH.with_alpha(dots_op);
            if app.mic_muted {
                surf.draw_ellipse(dx + 3.0, dy + 3.0, 2.25, 2.25, mc, 1.5);
            } else {
                surf.fill_ellipse(dx + 3.0, dy + 3.0, 3.0, 3.0, mc);
            }
        }
    }

    // 7. HudView
    let hud_op = if app.overlay_is_news {
        0.0
    } else {
        compact_opacity * overlay
    };
    if hud_op > 0.001
        && let Some(ref msg) = app.hud_queue.current
    {
        surf.push_layer(notch_rect, hud_op, None, None);
        draw_hud_view(app, factories, surf, msg, notch_x, w, h);
        surf.pop_layer();
    }

    // 8. NewsView
    let news_op = if app.overlay_is_news {
        compact_opacity * overlay
    } else {
        0.0
    };
    if news_op > 0.001
        && let Some(ref report) = app.news_report
    {
        surf.push_layer(notch_rect, news_op, None, None);
        draw_news_view(app, factories, surf, report, notch_x, w);
        surf.pop_layer();
    }

    // 9. ExpandedView
    if expanded_opacity > 0.001 {
        let exp_w = match app.page {
            NotchPage::Agenda
            | NotchPage::Pray
            | NotchPage::Tasks
            | NotchPage::Shelf
            | NotchPage::Notifications
            | NotchPage::Clipboard
            | NotchPage::Weather
            | NotchPage::Action
            | NotchPage::System => EXPANDED_WIDE.0 as f32,
            NotchPage::Media if app.lyrics.is_some() => EXPANDED_WIDE.0 as f32,
            _ => EXPANDED_WIDTH as f32,
        };
        let exp_h = EXPANDED_SHORT.1 as f32;
        let ex = cx - exp_w / 2.0;
        let exp_rect = RectF::new(ex, 0.0, exp_w, exp_h);
        surf.push_layer(exp_rect, expanded_opacity, None, None);
        let mut ctx = RenderCtx {
            factories,
            surf,
            hits,
            interactive: progress > 0.7,
        };
        draw_expanded_view(app, &mut ctx, exp_rect);
        surf.pop_layer();
    }

    if used_geom_mask {
        surf.pop_layer();
    } else {
        surf.pop_clip();
    }
}

fn draw_drag_approach(
    app: &NotchApp,
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    notch_geom: Option<&windows::Win32::Graphics::Direct2D::ID2D1PathGeometry>,
    notch_outer_x: f32,
    rect: RectF,
    approach_vis: f32,
) {
    let RectF {
        x: notch_x, w, h, ..
    } = rect;
    let glow_col = SIGNAL_AMBER;
    if let Some(geom) = notch_geom
        && let Ok(g) = geom.cast::<ID2D1Geometry>()
    {
        surf.draw_notch_contour(
            &g,
            RectF::new(notch_outer_x, 0.0, w, h),
            EAR as f32,
            glow_col.with_alpha(0.85 * approach_vis),
            1.5,
        );
    }
    let pill_fade = ((approach_vis - 0.25) / 0.75).clamp(0.0, 1.0);
    if pill_fade > 0.01 {
        let bob = (app.drag_phase as f32 * 1.6).sin() * 1.8 * pill_fade;
        let mut peek_anim = CompanionAnimator::default();
        peek_anim.perch();
        if let Some((cx_dip, cy_dip)) = app.drag_cursor_dip {
            peek_anim.eye_shift_x =
                ((cx_dip - f64::from(notch_x + 22.0)) / 12.0).clamp(-12.0, 12.0);
            peek_anim.eye_shift_y = ((cy_dip - f64::from(h * 0.5)) / 10.0).clamp(-6.0, 8.0);
        }
        peek_anim.eye_scale_x = 1.12;
        peek_anim.eye_scale_y = 1.15;
        surf.push_layer(rect, pill_fade, None, None);
        draw_companion_sprite(
            factories,
            surf,
            &peek_anim,
            notch_x + 12.0,
            (h - 22.0) * 0.5,
            22.0,
        );
        surf.draw_text(
            factories,
            app.lang.strings().shelf_drop_to_keep,
            RectF::new(notch_x + 38.0, 0.0, (w - 76.0).max(40.0), h),
            TextStyle::new(FontKind::Ui, 13.0, TEXT_PRIMARY)
                .semibold()
                .align(HAlign::Center, VAlign::Center)
                .ellipsis(),
        );
        surf.draw_svg_icon(
            factories,
            "lucide:upload",
            (notch_x + w - 28.0, (h - 14.0) * 0.5 + bob),
            14.0,
            glow_col,
            1.7,
        );
        surf.pop_layer();
    }
}
