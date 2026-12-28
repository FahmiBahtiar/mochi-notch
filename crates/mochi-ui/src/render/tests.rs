use super::*;
use crate::state::NotchPage;

fn init_d2d_test() -> D2dFactories {
    // SAFETY: Initializing COM STA for WIC factory in unit test.
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
    }
    D2dFactories::new().expect("D2D factories")
}

#[test]
fn hit_map_prefers_last_registered_target() {
    let mut map = HitMap::default();
    map.push(
        RectF {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 40.0,
        },
        HoverTarget::Notch,
    );
    map.push(
        RectF {
            x: 10.0,
            y: 10.0,
            w: 20.0,
            h: 20.0,
        },
        HoverTarget::Tab(2),
    );
    assert_eq!(map.hit_test(15.0, 15.0), HoverTarget::Tab(2));
    assert_eq!(map.hit_test(5.0, 5.0), HoverTarget::Notch);
    assert_eq!(map.hit_test(200.0, 5.0), HoverTarget::None);
}

#[test]
fn hits_are_usable_tracks_origin_geometry_and_motion() {
    let origin = HitMapOrigin {
        x: 100,
        y: 50,
        w: 400,
        h: 64,
        scale: 1.5,
    };

    // Same geometry, settled -> usable.
    assert!(hits_are_usable(&origin, 400.0, 64.0, (100, 50), 1.5, false));

    // A window size/position/DPI change mid-spring invalidates the map.
    assert!(!hits_are_usable(
        &origin,
        760.0,
        64.0,
        (100, 50),
        1.5,
        false
    ));
    assert!(!hits_are_usable(
        &origin,
        400.0,
        300.0,
        (100, 50),
        1.5,
        false
    ));
    assert!(!hits_are_usable(&origin, 400.0, 64.0, (96, 50), 1.5, false));
    assert!(!hits_are_usable(
        &origin,
        400.0,
        64.0,
        (100, 46),
        1.5,
        false
    ));
    assert!(!hits_are_usable(
        &origin,
        400.0,
        64.0,
        (100, 50),
        2.0,
        false
    ));

    // Mid-spring at the same geometry is still unusable: the rectangles belong to
    // a frame that is animating away.
    assert!(!hits_are_usable(&origin, 400.0, 64.0, (100, 50), 1.5, true));

    // Regression: `HitMapOrigin::from_window` records DIP dimensions at HiDPI scales
    // (125%, 150%, 200%) so `hits_are_usable` remains true on non-100% displays.
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
        let hidpi_origin = HitMapOrigin::from_window(240, 0, 644.0, 238.0, scale);
        assert!(
            hits_are_usable(&hidpi_origin, 644.0, 238.0, (240, 0), scale, false),
            "HiDPI origin must be usable at scale {scale}"
        );
    }
}

#[test]
fn settled_hit_map_survives_noop_update_targets() {
    let factories = init_d2d_test();
    let mut app = NotchApp::new(None, None, None, None);
    app.snap_all_springs();
    app.animating = false;
    app.fit_window(true);

    let mut surf = D2dSurface::new(&factories, 1200, 600, 1.0).expect("D2D surface");
    assert!(surf.begin_draw());
    let hits = render_notch(&mut app, &factories, &mut surf);
    surf.end_draw();

    let notch = hits.notch_rect.expect("notch rect");
    let origin = HitMapOrigin {
        x: 0,
        y: 0,
        w: app.window_w.round() as i32,
        h: app.window_h.round() as i32,
        scale: 1.0,
    };
    let center = (notch.x + notch.w * 0.5, notch.y + notch.h * 0.5);
    assert_eq!(hits.hit_test(center.0, center.1), HoverTarget::Notch);
    assert!(hits_are_usable(
        &origin,
        app.window_w,
        app.window_h,
        app.window_screen_origin,
        1.0,
        app.animating
    ));

    // `poll_periodic` and other state pollers call this repeatedly. Once the
    // springs are at their targets it has nothing to animate, so the already
    // rendered map must remain usable instead of being invalidated forever.
    let before = (
        app.width.target,
        app.height.target,
        app.radius.target,
        app.expand.target,
        app.hud.target,
        app.ambient.target,
        app.bubble.target,
        app.window_w,
        app.window_h,
        app.animating,
    );
    app.update_targets(Some(&factories));
    let after = (
        app.width.target,
        app.height.target,
        app.radius.target,
        app.expand.target,
        app.hud.target,
        app.ambient.target,
        app.bubble.target,
        app.window_w,
        app.window_h,
        app.animating,
    );
    assert_eq!(before, after, "no-op update_targets changed state");
    // The idle message loop only wakes on timer/messages; it does not step
    // animations. A no-op target refresh must not leave the settled map
    // unusable in that state.
    assert!(
        hits_are_usable(
            &origin,
            app.window_w,
            app.window_h,
            app.window_screen_origin,
            1.0,
            app.animating
        ),
        "settled hit map became unusable after a no-op target update"
    );
}

