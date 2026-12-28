use std::time::Duration;

use super::*;
use chrono::Local;
use mochi_winrt::calendar::CalendarEvent;
use mochi_winrt::clipboard::ClipboardPayload;
use mochi_winrt::lyrics::Lyrics;
use mochi_winrt::media::MediaState;
use mochi_winrt::notifications::NotificationEvent;
use mochi_winrt::paths::{HudKind, HudMessage};

fn make_media(title: &str, is_playing: bool, position_secs: f64) -> MediaState {
    MediaState {
        title: title.to_string(),
        artist: "Artist".to_string(),
        source_app: String::new(),
        is_playing,
        position_secs,
        duration_secs: 60.0,
        position_updated_at: Instant::now(),
        playback_rate: 1.0,
        thumbnail_bytes: None,
        thumbnail_id: 0,
    }
}

#[test]
fn spring_and_bench_transitions_converge() {
    let mut app = NotchApp::new(
        Some("transitions".to_string()),
        Some("default".to_string()),
        None,
        None,
    );
    app.start_bench(None);
    assert!(app.bench_next_step_at.is_some());
    app.show_page("media", 300, None);
    for _ in 0..200 {
        app.step_animations(0.01);
    }
    assert!(app.expanded);
    assert!((app.width.value - EXPANDED_WIDE.0).abs() < 1.0);
    assert!((app.height.value - EXPANDED_WIDE.1).abs() < 1.0);
}

#[test]
fn expanded_panel_survives_stale_hit_map_during_expand_animation() {
    let mut app = NotchApp::new(None, None, None, None);
    app.snap_all_springs();
    app.animating = false;

    // The notch click path expands without pinning.
    app.set_expanded(true, None);
    assert!(app.expanded);
    assert!(app.animating, "test setup: expand spring must be in flight");
    app.hover = HoverTarget::Notch;

    // During the spring `hits_current` refuses the map, so both mouse-move
    // paths see HoverTarget::None and arm the 350 ms collapse deadline.
    app.hover = HoverTarget::None;
    if !app.is_dragging_slider()
        && app.task_input.is_empty()
        && !app.agent_prompt_focused
        && app.agent_prompt_input.is_empty()
    {
        app.pending_expand = false;
        app.hover_deadline = Some(Instant::now() + Duration::from_millis(350));
    }

    std::thread::sleep(Duration::from_millis(400));
    app.poll_periodic(None);
    assert!(
        app.expanded,
        "panel collapsed while its hit map was merely stale during expansion"
    );
}

#[test]
fn expanded_panel_closes_after_cursor_leaves_during_animation() {
    let mut app = NotchApp::new(None, None, None, None);
    app.snap_all_springs();
    app.animating = false;

    app.set_expanded(true, None);
    assert!(app.animating, "test setup: expand spring must be in flight");

    // Cursor leaves while the spring is still running: a real leave arms the
    // 350 ms collapse deadline, exactly like the mouse-move/mouse-leave paths.
    // A far-outside client position is what those paths record via cursor_dip.
    app.cursor_dip = (10_000.0, 10_000.0);
    if !app.is_dragging_slider()
        && app.task_input.is_empty()
        && !app.agent_prompt_focused
        && app.agent_prompt_input.is_empty()
    {
        app.pending_expand = false;
        app.hover_deadline = Some(Instant::now() + Duration::from_millis(350));
    }

    // Spring settles; from here the cursor is known to be outside.
    for _ in 0..600 {
        let _ = app.step_animations(1.0 / 60.0);
        if !app.animating {
            break;
        }
    }
    assert!(!app.animating, "test setup: spring must settle");

    assert!(
        app.cursor_dip_is_outside_expanded(),
        "setup: far-outside cursor_dip should read as outside the panel"
    );
    assert!(
        app.hover_deadline.is_some(),
        "setup: collapse deadline was dropped before poll_periodic"
    );
    std::thread::sleep(Duration::from_millis(400));
    app.poll_periodic(None);
    assert!(
        !app.expanded,
        "panel stayed open after the cursor left and the spring settled"
    );
}

