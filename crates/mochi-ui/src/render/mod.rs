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

use crate::d2d::{D2dFactories, D2dSurface, FontKind, HAlign, VAlign};
use crate::features::companion::render::{draw_companion_sprite, draw_robo_visor};
use crate::features::companion::state::CompanionAnimator;
use crate::features::hud::render::{draw_compact_view, draw_hud_view, draw_news_view};
use crate::state::{
    EAR, EXPANDED_SHORT, EXPANDED_WIDE, EXPANDED_WIDTH, HoverTarget, NotchApp, NotchPage,
};
use crate::theme::{
    CAMERA_BRUSH, Color, MICROPHONE_BRUSH, NOTCH_BLACK, TEXT_PRIMARY, TEXT_SECONDARY,
};

use activity_panel::draw_activity_panel;
use bubble::draw_bubble;
use header::draw_expanded_view;

#[derive(Debug, Clone, Copy)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Default)]
pub struct HitMap {
    pub items: Vec<(RectF, HoverTarget)>,
    pub notch_rect: Option<RectF>,
    pub bubble_rect: Option<RectF>,
    pub panel_rect: Option<RectF>,
    pub progress_rect: Option<RectF>,
    pub scroll_rect: Option<RectF>,
}

impl HitMap {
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
    let cx = (app.window_w / 2.0) as f32;
    let width = app.width.value.max(24.0);
    let height = app.height.value.max(14.0);
    let radius = app.radius.value.clamp(0.0, width.min(height) / 2.0);
    let w = width as f32;
    let h = height as f32;
    let notch_x = cx - w / 2.0;
    let notch_outer_x = notch_x - EAR as f32;
    let no_shadow = app.bench_variant.as_deref() == Some("no-shadow");

    let progress = app.expand.value;
    let op = mochi_spring::port::compute_frame_opacities(
        app.expanded,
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
    draw_bubble(
        app,
        factories,
        surf,
        &mut hits,
        cx,
        width,
        compact_opacity,
        no_shadow,
    );

    // 2. ActivityPanel (beside or below open notch)
    draw_activity_panel(
        app, factories, surf, &mut hits, cx, width, notch_x, w, h, progress, no_shadow,
    );

    // 3. Main Notch Shadow + Shape
    hits.notch_rect = Some(RectF {
        x: notch_outer_x,
        y: 0.0,
        w: w + 2.0 * EAR as f32,
        h,
    });
    if !no_shadow {
        surf.draw_soft_shadow(notch_x, 0.0, w, h, 28.0, 6.0, 0.45);
    }
    let notch_geom = factories.build_notch_geometry(width, height, radius);
    if let Some(ref geom) = notch_geom
        && let Ok(g) = geom.cast::<ID2D1Geometry>()
    {
        surf.set_transform(Matrix3x2::translation(notch_outer_x, 0.0));
        surf.fill_geometry(&g, NOTCH_BLACK);
        surf.set_transform(Matrix3x2::identity());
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
            notch_x,
            0.0,
            w,
            h,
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
        surf.push_layer(notch_x, 0.0, w, h, compact_vis, None, None);
        draw_compact_view(app, factories, surf, notch_x, w, h);
        surf.pop_layer();
    }

    // 5. AmbientView (Pure Eyes + Kaomoji + Zzz)
    let ambient_vis = under_overlay * ambient;
    if ambient_vis > 0.001 {
        surf.push_layer(notch_x, 0.0, w, h, ambient_vis, None, None);
        draw_robo_visor(app, factories, surf, notch_x, w, h);
        if app.visor_sleeping {
            let z_y = 1.0 + (3.0 - app.zzz_step as f32);
            let z_op = (1.0 - (app.zzz_step as f32) / 9.0).clamp(0.0, 1.0);
            surf.draw_text(
                factories,
                "z",
                notch_x + w - 18.0,
                z_y,
                12.0,
                14.0,
                FontKind::Ui,
                9.0,
                true,
                TEXT_SECONDARY.with_alpha(z_op),
                HAlign::Right,
                VAlign::Top,
                false,
                false,
                false,
                false,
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
            cx,
            notch_x,
            notch_outer_x,
            w,
            h,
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
        && let Some(ref msg) = app.hud_queue.current.clone()
    {
        surf.push_layer(notch_x, 0.0, w, h, hud_op, None, None);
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
        && let Some(ref report) = app.news_report.clone()
    {
        surf.push_layer(notch_x, 0.0, w, h, news_op, None, None);
        draw_news_view(app, factories, surf, report, notch_x, w, h);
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
            | NotchPage::Weather => EXPANDED_WIDE.0 as f32,
            NotchPage::Media if app.lyrics.is_some() => EXPANDED_WIDE.0 as f32,
            _ => EXPANDED_WIDTH as f32,
        };
        let exp_h = EXPANDED_SHORT.1 as f32;
        let ex = cx - exp_w / 2.0;
        surf.push_layer(ex, 0.0, exp_w, exp_h, expanded_opacity, None, None);
        draw_expanded_view(
            app,
            factories,
            surf,
            &mut hits,
            ex,
            exp_w,
            exp_h,
            progress > 0.7,
        );
        surf.pop_layer();
    }

    if used_geom_mask {
        surf.pop_layer();
    } else {
        surf.pop_clip();
    }
    hits
}

#[expect(
    clippy::too_many_arguments,
    reason = "renders magnetic drag approach overlay"
)]
fn draw_drag_approach(
    app: &NotchApp,
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    notch_geom: Option<&windows::Win32::Graphics::Direct2D::ID2D1PathGeometry>,
    cx: f32,
    notch_x: f32,
    notch_outer_x: f32,
    w: f32,
    h: f32,
    approach_vis: f32,
) {
    let glow_col = app.accent.lerp(TEXT_PRIMARY, 0.35);
    let spot_x = app.drag_cursor_dip.map_or(cx, |(x, _)| {
        (x as f32).clamp(notch_x + 14.0, notch_x + w - 14.0)
    });
    surf.fill_radial_glow(
        spot_x,
        h - 2.0,
        84.0,
        30.0,
        glow_col.with_alpha(0.45 * approach_vis),
        Color::argb(0, 0, 0, 0),
    );
    if let Some(geom) = notch_geom
        && let Ok(g) = geom.cast::<ID2D1Geometry>()
    {
        surf.push_clip(notch_outer_x, 1.5, w + 2.0 * EAR as f32, h);
        surf.set_transform(Matrix3x2::translation(notch_outer_x, 0.0));
        surf.draw_geometry(&g, glow_col.with_alpha(0.78 * approach_vis), 1.6, None);
        surf.set_transform(Matrix3x2::identity());
        surf.pop_clip();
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
        surf.push_layer(notch_x, 0.0, w, h, pill_fade, None, None);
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
            notch_x + 38.0,
            0.0,
            (w - 76.0).max(40.0),
            h,
            FontKind::Ui,
            13.0,
            true,
            TEXT_PRIMARY,
            HAlign::Center,
            VAlign::Center,
            false,
            false,
            true,
            false,
        );
        surf.draw_text(
            factories,
            "\u{E896}",
            notch_x + w - 30.0,
            bob,
            18.0,
            h,
            FontKind::Icon,
            14.0,
            false,
            glow_col.lerp(TEXT_PRIMARY, 0.4),
            HAlign::Center,
            VAlign::Center,
            false,
            false,
            false,
            false,
        );
        surf.pop_layer();
    }
}
