use super::*;
use crate::state::NotchPage;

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
fn offscreen_d2d_renders_compact_and_expanded_pages() {
    // SAFETY: Initializing COM STA for WIC factory in unit test.
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
    }
    let factories = D2dFactories::new().expect("D2D factories");
    let mut app = NotchApp::new(None, None, None, None);
    app.update_targets(Some(&factories));
    app.snap_all_springs();
    app.fit_window(true);

    let mut surf = D2dSurface::new(&factories, 1200, 600, 2.0).expect("D2D surface");
    assert!(surf.begin_draw());
    let hits = render_notch(&mut app, &factories, &mut surf);
    surf.end_draw();
    assert!(hits.notch_rect.is_some());

    for page in [
        NotchPage::Media,
        NotchPage::Agenda,
        NotchPage::Focus,
        NotchPage::Water,
        NotchPage::Pray,
        NotchPage::Tasks,
        NotchPage::Shelf,
        NotchPage::Notifications,
        NotchPage::Clipboard,
        NotchPage::Weather,
    ] {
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
    // SAFETY: Initializing COM STA for WIC factory in unit test.
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
    }
    let factories = D2dFactories::new().expect("D2D factories");
    let mut app = NotchApp::new(None, None, None, None);
    for (id, icon) in [
        ("a1", "claude"),
        ("a2", "cursor"),
        ("a3", "codex"),
        ("a4", "copilot"),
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
    // SAFETY: Initializing COM STA for WIC factory in unit test.
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
    }
    let factories = D2dFactories::new().expect("D2D factories");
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
    // SAFETY: Initializing COM STA for WIC factory in unit test.
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
    }
    let factories = D2dFactories::new().expect("D2D factories");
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
