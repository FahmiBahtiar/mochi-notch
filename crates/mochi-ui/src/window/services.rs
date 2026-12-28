use std::sync::atomic::Ordering;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use chrono::Local;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use mochi_winrt::audio::AudioService;
use mochi_winrt::calendar::fetch_calendars_and_events;
use mochi_winrt::google::GoogleAuth;
use mochi_winrt::media::MediaService;
use mochi_winrt::notifications::start_notification_watcher;
use mochi_winrt::paths::{Glyphs, HudKind, HudMessage};
use mochi_winrt::pipe::ActivityPipe;
use mochi_winrt::sysinfo::SystemMonitorService;
use mochi_winrt::system_actions::SystemActionService;
use mochi_winrt::tasks::{fetch_google_task_lists, fetch_google_tasks};
use mochi_winrt::updates::{
    cleanup_old_installers, fetch_latest_release_tag, launch_silent_installer,
};
use mochi_winrt::watchers::{
    start_brightness_watcher, start_camera_watcher, start_network_watcher,
};
use mochi_winrt::weather::fetch_weather;

use crate::async_tasks::{
    spawn_calendar_fetch, spawn_locate_task, spawn_tasks_fetch, spawn_update_check_task,
    spawn_update_install_task, spawn_weather_fetch, spawn_weather_search_task,
};
use crate::d2d::D2dFactories;
use crate::state::NotchApp;

use super::{BgEvent, WM_WAKE, WindowHost};