#[test]
fn hover_transition_distinguishes_stale_map_miss_from_real_leave() {
    use super::HoverTransition;

    // Real leave against a usable map: arm the collapse.
    assert_eq!(
        HoverTransition::from(true, HoverTarget::Tab(1), HoverTarget::None, false, true),
        HoverTransition::LeaveExpanded
    );
    // Same None while the map is stale (spring in flight): unknown, hold.
    assert_eq!(
        HoverTransition::from(true, HoverTarget::Tab(1), HoverTarget::None, false, false),
        HoverTransition::Hold
    );
    // No previous hover: nothing to leave, stale or not.
    assert_eq!(
        HoverTransition::from(true, HoverTarget::None, HoverTarget::None, false, true),
        HoverTransition::Hold
    );
    // Entry while collapsed needs a usable map.
    assert_eq!(
        HoverTransition::from(false, HoverTarget::None, HoverTarget::Notch, true, true),
        HoverTransition::EnterCollapsed
    );
    assert_eq!(
        HoverTransition::from(false, HoverTarget::None, HoverTarget::Notch, true, false),
        HoverTransition::Hold
    );
    // Moving between targets while expanded needs no deadline work.
    assert_eq!(
        HoverTransition::from(true, HoverTarget::Tab(1), HoverTarget::Tab(2), false, true),
        HoverTransition::HoverInside
    );
}

