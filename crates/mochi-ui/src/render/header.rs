use chrono::{Local, Timelike};
use windows_numerics::{Matrix3x2, Vector2};

use crate::d2d::{FontKind, HAlign, TextStyle, VAlign};
use crate::features::action::render::draw_action_page;
use crate::features::agenda::render::draw_agenda_page;
use crate::features::clipboard::render::draw_clipboard_page;
use crate::features::companion::render::draw_companion_sprite;
use crate::features::companion::state::CompanionMode;
use crate::features::focus::render::draw_focus_page;
use crate::features::media::render::draw_media_page;
use crate::features::notifications::render::draw_notifications_page;
use crate::features::prayer::render::draw_pray_page;
use crate::features::shelf::render::draw_shelf_page;
use crate::features::system::render::draw_system_page;
use crate::features::tasks::render::draw_tasks_page;
use crate::features::water::render::draw_water_page;
use crate::features::weather::render::draw_weather_page;
use crate::features::widgets::render::{draw_icon_button, draw_icon_view};
use crate::state::{HoverTarget, NotchApp, NotchPage};
use crate::theme::{
    CAMERA_BRUSH, GLASS_PILL_BOTTOM, GLASS_PILL_HI_BOTTOM, GLASS_PILL_HI_TOP, GLASS_PILL_TOP,
    GLASS_RIM, HAIRLINE, MICROPHONE_BRUSH, PRESSED_FILL, SIGNAL_AMBER, SIGNAL_SOFT, SURFACE_HI,
    TEXT_PRIMARY, TEXT_SECONDARY,
};

use super::tab_dock::draw_flight_nav;
use super::{RectF, RenderCtx};

