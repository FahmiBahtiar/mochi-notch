use chrono::{Local, Timelike};
use windows_numerics::{Matrix3x2, Vector2};

use crate::d2d::{D2dFactories, D2dSurface, FontKind, HAlign, VAlign};
use crate::features::agenda::render::draw_agenda_page;
use crate::features::clipboard::render::draw_clipboard_page;
use crate::features::companion::render::draw_companion_sprite;
use crate::features::companion::state::CompanionMode;
use crate::features::focus::render::draw_focus_page;
use crate::features::media::render::draw_media_page;
use crate::features::notifications::render::draw_notifications_page;
use crate::features::prayer::render::draw_pray_page;
use crate::features::shelf::render::draw_shelf_page;
use crate::features::tasks::render::draw_tasks_page;
use crate::features::water::render::draw_water_page;
use crate::features::weather::render::draw_weather_page;
use crate::features::widgets::render::{draw_icon_button, draw_icon_view};
use crate::state::{HoverTarget, NotchApp, NotchPage};
use crate::theme::{
    CAMERA_BRUSH, COPILOT_BLUE, Color, HOVER_FILL, MICROPHONE_BRUSH, PRESSED_FILL, TEXT_PRIMARY,
    TEXT_SECONDARY, WARNING_BRUSH,
};

use super::tab_dock::draw_bottom_tab_dock;
use super::{HitMap, RectF};