pub(super) fn start_services(host: &mut WindowHost) {
    let hwnd_raw = host.hwnd.0 as usize;
    let wake = move || {
        // SAFETY: Posting wake message to UI thread.
        unsafe {
            let _ = PostMessageW(
                Some(HWND(hwnd_raw as *mut _)),
                WM_WAKE,
                WPARAM(0),
                LPARAM(0),
            );
        }
    };

    let tx_m = host.bg_tx.clone();
    let media = MediaService::start(Arc::new(move || {
        let _ = tx_m.try_send(BgEvent::MediaChanged);
        wake();
    }));

    let (
        live_lang,
        stop,
        auth_arc,
        online_sync,
        sysinfo_poll_ms,
        copilot_hooks_initialized,
        activities_enabled,
        is_prod_run,
    ) = match host.app.try_borrow() {
        Ok(a) => (
            a.live_lang.clone(),
            Arc::clone(&a.stop_flag),
            Arc::clone(&a.google_auth),
            Arc::clone(&a.online_sync),
            a.store.data.settings.sysinfo_poll_ms,
            a.store.data.settings.copilot_hooks_initialized,
            a.store.data.settings.activities_enabled,
            !cfg!(test) && a.bench.is_none() && a.shots_dir.is_none(),
        ),
        Err(_) => return,
    };

    let tx_a = host.bg_tx.clone();
    let audio = AudioService::start(
        live_lang.clone(),
        Arc::new(move |ev| {
            let _ = tx_a.try_send(BgEvent::Audio(ev));
            wake();
        }),
    );

    let tx_b = host.bg_tx.clone();
    start_brightness_watcher(
        Arc::clone(&stop),
        live_lang.clone(),
        Arc::new(move |m| {
            let _ = tx_b.try_send(BgEvent::Hud(m));
            wake();
        }),
    );

    let tx_n = host.bg_tx.clone();
    let net_watcher = start_network_watcher(
        Arc::clone(&stop),
        live_lang,
        Arc::new(move |m, came_back| {
            let _ = tx_n.try_send(BgEvent::Network(m, came_back));
            wake();
        }),
    );

    let tx_c = host.bg_tx.clone();
    let cam_watcher = start_camera_watcher(
        Arc::clone(&stop),
        Arc::new(move |apps| {
            let _ = tx_c.try_send(BgEvent::Camera(apps));
            wake();
        }),
    );

    let tx_notif = host.bg_tx.clone();
    let notif_watcher = start_notification_watcher(
        Arc::clone(&stop),
        Arc::new(move |ev| {
            let _ = tx_notif.try_send(BgEvent::SystemNotification(ev));
            wake();
        }),
    );

    host._watchers.push(net_watcher);
    host._watchers.push(cam_watcher);
    host._watchers.push(notif_watcher);

    let tx_act = host.bg_tx.clone();
    let action_svc = SystemActionService::start(
        Arc::clone(&stop),
        Arc::new(move |ev| {
            let _ = tx_act.try_send(BgEvent::SystemAction(ev));
            wake();
        }),
    );

    let tx_sys = host.bg_tx.clone();
    let sysinfo_svc = SystemMonitorService::start(
        Arc::clone(&stop),
        Arc::new(move |snap| {
            let _ = tx_sys.try_send(BgEvent::SystemSnapshot(snap));
            wake();
        }),
    );
    sysinfo_svc.set_poll_ms(sysinfo_poll_ms);

    let tx_p = host.bg_tx.clone();
    let pipe = ActivityPipe::start(Arc::new(move |line| {
        let (rtx, rrx) = mpsc::sync_channel(1);
        match tx_p.try_send(BgEvent::ActivityLine(line, rtx)) {
            Ok(()) => {}
            Err(mpsc::TrySendError::Full(_)) => return "error: busy".to_string(),
            Err(mpsc::TrySendError::Disconnected(_)) => return "error: closing".to_string(),
        }
        wake();
        rrx.recv_timeout(Duration::from_secs(2))
            .unwrap_or_else(|_| "error: timeout".to_string())
    }));

    // Background online sync (Calendar, Tasks, Weather, Updates) without blocking the 100Hz UI thread
    let tx_online = host.bg_tx.clone();
    let stop_online = Arc::clone(&stop);
    let _ = std::thread::Builder::new()
        .name("mochi-online".to_string())
        .spawn(move || {
            // Run low-priority startup maintenance off the UI thread.
            cleanup_old_installers();
            if is_prod_run {
                let setup = mochi_winrt::agent_setup::AgentSetup::for_this_user();
                let mut initialized_now = false;
                let mut copilot_status = setup.status("copilot");
                if !copilot_hooks_initialized
                    && activities_enabled
                    && mochi_winrt::agent_setup::AgentSetup::has_cli()
                    && copilot_status == mochi_winrt::agent_setup::AgentStatus::Off
                {
                    if setup.set("copilot", true).is_ok() {
                        copilot_status = mochi_winrt::agent_setup::AgentStatus::On;
                    }
                    initialized_now = true;
                } else if copilot_status == mochi_winrt::agent_setup::AgentStatus::On {
                    setup.upgrade_copilot_if_needed();
                }
                if setup.status("cursor") == mochi_winrt::agent_setup::AgentStatus::On {
                    setup.upgrade_cursor_if_needed();
                }
                if setup.status("antigravity") == mochi_winrt::agent_setup::AgentStatus::On {
                    setup.upgrade_antigravity_if_needed();
                }
                let _ = tx_online.try_send(BgEvent::AgentSetupChecked {
                    copilot_on: copilot_status == mochi_winrt::agent_setup::AgentStatus::On,
                    initialized_now,
                });
                wake();
            }
            std::thread::sleep(Duration::from_secs(2));
            let mut checked_updates = false;
            let mut last_cal_ids: Option<Vec<String>> = None;
            let mut last_tasks_on = false;
            let mut last_tasks_lid: Option<String> = None;
            let mut last_weather_cfg: Option<(f64, f64)> = None;
            let mut last_full_poll: Option<Instant> = None;

            while !stop_online.load(Ordering::Relaxed) {
                let cfg = {
                    let (lock, _) = &*online_sync;
                    lock.lock().map(|g| g.clone()).ok()
                };
                let Some(cfg) = cfg else {
                    break;
                };

                let full_due =
                    last_full_poll.is_none_or(|t| t.elapsed() >= Duration::from_secs(300));
                let cal_due = full_due || cfg.calendar_ids != last_cal_ids;
                let tasks_due = cfg.tasks_sync_enabled
                    && (full_due || !last_tasks_on || cfg.tasks_list_id != last_tasks_lid);
                let weather_due = cfg.weather_coords.is_some()
                    && (full_due || cfg.weather_coords != last_weather_cfg);
                let upd_due = cfg.update_check_enabled && !checked_updates;

                let (signed_in, has_cal, has_tasks) = auth_arc
                    .lock()
                    .map(|g| {
                        let si = g.is_signed_in();
                        (
                            si,
                            si && g.has_scopes(&[
                                GoogleAuth::CALENDAR_LIST_SCOPE,
                                GoogleAuth::EVENTS_SCOPE,
                            ]),
                            si && g.has_scopes(&[GoogleAuth::TASKS_SCOPE]),
                        )
                    })
                    .unwrap_or((false, false, false));

                if signed_in && cal_due && has_cal {
                    if let Ok((cals, evs)) =
                        fetch_calendars_and_events(&auth_arc, cfg.calendar_ids.as_deref())
                    {
                        let _ = tx_online.try_send(BgEvent::CalendarLoaded(cals, evs));
                        wake();
                    }
                    last_cal_ids = cfg.calendar_ids.clone();
                }
                if signed_in && tasks_due && has_tasks {
                    if let Ok(lists) = fetch_google_task_lists(&auth_arc) {
                        let lid = cfg
                            .tasks_list_id
                            .clone()
                            .or_else(|| lists.first().map(|l| l.id.clone()));
                        if let Some(lid) = lid
                            && let Ok(remote) = fetch_google_tasks(&auth_arc, &lid)
                        {
                            let _ = tx_online.try_send(BgEvent::TasksLoaded(lists, lid, remote));
                            wake();
                        }
                    }
                    last_tasks_on = cfg.tasks_sync_enabled;
                    last_tasks_lid = cfg.tasks_list_id.clone();
                } else if !cfg.tasks_sync_enabled {
                    last_tasks_on = false;
                    last_tasks_lid = cfg.tasks_list_id.clone();
                }
                if weather_due && let Some((lat, lon)) = cfg.weather_coords {
                    let rep = fetch_weather(lat, lon, cfg.lang);
                    let _ = tx_online.try_send(BgEvent::WeatherLoaded(rep));
                    wake();
                    last_weather_cfg = cfg.weather_coords;
                } else if cfg.weather_coords.is_none() {
                    last_weather_cfg = None;
                }
                if upd_due {
                    checked_updates = true;
                    let tag = fetch_latest_release_tag();
                    let _ = tx_online.try_send(BgEvent::UpdateCheckDone {
                        tag,
                        notify_hud: false,
                    });
                    wake();
                }
                if full_due {
                    last_full_poll = Some(Instant::now());
                }

                let (lock, cvar) = &*online_sync;
                if let Ok(guard) = lock.lock() {
                    if stop_online.load(Ordering::Relaxed) {
                        break;
                    }
                    if *guard == cfg {
                        let _ = cvar.wait_timeout(guard, Duration::from_secs(300));
                    }
                }
            }
        });

    if let Ok(mut app) = host.app.try_borrow_mut() {
        app.media_service = Some(media);
        app.audio_service = Some(audio);
        app.action_service = Some(action_svc);
        app.sysinfo_service = Some(sysinfo_svc);
        app.sync_sysinfo_active();
    }
    host._pipe = Some(pipe);
}