#[test]
fn activity_and_hud_lifecycle() {
    let mut app = NotchApp::new(None, None, None, None);
    let reply = app.handle_activity(
        r#"{"op":"set","id":"build","title":"cargo","text":"compiling","progress":0.5}"#,
        None,
    );
    assert_eq!(reply, "ok");
    assert_eq!(app.activities.len(), 1);
    assert!(app.bubble_item.is_some());

    let end_reply = app.handle_activity(r#"{"op":"end","id":"build"}"#, None);
    assert_eq!(end_reply, "ok");
    assert!(app.activities.is_empty());
}

#[test]
fn gaze_does_not_stick_left_when_cursor_is_still() {
    let mut gaze = GazeState::default();
    for _ in 0..120 {
        gaze.step(0.05, false, false, Some((0.0, 0.0)), Some((-322.0, -15.0)));
    }
    assert!(
        gaze.norm_x.abs() < 0.85,
        "gaze should not stay pinned hard left when cursor is still: {}",
        gaze.norm_x
    );
}

#[test]
fn hidden_notch_stops_continuous_frames_and_hud_reserves_privacy_room() {
    let mut app = NotchApp::new(None, None, None, None);
    app.ambient_shown = true;
    app.visor_gaze.trigger_blink(false);
    assert!(app.needs_continuous_frames());
    app.hidden_by_user = true;
    assert!(!app.needs_continuous_frames());

    app.hidden_by_user = false;
    app.session_locked = true;
    assert!(!app.needs_continuous_frames());
    app.session_locked = false;

    app.ambient_shown = false;
    app.camera_apps = vec!["obs64.exe".to_string()];
    app.hud_active = true;
    app.hud_width = 220.0;
    app.update_targets(None);
    assert!(
        app.width.target > 220.0,
        "HUD target width should reserve room for privacy dots: {}",
        app.width.target
    );
}

#[test]
fn idle_clock_companion_and_paused_focus_sleep_continuous_frames() {
    let mut app = NotchApp::new(None, None, None, None);
    app.snap_all_springs();
    app.animating = false;
    // Settle initial perch blink until continuous frames sleep
    for _ in 0..120 {
        app.step_animations(0.033);
        if !app.needs_continuous_frames() {
            break;
        }
    }
    assert!(!app.needs_continuous_frames());

    // Moving cursor wakes clock_companion via poll_idle_gaze
    assert!(app.poll_idle_gaze(Some((200.0, 200.0))));
    assert!(app.needs_continuous_frames());

    // Paused focus page does not force continuous frames once settled
    app.focus.start();
    app.focus.pause();
    app.show_page("focus", 300, None);
    for _ in 0..200 {
        app.step_animations(0.033);
        if !app.needs_continuous_frames() {
            break;
        }
    }
    assert!(!app.needs_continuous_frames());
}

#[test]
fn compact_media_width_adapts_to_lyric_length() {
    let mut app = NotchApp::new(None, None, None, None);
    let lrc = "[00:00.00]Hi\n[00:10.00]This is a much longer lyric line that should widen the compact notch";
    let media = make_media("Song", false, 1.0);
    app.apply_media_snapshot(Some(media.clone()), None, None);
    app.set_lyrics(Lyrics::parse(lrc), None);
    let short_w = app.width.target;

    let mut media_long = media;
    media_long.position_secs = 12.0;
    app.apply_media_snapshot(Some(media_long), None, None);
    let long_w = app.width.target;

    assert!(
        long_w > short_w + 100.0,
        "expected long lyric width ({long_w}) > short lyric width ({short_w})"
    );
}

#[test]
fn smooth_equalizer_animates_and_settles_on_pause() {
    let mut app = NotchApp::new(None, None, None, None);
    let mut media = make_media("Song", true, 1.0);
    app.apply_media_snapshot(Some(media.clone()), None, None);
    for _ in 0..30 {
        app.step_animations(0.01);
    }
    assert!(app.equalizer_bars.iter().any(|&b| b > 0.25));

    media.is_playing = false;
    app.apply_media_snapshot(Some(media), None, None);
    assert!(app.needs_continuous_frames());
    for _ in 0..120 {
        app.step_animations(0.01);
    }
    assert!(app.equalizer_bars.iter().all(|&b| (b - 0.18).abs() < 0.01));
    assert!(!app.needs_continuous_frames());
}

#[test]
fn calendar_month_navigation_and_date_filtering() {
    let mut app = NotchApp::new(None, None, None, None);
    app.calendar_view_year = 2026;
    app.calendar_view_month = 12;
    app.step_calendar_month(1);
    assert_eq!((app.calendar_view_year, app.calendar_view_month), (2027, 1));
    app.step_calendar_month(-1);
    assert_eq!(
        (app.calendar_view_year, app.calendar_view_month),
        (2026, 12)
    );

    let target_day = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
    app.calendar_events.push(CalendarEvent {
        id: "ev1".to_string(),
        title: "Holiday Sync".to_string(),
        start: target_day.and_hms_opt(10, 0, 0).unwrap(),
        end: target_day.and_hms_opt(11, 0, 0).unwrap(),
        all_day: false,
        meeting_url: None,
        key: "ev1".to_string(),
    });
    assert!(app.calendar_has_event_on(target_day));
    app.calendar_selected_date = target_day;
    let rows = app.build_agenda_rows_for_selected();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].title, "Holiday Sync");
}

#[test]
fn drag_approach_enter_leave_and_drop_lifecycle() {
    let mut app = NotchApp::new(None, None, None, None);
    assert!(!app.expanded);

    // Stage 1: Magnetic approach swells compact notch
    let base_w = app.width.target;
    app.on_drag_approach((322.0, 60.0), 0.8, None);
    assert!(app.drag_approaching);
    assert!(app.width.target > base_w + 20.0);
    assert!(app.needs_continuous_frames());

    // Stage 2: DragEnter opens Shelf and activates drop_hinting
    app.on_drag_enter(3, (322.0, 20.0), None);
    assert!(!app.drag_approaching);
    assert!(app.drop_hinting);
    assert!(app.expanded);
    assert_eq!(app.page, NotchPage::Shelf);
    assert_eq!(app.drag_file_count, 3);
    assert!(app.drag_opened_notch);

    // DragLeave collapses back if drag opened the notch
    app.on_drag_leave(None);
    assert!(!app.drop_hinting);
    assert!(!app.expanded);

    // Stage 3: Drop triggers burst ripple and keeps Shelf open
    app.on_drag_enter(1, (322.0, 20.0), None);
    let tmp = std::env::temp_dir().join("mochi-drag-test.txt");
    let _ = std::fs::write(&tmp, b"hello");
    app.on_drag_drop(
        &[tmp.to_string_lossy().into_owned()],
        Some((322.0, 100.0)),
        None,
    );
    let _ = std::fs::remove_file(&tmp);
    assert!(!app.drop_hinting);
    assert!(app.expanded);
    assert_eq!(app.page, NotchPage::Shelf);
    assert_eq!(app.drop_burst_t, 0.0);
    assert!(app.shelf_flash_t > 0.9);
    assert_eq!(app.shelf_flash_count, 1);
    for _ in 0..120 {
        app.step_animations(0.01);
    }
    assert!((app.drop_burst_t - 1.0).abs() < 0.01);
    assert!(app.shelf_flash_t < 0.01);
}