#[expect(
    clippy::too_many_arguments,
    reason = "renders full expanded notch view"
)]
pub(super) fn draw_expanded_view(
    app: &mut NotchApp,
    factories: &D2dFactories,
    surf: &mut D2dSurface,
    hits: &mut HitMap,
    ex: f32,
    ew: f32,
    eh: f32,
    interactive: bool,
) {
    // Top Bar (y = 8 .. 36): Left Cozmo+Page Pill, Center Live Clock Pill, Right Copilot+Settings
    let hx = ex + 18.0;
    let hy = 8.0;
    let hw = ew - 36.0;
    let hh = 28.0;
    let accent_glow = app.accent.lerp(TEXT_PRIMARY, 0.3);

    // Center: Live Clock Pill (HH:MM:SS + Date + Notification Bell)
    let now = Local::now();
    let today = now.date_naive();
    let time_str = format!("{:02}:{:02}:{:02}", now.hour(), now.minute(), now.second());
    let date_str = if ew >= 600.0 {
        app.lang.format_long_date(today)
    } else {
        app.lang.format_weekday_date(today)
    };
    let unread_notifs = app.unread_notifications_count();
    let notif_count_str = if unread_notifs > 99 {
        "99+".to_string()
    } else {
        unread_notifs.to_string()
    };
    let time_w = factories
        .measure_text(&time_str, FontKind::Ui, 12.5, true, true, 100.0, false)
        .0;
    let date_w = factories
        .measure_text(&date_str, FontKind::Ui, 11.0, false, false, 180.0, false)
        .0
        .min(if ew >= 600.0 { 170.0 } else { 92.0 });
    let notif_count_w = if unread_notifs > 0 {
        factories
            .measure_text(
                &notif_count_str,
                FontKind::Ui,
                10.5,
                true,
                true,
                40.0,
                false,
            )
            .0
    } else {
        0.0
    };
    let notif_seg_w = if unread_notifs > 0 {
        (16.0 + notif_count_w + 10.0).max(32.0)
    } else {
        24.0
    };
    let clock_h = 26.0_f32;
    let clock_y = hy + (hh - clock_h) * 0.5;
    let clock_w =
        (20.0 + time_w + 10.0 + date_w + 8.0 + notif_seg_w + 4.0).min((ew - 190.0).max(140.0));
    let clock_x = ex + (ew - clock_w) * 0.5;

    surf.fill_rounded_rect_radial_glow(
        clock_x,
        clock_y,
        clock_w,
        clock_h,
        13.0,
        clock_x + clock_w * 0.5,
        clock_y + clock_h * 0.5,
        clock_w * 0.6,
        clock_h * 0.9,
        accent_glow.with_alpha(0.16),
        Color::argb(0, 0, 0, 0),
    );
    surf.fill_rounded_rect(
        clock_x,
        clock_y,
        clock_w,
        clock_h,
        13.0,
        13.0,
        Color::argb(0x14, 0xFF, 0xFF, 0xFF),
    );
    surf.draw_rounded_rect(
        clock_x,
        clock_y,
        clock_w,
        clock_h,
        13.0,
        13.0,
        Color::argb(0x22, 0xFF, 0xFF, 0xFF),
        1.0,
        None,
    );
    let pulse = if app.reduce_motion {
        0.85
    } else {
        let phase = (now.timestamp_subsec_millis() as f32 / 1000.0) * std::f32::consts::TAU;
        0.55 + 0.45 * phase.sin()
    };
    surf.fill_ellipse(
        clock_x + 11.0,
        clock_y + clock_h * 0.5,
        2.4,
        2.4,
        accent_glow.with_alpha(pulse),
    );
    let tx_clock = clock_x + 18.0;
    surf.draw_text(
        factories,
        &time_str,
        tx_clock,
        clock_y,
        time_w + 2.0,
        clock_h,
        FontKind::Ui,
        12.5,
        true,
        TEXT_PRIMARY,
        HAlign::Left,
        VAlign::Center,
        true,
        false,
        false,
        false,
    );
    let sep_x = tx_clock + time_w + 4.0;
    surf.fill_ellipse(
        sep_x,
        clock_y + clock_h * 0.5,
        1.2,
        1.2,
        TEXT_SECONDARY.with_alpha(0.6),
    );
    let notif_x = clock_x + clock_w - notif_seg_w - 3.0;
    let dx_clock = sep_x + 5.0;
    let dw_avail = (notif_x - 6.0 - dx_clock).max(10.0);
    surf.draw_text(
        factories,
        &date_str,
        dx_clock,
        clock_y,
        dw_avail,
        clock_h,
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

    // Notification bell segment inside Live Clock Pill
    surf.fill_rect(
        notif_x - 3.0,
        clock_y + 6.0,
        1.0,
        clock_h - 12.0,
        Color::argb(0x22, 0xFF, 0xFF, 0xFF),
    );
    let notif_hovered = app.hover == HoverTarget::HeaderNotifBtn;
    let notif_pressed = app.pressed == HoverTarget::HeaderNotifBtn;
    let notif_on_page = app.page == NotchPage::Notifications;
    let notif_bg = if notif_pressed {
        PRESSED_FILL
    } else if notif_hovered {
        HOVER_FILL
    } else if unread_notifs > 0 {
        WARNING_BRUSH.with_alpha(0.18)
    } else if notif_on_page {
        accent_glow.with_alpha(0.20)
    } else {
        Color::argb(0, 0, 0, 0)
    };
    if notif_bg.a > 0.001 {
        surf.fill_rounded_rect(
            notif_x,
            clock_y + 2.0,
            notif_seg_w,
            clock_h - 4.0,
            11.0,
            11.0,
            notif_bg,
        );
    }
    let bell_col = if unread_notifs > 0 {
        WARNING_BRUSH
    } else if notif_hovered || notif_on_page {
        TEXT_PRIMARY
    } else {
        TEXT_SECONDARY
    };
    let bell_x = if unread_notifs > 0 {
        notif_x + 5.0
    } else {
        notif_x + (notif_seg_w - 14.0) * 0.5
    };
    let bell_pulse = if unread_notifs > 0 && app.notif_pulse_t > 0.005 {
        1.0 + 0.18 * (app.notif_pulse_t as f32)
    } else {
        1.0
    };
    if (bell_pulse - 1.0).abs() > 0.002 {
        surf.set_transform(Matrix3x2::scale_around(
            bell_pulse,
            bell_pulse,
            Vector2::new(bell_x + 7.0, clock_y + clock_h * 0.5),
        ));
    }
    surf.draw_text(
        factories,
        "\u{EA8F}",
        bell_x,
        clock_y,
        14.0,
        clock_h,
        FontKind::Icon,
        11.5,
        false,
        bell_col,
        HAlign::Center,
        VAlign::Center,
        false,
        false,
        false,
        false,
    );
    if (bell_pulse - 1.0).abs() > 0.002 {
        surf.set_transform(Matrix3x2::identity());
    }
    if unread_notifs > 0 {
        surf.draw_text(
            factories,
            &notif_count_str,
            bell_x + 14.0,
            clock_y,
            notif_count_w + 4.0,
            clock_h,
            FontKind::Ui,
            10.5,
            true,
            WARNING_BRUSH.lerp(TEXT_PRIMARY, 0.35),
            HAlign::Left,
            VAlign::Center,
            true,
            false,
            false,
            false,
        );
    }
    if interactive {
        hits.push(
            RectF {
                x: notif_x,
                y: clock_y,
                w: notif_seg_w + 3.0,
                h: clock_h,
            },
            HoverTarget::HeaderNotifBtn,
        );
    }

    // Right header: Optional Copilot button + Rotating Settings Gear
    let gear_size = 26.0_f32;
    let gear_x = hx + hw - gear_size;
    let gear_y = hy + (hh - gear_size) * 0.5;
    let gh = app.gear_hover_anim as f32;
    let gear_pressed = app.pressed == HoverTarget::SettingsBtn;
    let gear_bg = if gear_pressed {
        PRESSED_FILL
    } else {
        Color::argb(0x14, 0xFF, 0xFF, 0xFF).lerp(HOVER_FILL, gh)
    };
    let gear_border = Color::argb(0x1F, 0xFF, 0xFF, 0xFF).lerp(accent_glow.with_alpha(0.55), gh);
    surf.fill_ellipse(
        gear_x + gear_size * 0.5,
        gear_y + gear_size * 0.5,
        gear_size * 0.5,
        gear_size * 0.5,
        gear_bg,
    );
    surf.draw_ellipse(
        gear_x + gear_size * 0.5,
        gear_y + gear_size * 0.5,
        gear_size * 0.5 - 0.5,
        gear_size * 0.5 - 0.5,
        gear_border,
        1.0,
    );
    let gear_cx = gear_x + gear_size * 0.5;
    let gear_cy = gear_y + gear_size * 0.5;
    if gh > 0.005 {
        let g_scale = 1.0 + 0.12 * gh;
        surf.set_transform(
            Matrix3x2::rotation_around(gh * 45.0, Vector2::new(gear_cx, gear_cy))
                * Matrix3x2::scale_around(g_scale, g_scale, Vector2::new(gear_cx, gear_cy)),
        );
    }
    surf.draw_text(
        factories,
        "\u{E713}",
        gear_x,
        gear_y,
        gear_size,
        gear_size,
        FontKind::Icon,
        12.5,
        false,
        TEXT_SECONDARY.lerp(TEXT_PRIMARY, gh),
        HAlign::Center,
        VAlign::Center,
        false,
        false,
        false,
        false,
    );
    if gh > 0.005 {
        surf.set_transform(Matrix3x2::identity());
    }
    if interactive {
        hits.push(
            RectF {
                x: gear_x,
                y: gear_y,
                w: gear_size,
                h: gear_size,
            },
            HoverTarget::SettingsBtn,
        );
    }

    let show_copilot_btn = app.copilot_hooks_on && !app.privacy_shown();
    if show_copilot_btn {
        let cx_btn = gear_x - 32.0;
        let cy_btn = gear_y;
        let hovered = app.hover == HoverTarget::HeaderCopilotBtn;
        let pressed = app.pressed == HoverTarget::HeaderCopilotBtn;
        let bg = if pressed {
            PRESSED_FILL
        } else if hovered {
            HOVER_FILL
        } else {
            Color::argb(0x14, 0xFF, 0xFF, 0xFF)
        };
        let border = if hovered {
            COPILOT_BLUE.with_alpha(0.65)
        } else {
            Color::argb(0x1F, 0xFF, 0xFF, 0xFF)
        };
        surf.fill_ellipse(cx_btn + 13.0, cy_btn + 13.0, 13.0, 13.0, bg);
        surf.draw_ellipse(cx_btn + 13.0, cy_btn + 13.0, 12.5, 12.5, border, 1.0);
        draw_icon_view(
            factories,
            surf,
            "mark:copilot",
            None,
            cx_btn + 6.5,
            cy_btn + 6.5,
            13.0,
            COPILOT_BLUE,
        );
        if interactive {
            hits.push(
                RectF {
                    x: cx_btn,
                    y: cy_btn,
                    w: 26.0,
                    h: 26.0,
                },
                HoverTarget::HeaderCopilotBtn,
            );
        }
    }

    // Left header: Cozmo + Active Page Pill (or Privacy Pill) + optional RefreshButton
    let show_refresh = (app.page == NotchPage::Agenda
        && app.google_auth.lock().is_ok_and(|g| g.is_signed_in()))
        || (app.page == NotchPage::Tasks && app.store.data.settings.tasks_sync_enabled)
        || (app.page == NotchPage::Weather
            && app.store.data.settings.weather_latitude.is_some()
            && app.store.data.settings.weather_longitude.is_some());
    let extra_left_btns = if show_refresh { 32.0 } else { 0.0 };
    let left_max_w = (clock_x - hx - 8.0 - extra_left_btns).max(56.0);
    let pill_h_left = 26.0_f32;
    let pill_y_left = hy + (hh - pill_h_left) * 0.5;

    let used_left = if app.privacy_shown() {
        let mut content_w = 24.0_f32;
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
            16.0 + factories
                .measure_text(t, FontKind::Ui, 11.5, false, false, 100.0, false)
                .0
                .min(100.0)
        });
        let mic_w = mic_txt.as_ref().map_or(0.0, |t| {
            16.0 + factories
                .measure_text(t, FontKind::Ui, 11.5, false, false, 100.0, false)
                .0
                .min(100.0)
        });
        if cam_w > 0.0 {
            content_w += cam_w + if mic_w > 0.0 { 10.0 } else { 0.0 };
        }
        content_w += mic_w;
        let pw_left = (content_w + 14.0).min(left_max_w);
        surf.fill_rounded_rect(
            hx,
            pill_y_left,
            pw_left,
            pill_h_left,
            13.0,
            13.0,
            Color::argb(0x14, 0xFF, 0xFF, 0xFF),
        );
        surf.draw_rounded_rect(
            hx,
            pill_y_left,
            pw_left,
            pill_h_left,
            13.0,
            13.0,
            Color::argb(0x1F, 0xFF, 0xFF, 0xFF),
            1.0,
            None,
        );
        let mut cozmo = app.header_cozmo.clone();
        if cozmo.mode == CompanionMode::Still {
            cozmo.perch();
        }
        draw_companion_sprite(factories, surf, &cozmo, hx + 7.0, pill_y_left + 4.0, 18.0);
        let mut px = hx + 29.0;
        let max_end = hx + pw_left - 8.0;
        if let Some(ref txt) = cam_txt {
            surf.draw_text(
                factories,
                "\u{E722}",
                px,
                pill_y_left,
                14.0,
                pill_h_left,
                FontKind::Icon,
                11.5,
                false,
                CAMERA_BRUSH,
                HAlign::Left,
                VAlign::Center,
                false,
                false,
                false,
                false,
            );
            px += 16.0;
            let rem = (max_end - px).max(10.0);
            let tw = factories
                .measure_text(txt, FontKind::Ui, 11.5, false, false, rem, false)
                .0
                .min(rem);
            surf.draw_text(
                factories,
                txt,
                px,
                pill_y_left,
                tw,
                pill_h_left,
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
            px += tw + 10.0;
        }
        if let Some(ref txt) = mic_txt
            && px + 16.0 < max_end
        {
            let mg = if app.mic_muted {
                "\u{EC54}"
            } else {
                "\u{E720}"
            };
            surf.draw_text(
                factories,
                mg,
                px,
                pill_y_left,
                14.0,
                pill_h_left,
                FontKind::Icon,
                11.5,
                false,
                MICROPHONE_BRUSH,
                HAlign::Left,
                VAlign::Center,
                false,
                false,
                false,
                false,
            );
            px += 16.0;
            let rem = (max_end - px).max(10.0);
            let tw = factories
                .measure_text(txt, FontKind::Ui, 11.5, false, false, rem, false)
                .0
                .min(rem);
            surf.draw_text(
                factories,
                txt,
                px,
                pill_y_left,
                tw,
                pill_h_left,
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
        pw_left
    } else {
        let page_name = app.tab_label(app.page as usize);
        let nw = factories
            .measure_text(
                page_name,
                FontKind::Ui,
                11.5,
                true,
                false,
                (left_max_w - 38.0).max(20.0),
                false,
            )
            .0
            .min((left_max_w - 38.0).max(20.0));
        let pw_left = (30.0 + nw + 12.0).min(left_max_w);
        surf.fill_rounded_rect(
            hx,
            pill_y_left,
            pw_left,
            pill_h_left,
            13.0,
            13.0,
            Color::argb(0x14, 0xFF, 0xFF, 0xFF),
        );
        surf.draw_rounded_rect(
            hx,
            pill_y_left,
            pw_left,
            pill_h_left,
            13.0,
            13.0,
            Color::argb(0x1F, 0xFF, 0xFF, 0xFF),
            1.0,
            None,
        );
        let mut cozmo = app.header_cozmo.clone();
        if cozmo.mode == CompanionMode::Still {
            cozmo.perch();
        }
        draw_companion_sprite(factories, surf, &cozmo, hx + 7.0, pill_y_left + 4.0, 18.0);
        surf.draw_text(
            factories,
            page_name,
            hx + 29.0,
            pill_y_left,
            (pw_left - 38.0).max(10.0),
            pill_h_left,
            FontKind::Ui,
            11.5,
            true,
            TEXT_PRIMARY.with_alpha(0.92),
            HAlign::Left,
            VAlign::Center,
            false,
            false,
            true,
            false,
        );
        pw_left
    };

    if show_refresh {
        let rx = hx + used_left + 6.0;
        let ry = pill_y_left;
        surf.fill_ellipse(
            rx + 13.0,
            ry + 13.0,
            13.0,
            13.0,
            Color::argb(0x14, 0xFF, 0xFF, 0xFF),
        );
        surf.draw_ellipse(
            rx + 13.0,
            ry + 13.0,
            12.5,
            12.5,
            Color::argb(0x1F, 0xFF, 0xFF, 0xFF),
            1.0,
        );
        if app.refresh_angle > 0.1 {
            let rcx = rx + 13.0;
            let rcy = ry + 13.0;
            surf.set_transform(Matrix3x2::rotation_around(
                app.refresh_angle as f32,
                Vector2::new(rcx, rcy),
            ));
        }
        draw_icon_button(
            factories,
            surf,
            rx,
            ry,
            26.0,
            "\u{E72C}",
            11.5,
            TEXT_SECONDARY,
            app.hover == HoverTarget::RefreshBtn,
            app.pressed == HoverTarget::RefreshBtn,
        );
        surf.set_transform(Matrix3x2::identity());
        if interactive {
            hits.push(
                RectF {
                    x: rx,
                    y: ry,
                    w: 26.0,
                    h: 26.0,
                },
                HoverTarget::RefreshBtn,
            );
        }
    }

    // Subtle top hairline + soft accent glow under centered Live Clock
    surf.fill_rect(hx, 39.0, hw, 1.0, Color::argb(0x12, 0xFF, 0xFF, 0xFF));
    surf.push_clip(clock_x, 38.0, clock_w, 2.5);
    surf.fill_radial_glow(
        clock_x + clock_w * 0.5,
        39.0,
        clock_w * 0.65,
        2.5,
        accent_glow.with_alpha(0.55),
        Color::argb(0, 0, 0, 0),
    );
    surf.pop_clip();

    // Page content area (y = 42 .. eh - 38) with slide-in animation
    let py = 42.0;
    let ph = (eh - 80.0).max(100.0);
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
        surf.push_layer(ex, py, ew, ph, slide_op, None, None);
    }
    let px = ex + slide_x;
    match app.page {
        NotchPage::Media => {
            draw_media_page(app, factories, surf, hits, px, py, ew, ph, interactive)
        }
        NotchPage::Agenda => {
            draw_agenda_page(app, factories, surf, hits, px, py, ew, ph, interactive)
        }
        NotchPage::Focus => {
            draw_focus_page(app, factories, surf, hits, px, py, ew, ph, interactive)
        }
        NotchPage::Water => {
            draw_water_page(app, factories, surf, hits, px, py, ew, ph, interactive)
        }
        NotchPage::Pray => draw_pray_page(app, factories, surf, hits, px, py, ew, ph, interactive),
        NotchPage::Tasks => {
            draw_tasks_page(app, factories, surf, hits, px, py, ew, ph, interactive)
        }
        NotchPage::Shelf => {
            draw_shelf_page(app, factories, surf, hits, px, py, ew, ph, interactive)
        }
        NotchPage::Notifications => {
            draw_notifications_page(app, factories, surf, hits, px, py, ew, ph, interactive)
        }
        NotchPage::Clipboard => {
            draw_clipboard_page(app, factories, surf, hits, px, py, ew, ph, interactive)
        }
        NotchPage::Weather => {
            draw_weather_page(app, factories, surf, hits, px, py, ew, ph, interactive)
        }
    }
    if slide_op < 0.999 {
        surf.pop_layer();
    }

    draw_bottom_tab_dock(
        app,
        factories,
        surf,
        hits,
        ex,
        ew,
        eh,
        accent_glow,
        interactive,
    );
}