pub(super) fn drain_bg_events(host: &mut WindowHost) -> bool {
    let mut should_exit = false;
    while let Ok(ev) = host.bg_rx.try_recv() {
        match ev {
            BgEvent::MediaChanged => {
                let snap = host
                    .app
                    .try_borrow()
                    .ok()
                    .and_then(|a| a.media_service.as_ref().map(MediaService::snapshot));
                if let Some(s) = snap {
                    let track_key = s
                        .current
                        .as_ref()
                        .map(|m| format!("{}\n{}\n{}", m.source_app, m.artist, m.title));
                    let lyrics_enabled = host
                        .app
                        .try_borrow()
                        .is_ok_and(|a| a.store.data.settings.lyrics_enabled);
                    if let Ok(mut app) = host.app.try_borrow_mut() {
                        app.apply_media_snapshot(
                            s.current.clone(),
                            s.next_source,
                            Some(&host.factories),
                        );
                    }
                    if lyrics_enabled
                        && track_key != host.last_lyrics_req
                        && let Some(ref m) = s.current
                        && let Some(ref tk) = track_key
                        && let Ok(svc) =
                            host.app.try_borrow().map(|a| Arc::clone(&a.lyrics_service))
                    {
                        host.last_lyrics_req = Some(tk.clone());
                        let tx = host.bg_tx.clone();
                        let hwnd_raw = host.hwnd.0 as usize;
                        let title = m.title.clone();
                        let artist = m.artist.clone();
                        let src = m.source_app.clone();
                        let dur = m.duration_secs;
                        let tk_clone = tk.clone();
                        let _ = std::thread::Builder::new()
                            .name("mochi-lyrics-fetch".to_string())
                            .spawn(move || {
                                std::thread::sleep(Duration::from_millis(700));
                                let lyr = svc.find(&title, &artist, &src, dur);
                                let _ = tx.try_send(BgEvent::LyricsLoaded(tk_clone, lyr));
                                post_wake(hwnd_raw);
                            });
                    }
                }
            }
            BgEvent::LyricsLoaded(tk, lyr) => {
                if let Ok(mut app) = host.app.try_borrow_mut()
                    && app.lyrics_track.as_deref() == Some(&tk)
                {
                    app.set_lyrics(lyr, Some(&host.factories));
                }
            }
            BgEvent::Audio(aev) => {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.handle_audio_event(aev, Some(&host.factories));
                }
            }
            BgEvent::Camera(apps) => {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.handle_camera_apps(apps, Some(&host.factories));
                }
            }
            BgEvent::Hud(m) => {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.show_hud(m, Some(&host.factories));
                }
            }
            BgEvent::Network(m, _came_back) => {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.show_hud(m, Some(&host.factories));
                }
            }
            BgEvent::ActivityLine(line, reply_tx) => {
                let reply = if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.handle_activity(&line, Some(&host.factories))
                } else {
                    "error: busy".to_string()
                };
                let _ = reply_tx.send(reply);
            }
            BgEvent::CalendarLoaded(cals, evs) => {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.calendar_fetching = false;
                    app.calendars = cals;
                    app.calendar_events = evs;
                    app.calendar_last_fetched = Some(Local::now().naive_local());
                    app.calendar_error = None;
                    app.update_clock(Some(&host.factories));
                }
            }
            BgEvent::CalendarError(e) => {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.calendar_fetching = false;
                    app.calendar_error = Some(e.to_string());
                    app.dirty = true;
                }
            }
            BgEvent::GoogleAuthDone(res) => {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.calendar_connecting = false;
                    app.calendar_cancel = None;
                    let lang = app.lang;
                    match res {
                        Ok(doc) => {
                            let ok = app
                                .google_auth
                                .lock()
                                .map_err(|_| mochi_winrt::error::GoogleError::LockPoisoned)
                                .and_then(|mut g| {
                                    g.finish_oauth(
                                        doc,
                                        &[
                                            GoogleAuth::CALENDAR_LIST_SCOPE,
                                            GoogleAuth::EVENTS_SCOPE,
                                        ],
                                        lang,
                                    )
                                });
                            match ok {
                                Ok(_) => {
                                    app.calendar_error = None;
                                    spawn_calendar_refresh(&host.bg_tx, host.hwnd, &mut app);
                                }
                                Err(e) => app.calendar_error = Some(e.to_string()),
                            }
                        }
                        Err(e) => app.calendar_error = Some(e.to_string()),
                    }
                    app.dirty = true;
                }
            }
            BgEvent::TasksLoaded(lists, lid, remote) => {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.tasks_syncing = false;
                    app.apply_remote_tasks_snapshot(lists, lid, &remote);
                }
            }
            BgEvent::TasksError(e) => {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.tasks_syncing = false;
                    app.tasks_error = Some(e.to_string());
                    app.dirty = true;
                }
            }
            BgEvent::WeatherLoaded(rep) => {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.apply_weather_report(rep, Some(&host.factories));
                }
            }
            BgEvent::WeatherPlacesLoaded(places) => {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.apply_weather_places(places);
                }
            }
            BgEvent::WeatherLocated(coords) => {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    if let Some((lat, lon)) = coords {
                        app.store.data.settings.weather_latitude = Some(lat);
                        app.store.data.settings.weather_longitude = Some(lon);
                        app.store.data.settings.weather_place = Some(format!("{lat:.2}, {lon:.2}"));
                        app.store.data.settings.weather_enabled = true;
                        app.weather_picker_open = false;
                        app.weather_places.clear();
                        app.store.save_now();
                        app.sync_online_config();
                        spawn_weather_refresh(&host.bg_tx, host.hwnd, &mut app);
                    }
                    app.dirty = true;
                }
            }
            BgEvent::PrayPlacesLoaded(places) => {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.apply_pray_places(places);
                }
            }
            BgEvent::PrayLocated(coords) => {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    if let Some((lat, lon)) = coords {
                        app.store.data.settings.pray_latitude = Some(lat);
                        app.store.data.settings.pray_longitude = Some(lon);
                        app.store.data.settings.pray_place = Some(format!("{lat:.2}, {lon:.2}"));
                        app.pray_picker_open = false;
                        app.pray_places.clear();
                        app.store.save_now();
                        app.recompute_prayer_schedule();
                    }
                    app.dirty = true;
                }
            }
            BgEvent::UpdateCheckDone { tag, notify_hud } => {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.apply_update_tag(tag.clone());
                    app.update_error = None;
                    if app.update_available.is_some()
                        && app.store.data.settings.auto_update_enabled
                        && !app.update_installing
                        && !app.fullscreen_app
                    {
                        spawn_update_install(
                            &host.bg_tx,
                            host.hwnd,
                            &mut app,
                            Some(&host.factories),
                            notify_hud,
                        );
                    } else if notify_hud {
                        let s = app.lang.strings();
                        let mut m = if let Some(t) = tag {
                            if app.update_available.is_some() {
                                let mut msg = HudMessage::new(Glyphs::BELL, s.hud_new_version);
                                msg.value = Some(t);
                                msg.duration_ms = 5000;
                                msg.tag = Some("update-available".to_string());
                                msg
                            } else {
                                let mut msg = HudMessage::new("\u{E73E}", s.hud_up_to_date);
                                msg.value = Some(env!("CARGO_PKG_VERSION").to_string());
                                msg.duration_ms = 3000;
                                msg
                            }
                        } else {
                            let mut msg = HudMessage::new(Glyphs::BELL, s.hud_check_failed);
                            msg.warning = true;
                            msg.duration_ms = 3500;
                            msg
                        };
                        m.kind = HudKind::Reminder;
                        app.show_hud(m, Some(&host.factories));
                    }
                }
            }
            BgEvent::UpdateInstallDone(res) => {
                let mut exit_now = false;
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.update_installing = false;
                    match res {
                        Ok(downloaded) => {
                            app.update_error = None;
                            app.store.save_now();
                            match launch_silent_installer(&downloaded.installer_path) {
                                Ok(()) => exit_now = true,
                                Err(e) => {
                                    app.update_error = Some(e.to_string());
                                    let mut msg = HudMessage::new(
                                        Glyphs::BELL,
                                        app.lang.strings().hud_update_failed,
                                    );
                                    msg.warning = true;
                                    msg.duration_ms = 4000;
                                    msg.kind = HudKind::Reminder;
                                    app.show_hud(msg, Some(&host.factories));
                                }
                            }
                        }
                        Err(e) => {
                            app.update_error = Some(e.to_string());
                            let mut msg =
                                HudMessage::new(Glyphs::BELL, app.lang.strings().hud_update_failed);
                            msg.warning = true;
                            msg.duration_ms = 4000;
                            msg.kind = HudKind::Reminder;
                            app.show_hud(msg, Some(&host.factories));
                        }
                    }
                }
                if exit_now {
                    should_exit = true;
                    break;
                }
            }
            BgEvent::SystemNotification(ev) => {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.handle_notification_event(ev, Some(&host.factories));
                }
            }
            BgEvent::SystemAction(ev) => {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.handle_system_action_event(ev);
                }
            }
            BgEvent::SystemSnapshot(snap) => {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.apply_system_snapshot(snap);
                }
            }
            BgEvent::AgentSetupChecked {
                copilot_on,
                initialized_now,
            } => {
                if let Ok(mut app) = host.app.try_borrow_mut() {
                    app.copilot_hooks_on = copilot_on;
                    if initialized_now && !app.store.data.settings.copilot_hooks_initialized {
                        app.store.data.settings.copilot_hooks_initialized = true;
                        app.store.save_now();
                    }
                }
            }
        }
    }
    should_exit
}