#[test]
fn notification_center_records_and_deduplicates_windows_toasts() {
    let mut app = NotchApp::new(None, None, None, None);
    let now = Local::now().naive_local();
    let sn = mochi_winrt::notifications::SystemNotification {
        win_id: 42,
        app_name: "WhatsApp".to_string(),
        title: "Alex".to_string(),
        body: "Ping".to_string(),
        timestamp: now,
    };
    app.handle_notification_event(NotificationEvent::Added(sn.clone()), None);
    app.handle_notification_event(NotificationEvent::Added(sn), None);
    assert_eq!(app.notifications.items.len(), 1);
    assert_eq!(app.unread_notifications_count(), 1);
    assert!(app.hud_active);

    app.mark_all_notifications_read();
    assert_eq!(app.unread_notifications_count(), 0);

    app.handle_notification_event(NotificationEvent::Removed(42), None);
    assert!(app.notifications.items.is_empty());
}

#[test]
fn clipboard_history_captures_dedups_pins_and_clears() {
    let mut app = NotchApp::new(None, None, None, None);
    app.capture_clipboard_payload(
        10,
        ClipboardPayload::Text("first snippet".to_string()),
        None,
    );
    app.capture_clipboard_payload(
        11,
        ClipboardPayload::Text("second\nmultiline".to_string()),
        None,
    );
    assert_eq!(app.clipboard_items.len(), 2);
    assert_eq!(app.clipboard_items[0].title, "second");

    // Duplicate text moves back to top without creating a duplicate entry
    app.capture_clipboard_payload(
        12,
        ClipboardPayload::Text("first snippet".to_string()),
        None,
    );
    assert_eq!(app.clipboard_items.len(), 2);
    assert_eq!(app.clipboard_items[0].title, "first snippet");

    // Pinning keeps item at top even when new items arrive
    app.toggle_pin_clipboard_item(0);
    assert!(app.clipboard_items[0].pinned);
    app.capture_clipboard_payload(
        13,
        ClipboardPayload::Text("third snippet".to_string()),
        None,
    );
    assert_eq!(app.clipboard_items.len(), 3);
    assert_eq!(app.clipboard_items[0].title, "first snippet");
    assert_eq!(app.clipboard_items[1].title, "third snippet");

    // Clear removes unpinned items first, keeping pinned items
    app.clear_clipboard_history();
    assert_eq!(app.clipboard_items.len(), 1);
    assert!(app.clipboard_items[0].pinned);

    // Second clear removes remaining pinned items
    app.clear_clipboard_history();
    assert!(app.clipboard_items.is_empty());
}

#[test]
fn prayer_schedule_and_notifications_fire_once_per_prayer() {
    let mut app = NotchApp::new(None, None, None, None);
    app.recompute_prayer_schedule();
    let sched = app.pray_schedule.clone().expect("prayer schedule");
    assert_eq!(sched.prayers.len(), 5);

    let target = sched.prayers[3].time;
    app.check_prayer_notifications(target + chrono::Duration::seconds(5), None);
    assert!(app.hud_active);
    assert_eq!(app.notifications.items.len(), 1);

    // Calling again within the 90s window does not duplicate the notification
    app.check_prayer_notifications(target + chrono::Duration::seconds(20), None);
    assert_eq!(app.notifications.items.len(), 1);
}