#[test]
fn notch_hit_rect_excludes_shown_bubble_band() {
    let factories = init_d2d_test();
    let mut app = NotchApp::new(None, None, None, None);
    app.update_targets(Some(&factories));
    app.snap_all_springs();
    app.fit_window(true);

    // Collapsed with no companions: the notch owns the full EAR-inflated band.
    let mut surf = D2dSurface::new(&factories, 1200, 600, 2.0).expect("D2D surface");
    assert!(surf.begin_draw());
    let plain = render_notch(&mut app, &factories, &mut surf);
    surf.end_draw();
    let plain = plain.notch_rect.expect("notch rect");
    let notch_w = app.width.value as f32;
    assert_eq!(plain.w, notch_w + 2.0 * EAR as f32);

    let hud = mochi_winrt::paths::HudMessage::new("lucide:bell", "bubble");
    app.bubble_item = Some(crate::state::BubbleItem {
        glyph: "lucide:bell".to_string(),
        badge: None,
        label: None,
        progress: None,
        warning: false,
        detail: hud,
        dim: false,
        activity_id: None,
        window: None,
    });
    app.update_targets(Some(&factories));
    // `update_bubble` re-derives the item from live activities, so drive the
    // spring directly instead.
    app.bubble.target = 1.0;
    app.bubble.snap();
    app.bubble.value = 1.0;
    app.fit_window(true);
    app.update_targets(Some(&factories));
    app.snap_all_springs();
    surf.ensure_size(
        (app.window_w * 2.0).ceil() as i32,
        (app.window_h * 2.0).ceil() as i32,
        2.0,
    );
    assert!(surf.begin_draw());
    let bubbled = render_notch(&mut app, &factories, &mut surf);
    surf.end_draw();
    let notch = bubbled.notch_rect.expect("notch rect");
    let bubble = bubbled.bubble_rect.expect("bubble rect");
    assert!(notch.w < plain.w, "bubble band was not trimmed");
    assert!(
        notch.x + notch.w <= bubble.x,
        "notch rect overlaps the bubble"
    );
}

#[test]
fn offscreen_d2d_renders_compact_and_expanded_pages() {
    let factories = init_d2d_test();
    let mut app = NotchApp::new(None, None, None, None);
    app.update_targets(Some(&factories));
    app.snap_all_springs();
    app.fit_window(true);

    let mut surf = D2dSurface::new(&factories, 1200, 600, 2.0).expect("D2D surface");
    assert!(surf.begin_draw());
    let hits = render_notch(&mut app, &factories, &mut surf);
    surf.end_draw();
    assert!(hits.notch_rect.is_some());

    for page in NotchPage::ALL {
        if page == NotchPage::System {
            app.apply_system_snapshot(mochi_winrt::sysinfo::probe_snapshot_once());
        }
        app.select_page(page, Some(&factories));
        app.set_expanded(true, Some(&factories));
        app.snap_all_springs();
        app.fit_window(true);
        let pw = (app.window_w * 2.0).ceil() as i32;
        let ph = (app.window_h * 2.0).ceil() as i32;
        surf.ensure_size(pw, ph, 2.0);
        assert!(surf.begin_draw());
        let page_hits = render_notch(&mut app, &factories, &mut surf);
        surf.end_draw();
        assert!(
            page_hits
                .items
                .iter()
                .any(|(_, t)| matches!(t, HoverTarget::Tab(_)))
        );
    }
}

