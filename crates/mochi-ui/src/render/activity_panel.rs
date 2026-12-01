use windows::Win32::Graphics::Direct2D::ID2D1Geometry;
use windows_core::Interface;
use windows_numerics::Matrix3x2;

use mochi_winrt::strings::fmt1;

use crate::d2d::{D2dFactories, D2dSurface, FontKind, HAlign, VAlign};
use crate::features::widgets::render::{draw_icon_button, draw_icon_view};
use crate::state::{BUBBLE_GAP, EAR, HoverTarget, NotchApp};
use crate::theme::{
    CLAUDE_ORANGE, COPILOT_BLUE, Color, NOTCH_BLACK, SUBTLE_FILL, TEXT_PLACEHOLDER, TEXT_PRIMARY,
    TEXT_SECONDARY, WARNING_BRUSH,
};

use super::{HitMap, RectF};

#[expect(clippy::too_many_arguments, reason = "renders expanded activity panel")]
pub(super) fn draw_activity_panel(
    app: &NotchApp,
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    hits: &mut HitMap,
    cx: f32,
    width: f64,
    notch_x: f32,
    w: f32,
    h: f32,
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

    let pw = app.panel_width as f32;
    let ph = app.panel_height() as f32;
    let (px, py) = if app.panel_below {
        (
            notch_x + w / 2.0 - pw / 2.0,
            (h + BUBBLE_GAP as f32) * panel_shown,
        )
    } else {
        (
            cx + ((width / 2.0 + BUBBLE_GAP + app.panel_width / 2.0) as f32) * panel_shown
                - pw / 2.0,
            0.0,
        )
    };
    if panel_shown > 0.7 {
        hits.panel_rect = Some(RectF {
            x: px - EAR as f32,
            y: py,
            w: pw + 2.0 * EAR as f32,
            h: ph,
        });
    }
    surf.push_layer(
        px - 30.0,
        py - 10.0,
        pw + 60.0,
        ph + 50.0,
        panel_shown,
        None,
        None,
    );
    if !no_shadow {
        surf.draw_soft_shadow(px, py, pw, ph, 20.0, 4.0, 0.4);
    }
    if app.panel_below {
        surf.fill_rounded_rect(px, py, pw, ph, 16.0, 16.0, NOTCH_BLACK);
    } else if let Some(pgeom) = factories.build_notch_geometry(app.panel_width, f64::from(ph), 16.0)
        && let Ok(g) = pgeom.cast::<ID2D1Geometry>()
    {
        surf.set_transform(Matrix3x2::translation(px - EAR as f32, py));
        surf.fill_geometry(&g, NOTCH_BLACK);
        surf.set_transform(Matrix3x2::identity());
    }
    let rows = app.activities.len().min(4);
    let sx = px + 14.0;
    let sw = pw - 24.0;
    for i in 0..rows {
        let act = &app.activities[i];
        let ry = py + 8.0 + (i as f32) * 30.0;
        let fg = if act.warning {
            WARNING_BRUSH
        } else {
            TEXT_PRIMARY
        };
        let is_running = act.state == "Running";
        if is_running && act.progress.is_none() {
            let pulse_col = match act.glyph.as_str() {
                "mark:copilot" => COPILOT_BLUE,
                "mark:claude" => CLAUDE_ORANGE,
                _ => app.accent,
            };
            let pulse = 0.55 + 0.45 * (app.agent_pulse_phase as f32 * 1.4).sin();
            surf.fill_radial_glow_opacity(
                sx + 15.0,
                ry + 15.0,
                13.0,
                13.0,
                pulse_col.with_alpha(0.28),
                Color::argb(0, 0, 0, 0),
                pulse,
            );
        }
        draw_icon_view(
            factories,
            surf,
            &act.glyph,
            act.badge.as_deref(),
            sx + (30.0 - 13.0) / 2.0,
            ry + (30.0 - 13.0) / 2.0,
            13.0,
            fg,
        );
        let mut btn_x = sx + sw - 24.0;
        let mut right_used = 26.0;
        draw_icon_button(
            factories,
            surf,
            btn_x,
            ry + 3.0,
            24.0,
            "\u{E711}",
            9.5,
            TEXT_SECONDARY,
            app.hover == HoverTarget::StripDismiss(i),
            app.pressed == HoverTarget::StripDismiss(i),
        );
        if panel_shown > 0.7 {
            hits.push(
                RectF {
                    x: btn_x,
                    y: ry + 3.0,
                    w: 24.0,
                    h: 24.0,
                },
                HoverTarget::StripDismiss(i),
            );
        }
        if act.window.is_some() {
            if is_running {
                btn_x -= 25.0;
                right_used += 25.0;
                draw_icon_button(
                    factories,
                    surf,
                    btn_x,
                    ry + 3.0,
                    24.0,
                    "\u{E71A}",
                    9.5,
                    WARNING_BRUSH.with_alpha(0.9),
                    app.hover == HoverTarget::StripStop(i),
                    app.pressed == HoverTarget::StripStop(i),
                );
                if panel_shown > 0.7 {
                    hits.push(
                        RectF {
                            x: btn_x,
                            y: ry + 3.0,
                            w: 24.0,
                            h: 24.0,
                        },
                        HoverTarget::StripStop(i),
                    );
                }
            }
            if act.icon.eq_ignore_ascii_case("copilot") {
                btn_x -= 25.0;
                right_used += 25.0;
                draw_icon_button(
                    factories,
                    surf,
                    btn_x,
                    ry + 3.0,
                    24.0,
                    "\u{E8BD}",
                    10.5,
                    COPILOT_BLUE,
                    app.hover == HoverTarget::StripChat(i),
                    app.pressed == HoverTarget::StripChat(i),
                );
                if panel_shown > 0.7 {
                    hits.push(
                        RectF {
                            x: btn_x,
                            y: ry + 3.0,
                            w: 24.0,
                            h: 24.0,
                        },
                        HoverTarget::StripChat(i),
                    );
                }
            }
            btn_x -= 25.0;
            right_used += 25.0;
            draw_icon_button(
                factories,
                surf,
                btn_x,
                ry + 3.0,
                24.0,
                "\u{E8A7}",
                10.5,
                TEXT_SECONDARY,
                app.hover == HoverTarget::StripGo(i),
                app.pressed == HoverTarget::StripGo(i),
            );
            if panel_shown > 0.7 {
                hits.push(
                    RectF {
                        x: btn_x,
                        y: ry + 3.0,
                        w: 24.0,
                        h: 24.0,
                    },
                    HoverTarget::StripGo(i),
                );
            }
        }
        if let Some(prog) = act.progress {
            let ptxt = format!("{:.0}%", prog * 100.0);
            let pw_txt = factories
                .measure_text(&ptxt, FontKind::Ui, 11.0, false, true, 60.0, false)
                .0;
            surf.draw_text(
                factories,
                &ptxt,
                sx + sw - right_used - pw_txt - 4.0,
                ry,
                pw_txt + 4.0,
                30.0,
                FontKind::Ui,
                11.0,
                false,
                TEXT_SECONDARY,
                HAlign::Right,
                VAlign::Center,
                true,
                false,
                false,
                false,
            );
            right_used += pw_txt + 12.0;
        }
        let line_w = (sw - 30.0 - right_used).max(10.0);
        surf.draw_text(
            factories,
            &act.line,
            sx + 30.0,
            ry,
            line_w,
            30.0,
            FontKind::Ui,
            12.0,
            false,
            fg,
            HAlign::Left,
            VAlign::Center,
            false,
            false,
            true,
            false,
        );
    }
    let mut extra_y = py + 8.0 + (rows as f32) * 30.0;
    if app.activities.len() > rows {
        let more = fmt1(
            app.lang.strings().activity_more,
            &(app.activities.len() - rows).to_string(),
        );
        surf.draw_text(
            factories,
            &more,
            sx + 30.0,
            extra_y,
            sw - 30.0,
            18.0,
            FontKind::Ui,
            11.0,
            false,
            TEXT_SECONDARY,
            HAlign::Left,
            VAlign::Center,
            false,
            false,
            true,
            false,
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
            COPILOT_BLUE.with_alpha(0.75)
        } else {
            Color::argb(0x22, 0xFF, 0xFF, 0xFF)
        };
        surf.fill_rounded_rect(sx, bar_y, input_w, bar_h, 14.0, 14.0, SUBTLE_FILL);
        surf.draw_rounded_rect(sx, bar_y, input_w, bar_h, 14.0, 14.0, border_col, 1.0, None);
        draw_icon_view(
            factories,
            surf,
            "mark:copilot",
            None,
            sx + 8.0,
            bar_y + 7.0,
            14.0,
            COPILOT_BLUE,
        );
        let txt_x = sx + 27.0;
        let txt_w = (input_w - 35.0).max(20.0);
        if app.agent_prompt_input.is_empty() {
            surf.draw_text(
                factories,
                "Ask Copilot…",
                txt_x,
                bar_y,
                txt_w,
                bar_h,
                FontKind::Ui,
                11.5,
                false,
                TEXT_PLACEHOLDER,
                HAlign::Left,
                VAlign::Center,
                false,
                false,
                true,
                false,
            );
        } else {
            surf.draw_text(
                factories,
                &app.agent_prompt_input,
                txt_x,
                bar_y,
                txt_w,
                bar_h,
                FontKind::Ui,
                11.5,
                false,
                TEXT_PRIMARY,
                HAlign::Left,
                VAlign::Center,
                false,
                false,
                true,
                false,
            );
        }
        if app.agent_prompt_focused {
            let caret_x = txt_x
                + factories
                    .measure_text(
                        &app.agent_prompt_input,
                        FontKind::Ui,
                        11.5,
                        false,
                        false,
                        txt_w,
                        false,
                    )
                    .0
                    .min(txt_w - 2.0);
            surf.fill_rect(caret_x, bar_y + 7.0, 1.5, 14.0, COPILOT_BLUE);
        }
        draw_icon_button(
            factories,
            surf,
            send_x,
            bar_y + 1.0,
            26.0,
            "\u{E724}",
            11.5,
            if app.agent_prompt_input.trim().is_empty() {
                TEXT_SECONDARY
            } else {
                COPILOT_BLUE
            },
            app.hover == HoverTarget::AgentPromptSend,
            app.pressed == HoverTarget::AgentPromptSend,
        );
        draw_icon_button(
            factories,
            surf,
            new_x,
            bar_y + 1.0,
            26.0,
            "\u{E710}",
            11.5,
            TEXT_SECONDARY,
            app.hover == HoverTarget::AgentNewChat,
            app.pressed == HoverTarget::AgentNewChat,
        );
        if panel_shown > 0.7 {
            hits.push(
                RectF {
                    x: sx,
                    y: bar_y,
                    w: input_w,
                    h: bar_h,
                },
                HoverTarget::AgentPromptInput,
            );
            hits.push(
                RectF {
                    x: send_x,
                    y: bar_y + 1.0,
                    w: 26.0,
                    h: 26.0,
                },
                HoverTarget::AgentPromptSend,
            );
            hits.push(
                RectF {
                    x: new_x,
                    y: bar_y + 1.0,
                    w: 26.0,
                    h: 26.0,
                },
                HoverTarget::AgentNewChat,
            );
        }
    }
    surf.pop_layer();
}