pub(super) fn post_wake(hwnd_raw: usize) {
    // SAFETY: Posting WM_WAKE to the notch window from a background worker thread.
    unsafe {
        let _ = PostMessageW(
            Some(HWND(hwnd_raw as *mut _)),
            WM_WAKE,
            WPARAM(0),
            LPARAM(0),
        );
    }
}

pub(super) fn spawn_calendar_refresh(
    bg_tx: &mpsc::SyncSender<BgEvent>,
    hwnd: HWND,
    app: &mut NotchApp,
) {
    if app.calendar_fetching {
        return;
    }
    let can_fetch = app.google_auth.lock().is_ok_and(|g| {
        g.is_signed_in()
            && g.has_scopes(&[GoogleAuth::CALENDAR_LIST_SCOPE, GoogleAuth::EVENTS_SCOPE])
    });
    if !can_fetch {
        return;
    }
    app.calendar_fetching = true;
    app.dirty = true;
    let auth = Arc::clone(&app.google_auth);
    let ids = app.store.data.settings.calendar_ids.clone();
    let tx = bg_tx.clone();
    let hwnd_raw = hwnd.0 as usize;
    spawn_calendar_fetch(auth, ids, move |res| {
        let ev = match res {
            Ok((cals, evs)) => BgEvent::CalendarLoaded(cals, evs),
            Err(e) => BgEvent::CalendarError(e),
        };
        let _ = tx.send(ev);
        post_wake(hwnd_raw);
    });
}