#[test]
fn tasks_generate_unique_ids_and_preserve_across_sync() {
    let mut app = NotchApp::new(None, None, None, None);
    app.add_task("Call Ana at 3pm");
    app.add_task("Buy milk");
    assert_eq!(app.store.data.tasks.len(), 2);
    let id0 = app.store.data.tasks[0].id.clone();
    let id1 = app.store.data.tasks[1].id.clone();
    assert_ne!(id0, id1);

    let due = app.store.data.tasks[0].due.as_deref().unwrap();
    let today = Local::now().date_naive();
    let tomorrow = today + chrono::Duration::days(1);
    assert!(
        due.starts_with(&today.format("%Y-%m-%d").to_string())
            || due.starts_with(&tomorrow.format("%Y-%m-%d").to_string()),
        "unexpected due date: {due}"
    );

    app.apply_remote_tasks_snapshot(
        vec![],
        "list-1".to_string(),
        &[mochi_winrt::tasks::RemoteTask {
            id: "g-1".to_string(),
            title: "Remote task".to_string(),
            done: false,
            due_date: None,
        }],
    );
    assert_eq!(app.store.data.tasks.len(), 3);
    assert!(app.store.data.tasks.iter().any(|t| t.id == id0));
    assert!(app.store.data.tasks.iter().any(|t| t.id == id1));
    let remote = app
        .store
        .data
        .tasks
        .iter()
        .find(|t| t.google_id.as_deref() == Some("g-1"))
        .unwrap();
    let remote_id = remote.id.clone();
    assert!(!remote_id.starts_with("sync-"));

    app.apply_remote_tasks_snapshot(
        vec![],
        "list-1".to_string(),
        &[mochi_winrt::tasks::RemoteTask {
            id: "g-1".to_string(),
            title: "Remote task updated".to_string(),
            done: false,
            due_date: None,
        }],
    );
    let remote_after = app
        .store
        .data
        .tasks
        .iter()
        .find(|t| t.google_id.as_deref() == Some("g-1"))
        .unwrap();
    assert_eq!(remote_after.id, remote_id);
    assert_eq!(remote_after.text, "Remote task updated");
}

#[test]
fn frame_pacing_tiers_and_bubble_dedup_prevent_idle_wakeups() {
    let mut app = NotchApp::new(None, None, None, None);
    app.snap_all_springs();
    app.animating = false;
    app.dirty = false;
    for _ in 0..120 {
        app.step_animations(0.033);
        if app.frame_pacing() == FramePacing::Idle {
            break;
        }
    }
    assert_eq!(app.frame_pacing(), FramePacing::Idle);
    assert!(app.window_w < 300.0 && app.window_h < 100.0);

    // Running activity uses Ambient pacing (24 FPS), not Transition (60 FPS)
    let reply = app.handle_activity(
        r#"{"op":"set","id":"build","title":"cargo","text":"compiling","state":"running"}"#,
        None,
    );
    assert_eq!(reply, "ok");
    app.hide_hud(None);
    app.snap_all_springs();
    app.animating = false;
    for _ in 0..120 {
        app.step_animations(0.033);
        if app.frame_pacing() == FramePacing::Ambient {
            break;
        }
    }
    assert_eq!(app.frame_pacing(), FramePacing::Ambient);

    // Repeated update_bubble with identical state must not mark dirty
    app.dirty = false;
    app.update_bubble();
    assert!(!app.dirty);

    // Distant desktop cursor is ignored by is_cursor_near_notch
    app.window_screen_origin = (600, 0);
    app.window_scale = 1.0;
    assert!(!app.is_cursor_near_notch((100, 600)));
    assert!(app.is_cursor_near_notch((600 + (app.window_w as i32) / 2, 20)));
}

