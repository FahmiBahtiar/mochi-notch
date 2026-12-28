use windows::Win32::Graphics::Direct2D::ID2D1Geometry;
use windows_core::Interface;
use windows_numerics::Matrix3x2;

use mochi_winrt::strings::fmt1;

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::features::widgets::render::{draw_icon_button, draw_icon_view};
use crate::state::{BUBBLE_GAP, EAR, HoverTarget, NotchApp};
use crate::theme::{
    GLASS_PANEL_BOTTOM, GLASS_PANEL_TOP, GLASS_RIM, HAIRLINE, RECESSED_BG, SIGNAL_AMBER,
    SURFACE_STEP, TEXT_PLACEHOLDER, TEXT_PRIMARY, TEXT_SECONDARY, WARNING_BRUSH,
};

use super::{RectF, RenderCtx};

pub(super) fn draw_activity_panel(
    app: &NotchApp,
    ctx: &mut RenderCtx<'_>,
    notch_rect: RectF,
    width: f64,
    progress: f64,
    no_shadow: bool,
) {
    let panel_shown = if !app.activities.is_empty() {
        ((progress - 0.35) / 0.65).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    if panel_shown <= 0.001 {
        return;
    }

    let cx = notch_rect.x + notch_rect.w * 0.5;
    let pw = app.panel_width as f32;
    let ph = app.panel_height() as f32;
    let (px, py) = if app.panel_below {
        (
            notch_rect.x + notch_rect.w / 2.0 - pw / 2.0,
            (notch_rect.h + BUBBLE_GAP as f32) * panel_shown,
        )
    } else {
        (
            cx + ((width / 2.0 + BUBBLE_GAP + app.panel_width / 2.0) as f32) * panel_shown
                - pw / 2.0,
            0.0,
        )
    };
    if panel_shown > 0.7 {
        ctx.hits.panel_rect = Some(RectF {
            x: px - EAR as f32,
            y: py,
            w: pw + 2.0 * EAR as f32,
            h: ph,
        });
    }
    ctx.surf.push_layer(
        RectF::new(px - 30.0, py - 10.0, pw + 60.0, ph + 50.0),
        panel_shown,
        None,
        None,
    );
    let panel_rect = RectF::new(px, py, pw, ph);
    if !no_shadow {
        ctx.surf.draw_soft_shadow(panel_rect, 20.0, 4.0, 0.5);
    }
    if app.panel_below {
        ctx.surf
            .fill_rounded_rect_gradient(panel_rect, 22.0, GLASS_PANEL_TOP, GLASS_PANEL_BOTTOM);
        ctx.surf
            .draw_rounded_rect(panel_rect, 22.0, GLASS_RIM, 1.0, None);
        ctx.surf.fill_glass_specular_rounded(panel_rect, 22.0, 0.5);
    } else if let Some(pgeom) =
        ctx.factories
            .build_notch_geometry(app.panel_width, f64::from(ph), 22.0)
        && let Ok(g) = pgeom.cast::<ID2D1Geometry>()
    {
        ctx.surf
            .set_transform(Matrix3x2::translation(px - EAR as f32, py));
        ctx.surf
            .fill_geometry_gradient(&g, GLASS_PANEL_TOP, GLASS_PANEL_BOTTOM, 0.0, ph);
        ctx.surf.set_transform(Matrix3x2::identity());
        ctx.surf.draw_notch_contour(
            &g,
            RectF::new(px - EAR as f32, py, pw, ph),
            EAR as f32,
            GLASS_RIM,
            1.0,
        );
        // Specular omitted on the sculpted silhouette (see render/mod.rs).
    }
    let rows = app.activities.len().min(4);
    let sx = px + 14.0;
    let sw = pw - 28.0;
    for i in 0..rows {
        let act = &app.activities[i];
        let ry = py + 8.0 + (i as f32) * 30.0;
        if i > 0 {
            ctx.surf.fill_rect(sx, ry, sw, 1.0, HAIRLINE);
        }
        let fg = if act.warning {
            SIGNAL_AMBER
        } else {
            TEXT_PRIMARY
        };
        let is_running = act.state == "Running";
        draw_icon_view(
            ctx.factories,
            ctx.surf,
            &act.glyph,
            act.badge.as_deref(),
            (sx + (26.0 - 14.0) / 2.0, ry + (30.0 - 14.0) / 2.0),
            14.0,
            fg,
        );
        let mut btn_x = sx + sw - 24.0;
        let mut right_used = 26.0;
        let dis_rect = RectF::square(btn_x, ry + 3.0, 24.0);
        draw_icon_button(
            ctx.factories,
            ctx.surf,
            dis_rect,
            "lucide:x",
            9.5,
            TEXT_SECONDARY,
            (
                app.hover == HoverTarget::StripDismiss(i),
                app.pressed == HoverTarget::StripDismiss(i),
            ),
        );
        if panel_shown > 0.7 {
            ctx.hits.push(dis_rect, HoverTarget::StripDismiss(i));
        }
        if act.window.is_some() {
            if is_running {
                btn_x -= 25.0;
                right_used += 25.0;
                let stop_rect = RectF::square(btn_x, ry + 3.0, 24.0);
                draw_icon_button(
                    ctx.factories,
                    ctx.surf,
                    stop_rect,
                    "lucide:square",
                    9.5,
                    WARNING_BRUSH,
                    (
                        app.hover == HoverTarget::StripStop(i),
                        app.pressed == HoverTarget::StripStop(i),
                    ),
                );
                if panel_shown > 0.7 {
                    ctx.hits.push(stop_rect, HoverTarget::StripStop(i));
                }
            }
            if act.icon.eq_ignore_ascii_case("copilot") {
                btn_x -= 25.0;
                right_used += 25.0;
                let chat_rect = RectF::square(btn_x, ry + 3.0, 24.0);
                draw_icon_button(
                    ctx.factories,
                    ctx.surf,
                    chat_rect,
                    "lucide:message-square",
                    10.5,
                    TEXT_PRIMARY,
                    (
                        app.hover == HoverTarget::StripChat(i),
                        app.pressed == HoverTarget::StripChat(i),
                    ),
                );
                if panel_shown > 0.7 {
                    ctx.hits.push(chat_rect, HoverTarget::StripChat(i));
                }
            }
            btn_x -= 25.0;
            right_used += 25.0;
            let go_rect = RectF::square(btn_x, ry + 3.0, 24.0);
            draw_icon_button(
                ctx.factories,
                ctx.surf,
                go_rect,
                "lucide:arrow-up-right",
                10.5,
                TEXT_SECONDARY,
                (
                    app.hover == HoverTarget::StripGo(i),
                    app.pressed == HoverTarget::StripGo(i),
                ),
            );
            if panel_shown > 0.7 {
                ctx.hits.push(go_rect, HoverTarget::StripGo(i));
            }
        }
        if let Some(prog) = act.progress {
            let ptxt = format!("{:.0}%", prog * 100.0);
            let pw_txt = ctx
                .factories
                .measure_text(
                    &ptxt,
                    60.0,
                    TextStyle::measure(FontKind::Num, 11.0).tabular(),
                )
                .0;
            ctx.surf.draw_text(
                ctx.factories,
                &ptxt,
                RectF::new(sx + sw - right_used - pw_txt - 4.0, ry, pw_txt + 4.0, 30.0),
                TextStyle::new(FontKind::Num, 11.0, TEXT_SECONDARY)
                    .align(HAlign::Right, VAlign::Center)
                    .tabular(),
            );
            right_used += pw_txt + 12.0;
        }
        let line_w = (sw - 28.0 - right_used).max(10.0);
        ctx.surf.draw_text(
            ctx.factories,
            &act.line,
            RectF::new(sx + 28.0, ry, line_w, 30.0),
            TextStyle::new(FontKind::Ui, 12.0, fg)
                .align(HAlign::Left, VAlign::Center)
                .ellipsis(),
        );
    }
    let mut extra_y = py + 8.0 + (rows as f32) * 30.0;
    if app.activities.len() > rows {
        let more = fmt1(
            app.lang.strings().activity_more,
            &(app.activities.len() - rows).to_string(),
        );
        ctx.surf.draw_text(
            ctx.factories,
            &more,
            RectF::new(sx + 28.0, extra_y, sw - 28.0, 18.0),
            TextStyle::new(FontKind::Ui, 11.0, TEXT_SECONDARY)
                .align(HAlign::Left, VAlign::Center)
                .ellipsis(),
        );
        extra_y += 18.0;
    }
    if app.has_agent_prompt_bar() {
        let bar_y = extra_y + 4.0;
        let bar_h = 28.0_f32;
        let new_x = sx + sw - 26.0;
        let send_x = new_x - 28.0;
        let input_w = (send_x - sx - 4.0).max(60.0);
        let border_col = if app.agent_prompt_focused {
            SIGNAL_AMBER
        } else {
            HAIRLINE
        };
        let bar_rect = RectF::new(sx, bar_y, input_w, bar_h);
        ctx.surf.fill_rounded_rect(
            bar_rect,
            14.0,
            if app.agent_prompt_focused {
                RECESSED_BG
            } else {
                SURFACE_STEP
            },
        );
        ctx.surf
            .draw_rounded_rect(bar_rect, 14.0, border_col, 1.0, None);
        draw_icon_view(
            ctx.factories,
            ctx.surf,
            "mark:copilot",
            None,
            (sx + 8.0, bar_y + 7.0),
            14.0,
            TEXT_PRIMARY,
        );
        let txt_x = sx + 27.0;
        let txt_w = (input_w - 35.0).max(20.0);
        let txt_rect = RectF::new(txt_x, bar_y, txt_w, bar_h);
        if app.agent_prompt_input.is_empty() {
            ctx.surf.draw_text(
                ctx.factories,
                "Ask Copilot…",
                txt_rect,
                TextStyle::new(FontKind::Ui, 11.5, TEXT_PLACEHOLDER)
                    .align(HAlign::Left, VAlign::Center)
                    .ellipsis(),
            );
        } else {
            ctx.surf.draw_text(
                ctx.factories,
                &app.agent_prompt_input,
                txt_rect,
                TextStyle::new(FontKind::Ui, 11.5, TEXT_PRIMARY)
                    .align(HAlign::Left, VAlign::Center)
                    .ellipsis(),
            );
        }
        if app.agent_prompt_focused {
            let caret_x = txt_x
                + ctx
                    .factories
                    .measure_text(
                        &app.agent_prompt_input,
                        txt_w,
                        TextStyle::measure(FontKind::Ui, 11.5),
                    )
                    .0
                    .min(txt_w - 2.0);
            ctx.surf
                .fill_rect(caret_x, bar_y + 7.0, 1.5, 14.0, SIGNAL_AMBER);
        }
        let send_rect = RectF::square(send_x, bar_y + 1.0, 26.0);
        draw_icon_button(
            ctx.factories,
            ctx.surf,
            send_rect,
            "lucide:send",
            11.5,
            if app.agent_prompt_input.trim().is_empty() {
                TEXT_SECONDARY
            } else {
                SIGNAL_AMBER
            },
            (
                app.hover == HoverTarget::AgentPromptSend,
                app.pressed == HoverTarget::AgentPromptSend,
            ),
        );
        let new_rect = RectF::square(new_x, bar_y + 1.0, 26.0);
        draw_icon_button(
            ctx.factories,
            ctx.surf,
            new_rect,
            "lucide:plus",
            11.5,
            TEXT_SECONDARY,
            (
                app.hover == HoverTarget::AgentNewChat,
                app.pressed == HoverTarget::AgentNewChat,
            ),
        );
        if panel_shown > 0.7 {
            ctx.hits.push(bar_rect, HoverTarget::AgentPromptInput);
            ctx.hits.push(send_rect, HoverTarget::AgentPromptSend);
            ctx.hits.push(new_rect, HoverTarget::AgentNewChat);
        }
    }
    ctx.surf.pop_layer();
}