#[test]
fn offscreen_d2d_renders_custom_agent_marks_and_mochi_icon() {
    let factories = init_d2d_test();
    let mut app = NotchApp::new(None, None, None, None);
    for (id, icon) in [
        ("a1", "claude"),
        ("a2", "cursor"),
        ("a3", "codex"),
        ("a4", "copilot"),
        ("a5", "antigravity"),
    ] {
        let req = serde_json::json!({
            "op": "set",
            "id": id,
            "title": icon,
            "text": "running",
            "icon": icon,
        })
        .to_string();
        assert_eq!(app.handle_activity(&req, Some(&factories)), "ok");
    }
    app.set_expanded(true, Some(&factories));
    app.snap_all_springs();
    app.fit_window(true);

    let pw = (app.window_w * 2.0).ceil() as i32;
    let ph = (app.window_h * 2.0).ceil() as i32;
    let mut surf = D2dSurface::new(&factories, pw, ph, 2.0).expect("D2D surface");
    assert!(surf.begin_draw());
    let hits = render_notch(&mut app, &factories, &mut surf);
    surf.end_draw();
    assert!(hits.panel_rect.is_some());

    let h32 = crate::window::load_ico_from_bytes(crate::theme::MOCHI_ICO, 32);
    let h16 = crate::window::load_ico_from_bytes(crate::theme::MOCHI_ICO, 16);
    assert!(!h32.is_invalid());
    assert!(!h16.is_invalid());
    // SAFETY: Destroying test HICON handles.
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(h32);
        let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(h16);
    }
}

#[test]
fn offscreen_d2d_renders_pure_eyes_kaomoji_states() {
    let factories = init_d2d_test();
    let mut surf = D2dSurface::new(&factories, 200, 200, 2.0).expect("D2D surface");
    let mut anim = CompanionAnimator::default();
    for action in ["idle", "yes", "jump", "alert", "no", "thinking", "sleep"] {
        match action {
            "idle" => anim.perch(),
            "yes" => anim.nod(),
            "jump" => anim.fly(),
            "alert" => anim.caw(),
            "no" => anim.shake(),
            "thinking" => {
                anim.perch();
                anim.state = "thinking".to_string();
            }
            "sleep" => anim.sleep(),
            _ => {}
        }
        assert!(surf.begin_draw());
        draw_companion_sprite(&factories, &mut surf, &anim, 10.0, 10.0, 64.0);
        surf.end_draw();
    }
}

#[test]
fn offscreen_d2d_renders_drag_approach_drop_zone_and_burst() {
    let factories = init_d2d_test();
    let mut app = NotchApp::new(None, None, None, None);
    let mut surf = D2dSurface::new(&factories, 1600, 600, 2.0).expect("D2D surface");

    // Stage 1: Magnetic approach on collapsed notch
    app.on_drag_approach((322.0, 56.0), 0.85, Some(&factories));
    app.snap_all_springs();
    app.drag_approach = 0.85;
    app.fit_window(true);
    surf.ensure_size(
        (app.window_w * 2.0).ceil() as i32,
        (app.window_h * 2.0).ceil() as i32,
        2.0,
    );
    assert!(surf.begin_draw());
    render_notch(&mut app, &factories, &mut surf);
    surf.end_draw();

    // Stage 2: Active drop zone in Shelf
    app.on_drag_enter(3, (420.0, 110.0), Some(&factories));
    app.snap_all_springs();
    app.drag_anim = 1.0;
    app.fit_window(true);
    surf.ensure_size(
        (app.window_w * 2.0).ceil() as i32,
        (app.window_h * 2.0).ceil() as i32,
        2.0,
    );
    assert!(surf.begin_draw());
    render_notch(&mut app, &factories, &mut surf);
    surf.end_draw();

    // Stage 3: Drop burst ripple
    let tmp = std::env::temp_dir().join("mochi-render-drop-test.txt");
    let _ = std::fs::write(&tmp, b"drop");
    app.on_drag_drop(
        &[tmp.to_string_lossy().into_owned()],
        Some((420.0, 110.0)),
        Some(&factories),
    );
    let _ = std::fs::remove_file(&tmp);
    app.snap_all_springs();
    app.drop_burst_t = 0.35;
    app.shelf_flash_t = 0.8;
    assert!(surf.begin_draw());
    render_notch(&mut app, &factories, &mut surf);
    surf.end_draw();
}