#[test]
fn apply_language_setting_updates_live_language_and_online_config() {
    let mut app = NotchApp::new(None, None, None, None);
    app.store.data.settings.language = Some("id".to_string());
    app.apply_language_setting(None);
    assert_eq!(app.lang, Language::Id);
    assert_eq!(app.live_lang.get(), Language::Id);
    assert_eq!(app.current_online_config().lang, Language::Id);

    app.store.data.settings.language = Some("en".to_string());
    app.apply_language_setting(None);
    assert_eq!(app.lang, Language::En);
    assert_eq!(app.live_lang.get(), Language::En);
    assert_eq!(app.current_online_config().lang, Language::En);
}

#[test]
fn focus_dirties_once_per_second_and_weather_uses_slow_ambient_pacing() {
    let mut app = NotchApp::new(None, None, None, None);
    let t0 = Instant::now();
    app.focus.simulated_now = Some(t0);
    app.focus.start();
    app.focus.simulated_now = Some(t0 + Duration::from_millis(250));
    app.poll_periodic(None);
    assert!(app.dirty);

    // Same second (1499.75s -> 1499.50s): poll_periodic must not re-dirty
    app.dirty = false;
    app.focus.simulated_now = Some(t0 + Duration::from_millis(500));
    app.poll_periodic(None);
    assert!(!app.dirty);

    // Next second (1498.75s): poll_periodic marks dirty once
    app.focus.simulated_now = Some(t0 + Duration::from_millis(1250));
    app.poll_periodic(None);
    assert!(app.dirty);

    // Settled static Weather and Pray pages sleep at Idle once header_cozmo blink settles
    app.show_page("weather", 300, None);
    app.snap_all_springs();
    app.animating = false;
    for _ in 0..120 {
        app.step_animations(0.033);
        if app.frame_pacing() == FramePacing::Idle {
            break;
        }
    }
    assert_eq!(app.frame_pacing(), FramePacing::Idle);

    app.show_page("pray", 300, None);
    app.snap_all_springs();
    app.animating = false;
    for _ in 0..120 {
        app.step_animations(0.033);
        if app.frame_pacing() == FramePacing::Idle {
            break;
        }
    }
    assert_eq!(app.frame_pacing(), FramePacing::Idle);

    app.set_expanded(false, None);
    app.start_bench(None);
    app.bench = Some("music".to_string());
    app.start_bench(None);
    app.snap_all_springs();
    app.animating = false;
    assert_eq!(app.ambient_interval_ms(), 42);
}

#[test]
fn v5_layout_and_theme_invariants() {
    assert_eq!(EXPANDED_WIDTH, 560.0);
    assert_eq!(EXPANDED_RADIUS, 28.0);
    assert_eq!(COMPACT_RADIUS, 15.0);
    assert!(!mochi_winrt::paths::SettingsData::default().use_artwork_accent);

    let mut app = NotchApp::new(None, None, None, None);
    app.set_expanded(true, None);
    app.sync_tab_dock_targets(None);
    for (i, slot) in app.tab_slot_w.iter().enumerate() {
        assert!(
            slot.target > 0.0,
            "tab {i} should be visible in unified flight bar"
        );
    }
}

#[test]
fn hud_queue_prioritizes_important_and_resumes_after_interrupt() {
    let mut q = HudQueue::default();
    let mut imp = HudMessage::new("bell", "Important");
    imp.important = true;
    imp.tag = Some("imp".to_string());

    // Hidden notch queues important HUD instead of showing immediately.
    assert!(q.offer(imp.clone(), false).is_none());
    assert!(q.current.is_none());
    let resumed = q.resume().expect("queued important HUD resumes");
    assert_eq!(resumed.text, "Important");

    // Non-important HUD preempts important HUD temporarily, then important resumes on finish.
    let mut transient = HudMessage::new("vol", "Volume");
    transient.kind = HudKind::Volume;
    let shown = q.offer(transient, true).expect("transient shown");
    assert_eq!(shown.text, "Volume");
    let next = q.finish().expect("important HUD restored");
    assert_eq!(next.text, "Important");

    // Interrupting saves important HUD and resumes later.
    q.interrupt();
    assert!(q.current.is_none());
    assert_eq!(q.resume().expect("resumed").text, "Important");
}