pub(super) fn spawn_tasks_refresh(
    bg_tx: &mpsc::SyncSender<BgEvent>,
    hwnd: HWND,
    app: &mut NotchApp,
) {
    if app.tasks_syncing || !app.store.data.settings.tasks_sync_enabled {
        return;
    }
    let can_fetch = app
        .google_auth
        .lock()
        .is_ok_and(|g| g.is_signed_in() && g.has_scopes(&[GoogleAuth::TASKS_SCOPE]));
    if !can_fetch {
        return;
    }
    app.tasks_syncing = true;
    app.dirty = true;
    let auth = Arc::clone(&app.google_auth);
    let preferred_lid = app.store.data.settings.tasks_list_id.clone();
    let tx = bg_tx.clone();
    let hwnd_raw = hwnd.0 as usize;
    spawn_tasks_fetch(auth, preferred_lid, move |res| {
        let ev = match res {
            Ok((lists, lid, remote)) => BgEvent::TasksLoaded(lists, lid, remote),
            Err(e) => BgEvent::TasksError(e),
        };
        let _ = tx.send(ev);
        post_wake(hwnd_raw);
    });
}

pub(super) fn spawn_weather_refresh(
    bg_tx: &mpsc::SyncSender<BgEvent>,
    hwnd: HWND,
    app: &mut NotchApp,
) {
    let Some((lat, lon)) = app
        .store
        .data
        .settings
        .weather_latitude
        .zip(app.store.data.settings.weather_longitude)
    else {
        return;
    };
    let lang = app.lang;
    let tx = bg_tx.clone();
    let hwnd_raw = hwnd.0 as usize;
    spawn_weather_fetch(lat, lon, lang, move |rep| {
        let _ = tx.send(BgEvent::WeatherLoaded(rep));
        post_wake(hwnd_raw);
    });
}