#[test]
fn offscreen_d2d_renders_hud_and_bubble_cleanly() {
    use crate::features::activities::state::BubbleItem;
    use mochi_winrt::paths::{HudKind, HudMessage};

    let factories = init_d2d_test();
    let mut app = NotchApp::new(None, None, None, None);
    let mut surf = D2dSurface::new(&factories, 1200, 600, 2.0).expect("D2D surface");

    let mut hud_msg = HudMessage::new("lucide:volume-2", "Volume");
    hud_msg.kind = HudKind::Volume;
    hud_msg.value = Some("65%".to_string());
    hud_msg.level = Some(0.65);
    app.show_hud(hud_msg.clone(), Some(&factories));
    app.snap_all_springs();
    app.fit_window(true);
    surf.ensure_size(
        (app.window_w * 2.0).ceil() as i32,
        (app.window_h * 2.0).ceil() as i32,
        2.0,
    );
    assert!(surf.begin_draw());
    let hud_hits = render_notch(&mut app, &factories, &mut surf);
    surf.end_draw();
    assert!(hud_hits.notch_rect.is_some());

    app.bubble_item = Some(BubbleItem {
        glyph: "lucide:droplets".to_string(),
        label: Some("250 ml".to_string()),
        progress: Some(0.5),
        warning: false,
        detail: hud_msg,
        dim: false,
        badge: Some("1".to_string()),
        activity_id: None,
        window: None,
    });
    app.bubble.target = 1.0;
    app.snap_all_springs();
    app.fit_window(true);
    surf.ensure_size(
        (app.window_w * 2.0).ceil() as i32,
        (app.window_h * 2.0).ceil() as i32,
        2.0,
    );
    assert!(surf.begin_draw());
    let bubble_hits = render_notch(&mut app, &factories, &mut surf);
    surf.end_draw();
    assert!(bubble_hits.bubble_rect.is_some());
}

#[test]
fn header_buttons_never_overlapped_by_tab_dock_on_any_page() {
    let factories = init_d2d_test();
    let mut app = NotchApp::new(None, None, None, None);
    app.copilot_hooks_on = true;
    for n in 0..12 {
        app.push_notification(mochi_winrt::mochi_notifications::port::NewNotification {
            win_id: Some(n),
            source: "Test".to_string(),
            glyph: "lucide:bell".to_string(),
            title: format!("Unread {n}"),
            body: String::new(),
            at: chrono::Local::now().naive_local(),
            warning: false,
            unread: true,
        });
    }
    let mut surf = D2dSurface::new(&factories, 1800, 600, 2.0).expect("D2D surface");

    for privacy in [false, true] {
        app.mic_apps = if privacy {
            vec!["Google Chrome".to_string()]
        } else {
            Vec::new()
        };
        for page in NotchPage::ALL {
            if page == NotchPage::System {
                app.apply_system_snapshot(mochi_winrt::sysinfo::probe_snapshot_once());
            }
            app.select_page(page, Some(&factories));
            app.set_expanded(true, Some(&factories));
            app.snap_all_springs();
            app.fit_window(true);
            let pw = (app.window_w * 2.0).ceil() as i32;
            let ph = (app.window_h * 2.0).ceil() as i32;
            surf.ensure_size(pw, ph, 2.0);
            assert!(surf.begin_draw());
            let hits = render_notch(&mut app, &factories, &mut surf);
            surf.end_draw();

            let gear_rect = hits
                .items
                .iter()
                .find(|(_, t)| *t == HoverTarget::SettingsBtn)
                .map(|(r, _)| *r)
                .expect("SettingsBtn hit rect");
            let gx = gear_rect.x + gear_rect.w * 0.5;
            let gy = gear_rect.y + gear_rect.h * 0.5;
            assert_eq!(
                hits.hit_test(gx, gy),
                HoverTarget::SettingsBtn,
                "SettingsBtn overlapped on {page:?} (privacy={privacy})"
            );

            let bell_rect = hits
                .items
                .iter()
                .find(|(_, t)| *t == HoverTarget::HeaderNotifBtn)
                .map(|(r, _)| *r)
                .expect("HeaderNotifBtn hit rect");
            let bx = bell_rect.x + bell_rect.w * 0.5;
            let by = bell_rect.y + bell_rect.h * 0.5;
            assert_eq!(
                hits.hit_test(bx, by),
                HoverTarget::HeaderNotifBtn,
                "HeaderNotifBtn overlapped on {page:?} (privacy={privacy})"
            );
        }
    }
}