pub(super) fn draw_expanded_view(app: &mut NotchApp, ctx: &mut RenderCtx<'_>, rect: RectF) {
    let RectF {
        x: ex,
        w: ew,
        h: eh,
        ..
    } = rect;
    // Unified Top Flight Bar (y = 8 .. 34, hairline at y = 39)
    let hx = ex + 18.0;
    let hy = 8.0;
    let hw = ew - 36.0;
    let hh = 26.0;

    // 1. Left: Pilot Visor + HH:MM pill (or Privacy pill) + optional Refresh button
    let show_refresh = (app.page == NotchPage::Agenda
        && app.google_auth.lock().is_ok_and(|g| g.is_signed_in()))
        || (app.page == NotchPage::Tasks && app.store.data.settings.tasks_sync_enabled)
        || (app.page == NotchPage::Weather
            && app.store.data.settings.weather_latitude.is_some()
            && app.store.data.settings.weather_longitude.is_some());
    let pill_h_left = 24.0_f32;
    let pill_y_left = hy + (hh - pill_h_left) * 0.5;

    let used_left = if app.privacy_shown() {
        let cam_txt = if !app.camera_apps.is_empty() {
            Some(app.camera_apps.join(", "))
        } else {
            None
        };
        let mic_txt = if !app.mic_apps.is_empty() {
            Some(app.mic_apps.join(", "))
        } else {
            None
        };
        let cam_w = cam_txt.as_ref().map_or(0.0, |t| {
            15.0 + ctx
                .factories
                .measure_text(t, 72.0, TextStyle::measure(FontKind::Ui, 11.0))
                .0
                .min(72.0)
        });
        let mic_w = mic_txt.as_ref().map_or(0.0, |t| {
            15.0 + ctx
                .factories
                .measure_text(t, 72.0, TextStyle::measure(FontKind::Ui, 11.0))
                .0
                .min(72.0)
        });
        let mut content_w = 30.0_f32;
        if cam_w > 0.0 {
            content_w += cam_w + if mic_w > 0.0 { 8.0 } else { 0.0 };
        }
        content_w += mic_w;
        let pw_left = (content_w + 10.0).min(148.0);
        let left_rect = RectF::new(hx, pill_y_left, pw_left, pill_h_left);
        ctx.surf
            .fill_rounded_rect_gradient(left_rect, 12.0, GLASS_PILL_TOP, GLASS_PILL_BOTTOM);
        ctx.surf
            .draw_rounded_rect(left_rect, 12.0, GLASS_RIM, 1.0, None);
        ctx.surf.fill_glass_specular_rounded(left_rect, 12.0, 0.45);
        if app.header_cozmo.mode == CompanionMode::Still {
            let mut cozmo = app.header_cozmo.clone();
            cozmo.perch();
            draw_companion_sprite(
                ctx.factories,
                ctx.surf,
                &cozmo,
                hx + 4.0,
                pill_y_left + 1.0,
                22.0,
            );
        } else {
            draw_companion_sprite(
                ctx.factories,
                ctx.surf,
                &app.header_cozmo,
                hx + 4.0,
                pill_y_left + 1.0,
                22.0,
            );
        }
        let mut px = hx + 30.0;
        let max_end = hx + pw_left - 8.0;
        if let Some(ref txt) = cam_txt {
            ctx.surf.draw_svg_icon(
                ctx.factories,
                "lucide:camera",
                (px, pill_y_left + 6.0),
                12.0,
                CAMERA_BRUSH,
                1.6,
            );
            px += 15.0;
            let rem = (max_end - px).max(10.0);
            let tw = ctx
                .factories
                .measure_text(txt, rem, TextStyle::measure(FontKind::Ui, 11.0))
                .0
                .min(rem);
            ctx.surf.draw_text(
                ctx.factories,
                txt,
                RectF::new(px, pill_y_left, tw, pill_h_left),
                TextStyle::new(FontKind::Ui, 11.0, TEXT_PRIMARY)
                    .align(HAlign::Left, VAlign::Center)
                    .ellipsis(),
            );
            px += tw + 8.0;
        }
        if let Some(ref txt) = mic_txt
            && px + 15.0 < max_end
        {
            let m_icon = if app.mic_muted {
                "lucide:mic-off"
            } else {
                "lucide:mic"
            };
            ctx.surf.draw_svg_icon(
                ctx.factories,
                m_icon,
                (px, pill_y_left + 6.0),
                12.0,
                MICROPHONE_BRUSH,
                1.6,
            );
            px += 15.0;
            let rem = (max_end - px).max(10.0);
            let tw = ctx
                .factories
                .measure_text(txt, rem, TextStyle::measure(FontKind::Ui, 11.0))
                .0
                .min(rem);
            ctx.surf.draw_text(
                ctx.factories,
                txt,
                RectF::new(px, pill_y_left, tw, pill_h_left),
                TextStyle::new(FontKind::Ui, 11.0, TEXT_PRIMARY)
                    .align(HAlign::Left, VAlign::Center)
                    .ellipsis(),
            );
        }
        pw_left
    } else {
        let fallback;
        let time_str: &str = if app.clock_text.is_empty() {
            fallback = {
                let now = Local::now();
                format!("{:02}:{:02}", now.hour(), now.minute())
            };
            &fallback
        } else {
            &app.clock_text
        };
        let tw = ctx
            .factories
            .measure_text(
                time_str,
                60.0,
                TextStyle::measure(FontKind::Num, 12.0).semibold().tabular(),
            )
            .0;
        let pw_left = (5.0 + 24.0 + 7.0 + tw + 10.0).max(72.0);
        let left_rect = RectF::new(hx, pill_y_left, pw_left, pill_h_left);
        ctx.surf
            .fill_rounded_rect_gradient(left_rect, 12.0, GLASS_PILL_TOP, GLASS_PILL_BOTTOM);
        ctx.surf
            .draw_rounded_rect(left_rect, 12.0, GLASS_RIM, 1.0, None);
        ctx.surf.fill_glass_specular_rounded(left_rect, 12.0, 0.45);
        if app.header_cozmo.mode == CompanionMode::Still {
            let mut cozmo = app.header_cozmo.clone();
            cozmo.perch();
            draw_companion_sprite(ctx.factories, ctx.surf, &cozmo, hx + 5.0, pill_y_left, 24.0);
        } else {
            draw_companion_sprite(
                ctx.factories,
                ctx.surf,
                &app.header_cozmo,
                hx + 5.0,
                pill_y_left,
                24.0,
            );
        }
        ctx.surf.draw_text(
            ctx.factories,
            time_str,
            RectF::new(hx + 36.0, pill_y_left, tw + 4.0, pill_h_left),
            TextStyle::new(FontKind::Num, 12.0, TEXT_PRIMARY)
                .semibold()
                .align(HAlign::Left, VAlign::Center)
                .tabular(),
        );
        pw_left
    };

    let mut left_end = hx + used_left;
    if show_refresh {
        let rx = left_end + 6.0;
        let ry = pill_y_left;
        let refresh_rect = RectF::square(rx, ry, 24.0);
        ctx.surf
            .fill_rounded_rect_gradient(refresh_rect, 12.0, GLASS_PILL_TOP, GLASS_PILL_BOTTOM);
        ctx.surf
            .draw_rounded_rect(refresh_rect, 12.0, GLASS_RIM, 1.0, None);
        ctx.surf
            .fill_glass_specular_rounded(refresh_rect, 12.0, 0.45);
        if app.refresh_angle > 0.1 {
            let rcx = rx + 12.0;
            let rcy = ry + 12.0;
            ctx.surf.set_transform(Matrix3x2::rotation_around(
                app.refresh_angle as f32,
                Vector2::new(rcx, rcy),
            ));
        }
        let r_rect = RectF::square(rx, ry, 24.0);
        draw_icon_button(
            ctx.factories,
            ctx.surf,
            r_rect,
            "lucide:refresh-cw",
            10.5,
            TEXT_SECONDARY,
            (
                app.hover == HoverTarget::RefreshBtn,
                app.pressed == HoverTarget::RefreshBtn,
            ),
        );
        ctx.surf.set_transform(Matrix3x2::identity());
        if ctx.interactive {
            ctx.hits.push(r_rect, HoverTarget::RefreshBtn);
        }
        left_end = rx + 24.0;
    }

    // 2. Right: Unread Bell Pill + Optional Copilot Button + Settings Gear
    let btn_sz = 24.0_f32;
    let btn_y = hy + (hh - btn_sz) * 0.5;
    let gear_x = hx + hw - btn_sz;
    let gh = app.gear_hover_anim as f32;
    let gear_pressed = app.pressed == HoverTarget::SettingsBtn;
    let gear_rect = RectF::square(gear_x, btn_y, btn_sz);
    let (gear_top, gear_bottom) = if gear_pressed {
        (PRESSED_FILL, PRESSED_FILL)
    } else {
        (
            GLASS_PILL_TOP.lerp(GLASS_PILL_HI_TOP, gh),
            GLASS_PILL_BOTTOM.lerp(GLASS_PILL_HI_BOTTOM, gh),
        )
    };
    let gear_border = if gear_pressed {
        HAIRLINE
    } else {
        GLASS_RIM.lerp(SIGNAL_AMBER.with_alpha(0.65), gh)
    };
    ctx.surf
        .fill_rounded_rect_gradient(gear_rect, 12.0, gear_top, gear_bottom);
    ctx.surf
        .draw_rounded_rect(gear_rect, 12.0, gear_border, 1.0, None);
    if !gear_pressed {
        ctx.surf
            .fill_glass_specular_rounded(gear_rect, 12.0, 0.45 * (1.0 - gh));
    }
    let gear_cx = gear_x + 12.0;
    let gear_cy = btn_y + 12.0;
    if gh > 0.005 {
        ctx.surf.set_transform(Matrix3x2::rotation_around(
            gh * 45.0,
            Vector2::new(gear_cx, gear_cy),
        ));
    }
    ctx.surf.draw_svg_icon(
        ctx.factories,
        "lucide:settings",
        (gear_x + 6.0, btn_y + 6.0),
        12.0,
        TEXT_SECONDARY.lerp(TEXT_PRIMARY, gh),
        1.6,
    );
    if gh > 0.005 {
        ctx.surf.set_transform(Matrix3x2::identity());
    }
    if ctx.interactive {
        ctx.hits.push(
            RectF::new(gear_x - 2.0, btn_y - 2.0, btn_sz + 4.0, btn_sz + 4.0),
            HoverTarget::SettingsBtn,
        );
    }

    let mut right_start = gear_x;
    let show_copilot_btn = app.copilot_hooks_on && !app.privacy_shown();
    if show_copilot_btn {
        let cx_btn = right_start - 6.0 - btn_sz;
        let hovered = app.hover == HoverTarget::HeaderCopilotBtn;
        let pressed = app.pressed == HoverTarget::HeaderCopilotBtn;
        let copilot_rect = RectF::square(cx_btn, btn_y, btn_sz);
        let (copilot_top, copilot_bottom) = if pressed {
            (PRESSED_FILL, PRESSED_FILL)
        } else if hovered {
            (GLASS_PILL_HI_TOP, GLASS_PILL_HI_BOTTOM)
        } else {
            (GLASS_PILL_TOP, GLASS_PILL_BOTTOM)
        };
        let border = if hovered {
            SIGNAL_AMBER.with_alpha(0.65)
        } else {
            GLASS_RIM
        };
        ctx.surf
            .fill_rounded_rect_gradient(copilot_rect, 12.0, copilot_top, copilot_bottom);
        ctx.surf
            .draw_rounded_rect(copilot_rect, 12.0, border, 1.0, None);
        if !pressed && !hovered {
            ctx.surf
                .fill_glass_specular_rounded(copilot_rect, 12.0, 0.45);
        }
        draw_icon_view(
            ctx.factories,
            ctx.surf,
            "mark:copilot",
            None,
            (cx_btn + 6.0, btn_y + 6.0),
            12.0,
            TEXT_PRIMARY,
        );
        if ctx.interactive {
            ctx.hits.push(
                RectF::square(cx_btn, btn_y, btn_sz),
                HoverTarget::HeaderCopilotBtn,
            );
        }
        right_start = cx_btn;
    }

    // Notification Bell Pill
    let unread_notifs = app.unread_notifications_count();
    let notif_count_buf;
    let notif_count_str: &str = if unread_notifs == 0 {
        ""
    } else if unread_notifs > 99 {
        "99+"
    } else {
        notif_count_buf = unread_notifs.to_string();
        &notif_count_buf
    };
    let notif_count_w = if unread_notifs > 0 {
        ctx.factories
            .measure_text(
                notif_count_str,
                36.0,
                TextStyle::measure(FontKind::Num, 11.0).semibold().tabular(),
            )
            .0
    } else {
        0.0
    };
    let bell_w = if unread_notifs > 0 {
        (8.0 + 12.0 + 4.0 + notif_count_w + 8.0).max(36.0)
    } else {
        btn_sz
    };
    let bell_x = right_start - 6.0 - bell_w;
    let notif_hovered = app.hover == HoverTarget::HeaderNotifBtn;
    let notif_pressed = app.pressed == HoverTarget::HeaderNotifBtn;
    let notif_on_page = app.page == NotchPage::Notifications;
    let bell_rect = RectF::new(bell_x, btn_y, bell_w, btn_sz);
    if notif_pressed {
        ctx.surf.fill_rounded_rect(bell_rect, 12.0, PRESSED_FILL);
    } else if notif_hovered {
        ctx.surf.fill_rounded_rect_gradient(
            bell_rect,
            12.0,
            GLASS_PILL_HI_TOP,
            GLASS_PILL_HI_BOTTOM,
        );
        ctx.surf
            .draw_rounded_rect(bell_rect, 12.0, GLASS_RIM, 1.0, None);
    } else if unread_notifs > 0 {
        ctx.surf.fill_rounded_rect(bell_rect, 12.0, SIGNAL_SOFT);
    } else if notif_on_page {
        ctx.surf.fill_rounded_rect(bell_rect, 12.0, SURFACE_HI);
    } else {
        ctx.surf
            .fill_rounded_rect_gradient(bell_rect, 12.0, GLASS_PILL_TOP, GLASS_PILL_BOTTOM);
        ctx.surf
            .draw_rounded_rect(bell_rect, 12.0, GLASS_RIM, 1.0, None);
        ctx.surf.fill_glass_specular_rounded(bell_rect, 12.0, 0.45);
    }
    let bell_col = if unread_notifs > 0 {
        SIGNAL_AMBER
    } else if notif_hovered || notif_on_page {
        TEXT_PRIMARY
    } else {
        TEXT_SECONDARY
    };
    let bell_icon_x = if unread_notifs > 0 {
        bell_x + 7.0
    } else {
        bell_x + (bell_w - 12.0) * 0.5
    };
    let bell_pulse = if unread_notifs > 0 && app.notif_pulse_t > 0.005 {
        1.0 + 0.16 * (app.notif_pulse_t as f32)
    } else {
        1.0
    };
    if (bell_pulse - 1.0).abs() > 0.002 {
        ctx.surf.set_transform(Matrix3x2::scale_around(
            bell_pulse,
            bell_pulse,
            Vector2::new(bell_icon_x + 6.0, btn_y + 12.0),
        ));
    }
    ctx.surf.draw_svg_icon(
        ctx.factories,
        "lucide:bell",
        (bell_icon_x, btn_y + 6.0),
        12.0,
        bell_col,
        1.6,
    );
    if (bell_pulse - 1.0).abs() > 0.002 {
        ctx.surf.set_transform(Matrix3x2::identity());
    }
    if unread_notifs > 0 {
        ctx.surf.draw_text(
            ctx.factories,
            notif_count_str,
            RectF::new(bell_icon_x + 15.0, btn_y, notif_count_w + 4.0, btn_sz),
            TextStyle::new(FontKind::Num, 11.0, SIGNAL_AMBER)
                .semibold()
                .align(HAlign::Left, VAlign::Center)
                .tabular(),
        );
    }
    if ctx.interactive {
        ctx.hits.push(bell_rect, HoverTarget::HeaderNotifBtn);
    }
    right_start = bell_x;

    // 3. Center: Unified 12-Tab Flight Nav Pill
    app.ensure_tab_active_widths(Some(ctx.factories));
    draw_flight_nav(
        app,
        ctx,
        ex + ew * 0.5,
        (left_end + 8.0, right_start - 8.0),
        (hy, hh),
        unread_notifs,
    );

    // Hairline divider below Unified Top Flight Bar
    ctx.surf.fill_rect(hx, 39.0, hw, 1.0, HAIRLINE);

    // Unobstructed Page Stage (y = 44 .. eh - 12)
    let py = 44.0;
    let ph = (eh - 56.0).max(120.0);
    let slide_ease = 1.0 - (1.0 - app.page_slide_t as f32).powi(3);
    let slide_x = if app.page_slide_t < 1.0 {
        18.0 * (app.page_slide_dir as f32) * (1.0 - slide_ease)
    } else {
        0.0
    };
    let slide_op = if app.page_slide_t < 1.0 {
        slide_ease
    } else {
        1.0
    };
    if slide_op < 0.999 {
        ctx.surf
            .push_layer(RectF::new(ex, py, ew, ph), slide_op, None, None);
    }
    let page_rect = RectF::new(ex + slide_x, py, ew, ph);
    match app.page {
        NotchPage::Media => draw_media_page(app, ctx, page_rect),
        NotchPage::Agenda => draw_agenda_page(app, ctx, page_rect),
        NotchPage::Focus => draw_focus_page(app, ctx, page_rect),
        NotchPage::Water => draw_water_page(app, ctx, page_rect),
        NotchPage::Pray => draw_pray_page(app, ctx, page_rect),
        NotchPage::Tasks => draw_tasks_page(app, ctx, page_rect),
        NotchPage::Shelf => draw_shelf_page(app, ctx, page_rect),
        NotchPage::Notifications => draw_notifications_page(app, ctx, page_rect),
        NotchPage::Clipboard => draw_clipboard_page(app, ctx, page_rect),
        NotchPage::Weather => draw_weather_page(app, ctx, page_rect),
        NotchPage::Action => draw_action_page(app, ctx, page_rect),
        NotchPage::System => draw_system_page(app, ctx, page_rect),
    }
    if slide_op < 0.999 {
        ctx.surf.pop_layer();
    }
}