pub(super) fn spawn_weather_search(
    bg_tx: &mpsc::SyncSender<BgEvent>,
    hwnd: HWND,
    app: &mut NotchApp,
    query: String,
) {
    app.weather_searching = true;
    app.dirty = true;
    let lang = app.lang;
    let tx = bg_tx.clone();
    let hwnd_raw = hwnd.0 as usize;
    spawn_weather_search_task(query, lang, move |places| {
        let _ = tx.send(BgEvent::WeatherPlacesLoaded(places));
        post_wake(hwnd_raw);
    });
}

pub(super) fn spawn_weather_locate(bg_tx: &mpsc::SyncSender<BgEvent>, hwnd: HWND) {
    let tx = bg_tx.clone();
    let hwnd_raw = hwnd.0 as usize;
    spawn_locate_task(move |coords| {
        let _ = tx.send(BgEvent::WeatherLocated(coords));
        post_wake(hwnd_raw);
    });
}

pub(super) fn spawn_pray_search(
    bg_tx: &mpsc::SyncSender<BgEvent>,
    hwnd: HWND,
    app: &mut NotchApp,
    query: String,
) {
    let lang = app.lang;
    let tx = bg_tx.clone();
    let hwnd_raw = hwnd.0 as usize;
    spawn_weather_search_task(query, lang, move |places| {
        let _ = tx.send(BgEvent::PrayPlacesLoaded(places));
        post_wake(hwnd_raw);
    });
}