#[test]
fn tasks_toggle_remove_and_undo_restore_order() {
    let mut app = NotchApp::new(None, None, None, None);
    app.add_task("First");
    app.add_task("Second");
    assert_eq!(app.store.data.tasks[0].text, "First");
    assert_eq!(app.store.data.tasks[1].text, "Second");

    // Completing moves task to the done section at the end.
    app.toggle_task(0);
    assert_eq!(app.store.data.tasks[0].text, "Second");
    assert!(app.store.data.tasks[1].done);

    // Removing creates an undo toast and apply_undo restores it at the original index.
    app.remove_task(0);
    assert_eq!(app.store.data.tasks.len(), 1);
    assert!(app.undo.is_some());
    app.apply_undo();
    assert_eq!(app.store.data.tasks.len(), 2);
    assert_eq!(app.store.data.tasks[0].text, "Second");
    assert!(app.undo.is_none());
}

#[test]
fn water_drink_undo_and_prayer_mute_update_state() {
    let mut app = NotchApp::new(None, None, None, None);
    app.store.data.water.goal_ml = 500;
    app.store.data.water.cup_ml = 250;
    app.water_drink(None);
    assert_eq!(app.water_today_ml(), 250);
    app.water_drink(None);
    assert_eq!(app.water_today_ml(), 500);
    assert!(app.hud_active);
    app.water_undo(None);
    assert_eq!(app.water_today_ml(), 250);

    app.recompute_prayer_schedule();
    let first_name = app.pray_schedule.as_ref().unwrap().prayers[0].name;
    assert!(!app.is_prayer_muted(first_name));
    app.toggle_pray_mute(0);
    assert!(app.is_prayer_muted(first_name));
    app.toggle_pray_mute(0);
    assert!(!app.is_prayer_muted(first_name));

    app.store.data.settings.weather_latitude = Some(-6.2);
    app.store.data.settings.weather_longitude = Some(106.8);
    app.store.data.settings.weather_place = Some("Jakarta".to_string());
    let (lat, lon, place) = app.pray_coords_and_place();
    assert_eq!((lat, lon, place.as_str()), (-6.2, 106.8, "Jakarta"));
}

#[test]
fn action_power_confirm_and_system_history_update() {
    use mochi_winrt::mochi_system::actions::PowerConfirmAction;
    use mochi_winrt::mochi_system::telemetry::SystemSnapshot;

    let mut app = NotchApp::new(None, None, None, None);
    assert!(!app.trigger_power_confirm(PowerConfirmAction::Sleep));
    assert!(app.trigger_power_confirm(PowerConfirmAction::Sleep));
    assert!(!app.trigger_power_confirm(PowerConfirmAction::DisplayOff));

    app.set_action_volume_fraction(0.75);
    assert!((app.quick_actions.master_volume - 0.75).abs() < 0.001);
    app.set_action_brightness_fraction(0.42);
    assert_eq!(app.quick_actions.brightness, Some(42));

    let mut snap = SystemSnapshot::default();
    snap.cpu.usage_pct = 37.5;
    app.apply_system_snapshot(snap);
    assert_eq!(app.system_history.cpu_pct.back().copied(), Some(37.5));
}

#[test]
fn activity_handler_enforces_limits_and_disabled_setting() {
    let mut app = NotchApp::new(None, None, None, None);
    let missing = app.handle_activity(r#"{"op":"set","id":"unknown"}"#, None);
    assert!(missing.starts_with("error:"));

    for i in 0..8 {
        let req = format!(r#"{{"op":"set","id":"job-{i}","title":"Job {i}"}}"#);
        assert_eq!(app.handle_activity(&req, None), "ok");
    }
    let ninth = app.handle_activity(r#"{"op":"set","id":"job-8","title":"Job 8"}"#, None);
    assert!(ninth.starts_with("full:"));

    app.store.data.settings.activities_enabled = false;
    let off = app.handle_activity(r#"{"op":"set","id":"job-0","title":"Job 0"}"#, None);
    assert!(off.starts_with("off:"));
}