pub(super) fn spawn_pray_locate(bg_tx: &mpsc::SyncSender<BgEvent>, hwnd: HWND) {
    let tx = bg_tx.clone();
    let hwnd_raw = hwnd.0 as usize;
    spawn_locate_task(move |coords| {
        let _ = tx.send(BgEvent::PrayLocated(coords));
        post_wake(hwnd_raw);
    });
}

pub(super) fn spawn_update_check(
    bg_tx: &mpsc::SyncSender<BgEvent>,
    hwnd: HWND,
    app: &mut NotchApp,
    notify_hud: bool,
) {
    if app.update_checking {
        return;
    }
    app.update_checking = true;
    app.update_error = None;
    app.dirty = true;
    let tx = bg_tx.clone();
    let hwnd_raw = hwnd.0 as usize;
    spawn_update_check_task(move |tag| {
        let _ = tx.send(BgEvent::UpdateCheckDone { tag, notify_hud });
        post_wake(hwnd_raw);
    });
}

pub(super) fn spawn_update_install(
    bg_tx: &mpsc::SyncSender<BgEvent>,
    hwnd: HWND,
    app: &mut NotchApp,
    factories: Option<&D2dFactories>,
    notify_hud: bool,
) {
    if app.update_installing {
        return;
    }
    app.update_installing = true;
    app.update_error = None;
    app.dirty = true;
    if notify_hud {
        let mut msg = HudMessage::new(Glyphs::DOWNLOAD, app.lang.strings().hud_update_downloading);
        msg.value = app.update_available.clone();
        msg.duration_ms = 4000;
        msg.kind = HudKind::Reminder;
        app.show_hud(msg, factories);
    }
    let tx = bg_tx.clone();
    let hwnd_raw = hwnd.0 as usize;
    spawn_update_install_task(move |res| {
        let _ = tx.send(BgEvent::UpdateInstallDone(res));
        post_wake(hwnd_raw);
    });
}
