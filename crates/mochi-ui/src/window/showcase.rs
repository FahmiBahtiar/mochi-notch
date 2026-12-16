use std::path::Path;
use std::time::{Duration, Instant};

use chrono::{Local, Timelike};
use serde::Deserialize;

use mochi_winrt::calendar::CalendarEvent;
use mochi_winrt::clipboard::ClipboardPayload;
use mochi_winrt::lyrics::Lyrics;
use mochi_winrt::paths::{Glyphs, HudMessage};
use mochi_winrt::weather::{HourlyWeatherPoint, WeatherReport};

use crate::d2d::{D2dFactories, D2dSurface};
use crate::render::render_notch;
use crate::state::{AwayItem, AwayReport, NotchApp};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Showcase {
    track: ShowcaseTrack,
    lrc: String,
    events: Vec<ShowcaseEvent>,
    activity: ShowcaseActivity,
    hud: ShowcaseHud,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ShowcaseTrack {
    title: String,
    artist: String,
    seconds: i64,
    position: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ShowcaseEvent {
    title: String,
    #[serde(rename = "In")]
    in_mins: i64,
    minutes: i64,
    meeting_url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ShowcaseActivity {
    title: String,
    text: String,
    progress: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ShowcaseHud {
    text: String,
    value: String,
    level: f64,
}

pub(super) fn run_showcase_shots(app: &mut NotchApp, factories: &D2dFactories, dir: &Path) {
    let res = (|| -> Result<(), String> {
        let raw = std::fs::read_to_string(dir.join("showcase.json")).map_err(|e| e.to_string())?;
        let showcase: Showcase =
            serde_json::from_str(raw.trim_start_matches('\u{FEFF}')).map_err(|e| e.to_string())?;
        let mut surf = D2dSurface::new(factories, 1600, 800, 2.0).map_err(|e| e.to_string())?;

        let mut snap_shot = |app: &mut NotchApp, name: &str| -> Result<(), String> {
            app.update_targets(Some(factories));
            app.snap_all_springs();
            app.fit_window(true);
            let pw = (app.window_w * 2.0).ceil() as i32;
            let ph = (app.window_h * 2.0).ceil() as i32;
            surf.ensure_size(pw, ph, 2.0);
            if surf.begin_draw() {
                render_notch(app, factories, &mut surf);
                surf.end_draw();
                surf.save_trimmed_png(&dir.join(format!("{name}.png")))?;
            }
            Ok(())
        };

        // 1. closed-sleeping
        app.store.data.settings.companion_enabled = true;
        app.simulated_idle_secs = Some(1800.0);
        app.presence_state = 2;
        app.update_companion();
        snap_shot(app, "closed-sleeping")?;

        app.store.data.settings.companion_enabled = false;
        app.simulated_idle_secs = None;
        app.presence_state = 0;
        app.update_companion();
        app.hide_news(Some(factories));

        // 2. closed-clock
        snap_shot(app, "closed-clock")?;

        // 3. closed-meeting & open-agenda
        let now = Local::now().naive_local();
        let events: Vec<CalendarEvent> = showcase
            .events
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let mut start = now + chrono::Duration::minutes(e.in_mins);
                if e.in_mins.abs() > 30 {
                    let m = (start.minute() / 15) * 15;
                    start = start
                        .date()
                        .and_hms_opt(start.hour(), m, 0)
                        .unwrap_or(start);
                }
                CalendarEvent {
                    id: format!("showcase-{i}"),
                    title: e.title.clone(),
                    start,
                    end: start + chrono::Duration::minutes(e.minutes),
                    all_day: false,
                    meeting_url: e.meeting_url.clone(),
                    key: format!("showcase-{i}"),
                }
            })
            .collect();
        app.calendar_events = events.clone();
        app.update_clock(Some(factories));
        snap_shot(app, "closed-meeting")?;

        app.show_page("agenda", 300, Some(factories));
        snap_shot(app, "open-agenda")?;
        app.set_expanded(false, Some(factories));

        // 4. closed-media & open-media
        let cover_bytes = std::fs::read(dir.join("cover.png")).ok();
        let media = mochi_winrt::media::MediaState {
            title: showcase.track.title.clone(),
            artist: showcase.track.artist.clone(),
            source_app: String::new(),
            is_playing: true,
            position_secs: showcase.track.position as f64,
            duration_secs: showcase.track.seconds as f64,
            position_updated_at: Instant::now(),
            playback_rate: 1.0,
            thumbnail_bytes: cover_bytes,
            thumbnail_id: 1,
        };
        app.apply_media_snapshot(Some(media), None, Some(factories));
        app.set_lyrics(Lyrics::parse(&showcase.lrc), Some(factories));
        app.snap_all_springs();
        snap_shot(app, "closed-media")?;

        app.show_page("media", 300, Some(factories));
        snap_shot(app, "open-media")?;

        // 5. open-focus, open-water, open-tasks, open-shelf
        app.focus.start();
        app.show_page("focus", 300, Some(factories));
        snap_shot(app, "open-focus")?;
        app.show_page("water", 300, Some(factories));
        snap_shot(app, "open-water")?;
        app.show_page("tasks", 300, Some(factories));
        snap_shot(app, "open-tasks")?;
        app.show_page("shelf", 300, Some(factories));
        snap_shot(app, "open-shelf")?;

        app.win_notif_access = mochi_winrt::notifications::NotificationAccess::Allowed;
        app.push_notification(mochi_winrt::mochi_notifications::port::NewNotification {
            win_id: Some(101),
            source: "WhatsApp".to_string(),
            glyph: Glyphs::BELL.to_string(),
            title: "Alex".to_string(),
            body: "Meeting starts in 5 minutes".to_string(),
            at: now,
            warning: false,
            unread: true,
        });
        app.push_notification(mochi_winrt::mochi_notifications::port::NewNotification {
            win_id: None,
            source: "GitHub Copilot".to_string(),
            glyph: "mark:copilot".to_string(),
            title: "Visual Studio Code · mochi".to_string(),
            body: "Build succeeded".to_string(),
            at: now - chrono::Duration::minutes(3),
            warning: false,
            unread: false,
        });
        app.show_page("notifications", 300, Some(factories));
        snap_shot(app, "open-notifications")?;
        app.notifications.clear();

        // 5c. open-clipboard
        app.capture_clipboard_payload(
            101,
            ClipboardPayload::Text("cargo test --workspace --all-targets".to_string()),
            Some(factories),
        );
        app.toggle_pin_clipboard_item(0);
        app.capture_clipboard_payload(
            102,
            ClipboardPayload::Text(
                "fn render_notch(app: &mut NotchApp) {\n    // 100 Hz DWM vsync\n}".to_string(),
            ),
            Some(factories),
        );
        app.capture_clipboard_payload(
            103,
            ClipboardPayload::Files(vec![r"C:\src\Mochi\notes.md".to_string()]),
            Some(factories),
        );
        app.show_page("clipboard", 300, Some(factories));
        snap_shot(app, "open-clipboard")?;
        app.clipboard_items.clear();
        app.store.data.clipboard.clear();

        // 5d. open-weather
        app.store.data.settings.weather_enabled = true;
        app.store.data.settings.weather_place = Some("Jakarta, ID".to_string());
        app.store.data.settings.weather_latitude = Some(-6.2);
        app.store.data.settings.weather_longitude = Some(106.8);
        app.weather_report = Some(WeatherReport {
            temperature: 29.0,
            feels_like: Some(32.0),
            humidity: Some(74),
            wind_kmh: Some(12.0),
            uv_index: Some(6.0),
            code: 2,
            is_day: true,
            high: Some(32.0),
            low: Some(25.0),
            rain_at: None,
            rain_chance: 20,
            icon: "PartlyCloudy".to_string(),
            description: "Partly cloudy".to_string(),
            temperature_text: "29°".to_string(),
            hourly: vec![
                HourlyWeatherPoint {
                    label: "Now".to_string(),
                    temp: 29.0,
                    rain_chance: 10,
                    code: 2,
                    is_day: true,
                },
                HourlyWeatherPoint {
                    label: "15:00".to_string(),
                    temp: 31.0,
                    rain_chance: 20,
                    code: 2,
                    is_day: true,
                },
                HourlyWeatherPoint {
                    label: "18:00".to_string(),
                    temp: 28.0,
                    rain_chance: 65,
                    code: 61,
                    is_day: false,
                },
                HourlyWeatherPoint {
                    label: "21:00".to_string(),
                    temp: 26.0,
                    rain_chance: 40,
                    code: 61,
                    is_day: false,
                },
                HourlyWeatherPoint {
                    label: "00:00".to_string(),
                    temp: 25.0,
                    rain_chance: 15,
                    code: 1,
                    is_day: false,
                },
                HourlyWeatherPoint {
                    label: "03:00".to_string(),
                    temp: 24.0,
                    rain_chance: 10,
                    code: 0,
                    is_day: false,
                },
            ],
            fetched_at: now,
        });
        app.show_page("weather", 300, Some(factories));
        snap_shot(app, "open-weather")?;
        app.weather_report = None;
        app.store.data.settings.weather_enabled = false;
        app.store.data.settings.weather_place = None;

        // 5e. open-pray
        app.store.data.settings.pray_place = Some("Jakarta".to_string());
        app.store.data.settings.pray_latitude = Some(-6.2088);
        app.store.data.settings.pray_longitude = Some(106.8456);
        app.recompute_prayer_schedule();
        app.show_page("pray", 300, Some(factories));
        snap_shot(app, "open-pray")?;
        app.store.data.settings.pray_place = None;

        // 5f. open-action & open-system
        app.quick_actions = mochi_winrt::mochi_system::actions::QuickActionsSnapshot {
            master_volume: 0.68,
            master_muted: false,
            mic_muted: false,
            audio_outputs: vec![
                mochi_winrt::mochi_system::actions::AudioEndpointInfo {
                    id: "spk".to_string(),
                    name: "Speakers (Realtek Audio)".to_string(),
                    is_headphones: false,
                    is_default: true,
                },
                mochi_winrt::mochi_system::actions::AudioEndpointInfo {
                    id: "hp".to_string(),
                    name: "Headphones".to_string(),
                    is_headphones: true,
                    is_default: false,
                },
            ],
            active_output_name: "Speakers (Realtek Audio)".to_string(),
            active_output_headphones: false,
            brightness: Some(75),
            brightness_source: mochi_winrt::mochi_system::actions::BrightnessSource::Wmi,
            wifi: mochi_winrt::mochi_system::actions::ToggleState::On,
            wifi_ssid: Some("Studio-5G".to_string()),
            wifi_signal_pct: Some(92),
            bluetooth: mochi_winrt::mochi_system::actions::ToggleState::On,
            keep_awake: true,
            dark_mode: true,
            power_plan: mochi_winrt::mochi_system::actions::PowerPlan::Balanced,
            power_plan_supported: true,
        };
        app.show_page("action", 300, Some(factories));
        snap_shot(app, "open-action")?;

        let mut sys_snap = mochi_winrt::sysinfo::probe_snapshot_once();
        for pct in [22.0_f32, 28.0, 35.0, 31.0, 42.0, 38.0] {
            sys_snap.cpu.usage_pct = pct;
            app.apply_system_snapshot(sys_snap.clone());
        }
        app.show_page("system", 300, Some(factories));
        snap_shot(app, "open-system")?;

        // 6. closed-focus
        app.calendar_events = events
            .into_iter()
            .filter(|e| (e.start - now) > chrono::Duration::minutes(15) || e.start < now)
            .collect();
        app.update_clock(Some(factories));
        app.set_expanded(false, Some(factories));
        snap_shot(app, "closed-focus")?;

        // 7. closed-volume
        let mut hud_msg = HudMessage::new(Glyphs::VOLUME_2, showcase.hud.text);
        hud_msg.value = Some(showcase.hud.value);
        hud_msg.level = Some(showcase.hud.level);
        hud_msg.duration_ms = 60_000;
        app.show_hud(hud_msg, Some(factories));
        snap_shot(app, "closed-volume")?;
        app.hide_hud(Some(factories));

        // 8. closed-activity & open-activity
        let settings = app.store.data.settings.clone();
        app.focus.stop(&settings);
        let act_json = serde_json::json!({
            "op": "set",
            "id": "showcase",
            "title": showcase.activity.title,
            "text": showcase.activity.text,
            "progress": showcase.activity.progress,
        })
        .to_string();
        app.handle_activity(&act_json, Some(factories));
        app.hide_hud(Some(factories));
        snap_shot(app, "closed-activity")?;

        app.show_page("media", 300, Some(factories));
        snap_shot(app, "open-activity")?;

        // 9. closed-agent-alert & closed-agent & open-copilot
        app.set_expanded(false, Some(factories));
        app.handle_activity(r#"{"op":"end","id":"showcase"}"#, Some(factories));
        app.handle_activity(
            r#"{"op":"set","id":"showcase-copilot","title":"Visual Studio Code · mochi","text":"Using run_in_terminal","icon":"copilot","state":"running","phrase":"working","window":{"handle":1,"pid":1}}"#,
            Some(factories),
        );
        app.copilot_hooks_on = true;
        app.agent_pulse_phase = 1.1;
        app.hide_hud(Some(factories));
        snap_shot(app, "closed-copilot")?;
        app.show_page("media", 300, Some(factories));
        snap_shot(app, "open-copilot")?;
        app.set_expanded(false, Some(factories));
        app.handle_activity(r#"{"op":"end","id":"showcase-copilot"}"#, Some(factories));
        app.handle_activity(
            r#"{"op":"set","id":"showcase-agent","title":"Windows Terminal · mochi","icon":"claude","state":"done","phrase":"done"}"#,
            Some(factories),
        );
        snap_shot(app, "closed-agent-alert")?;
        app.hide_hud(Some(factories));
        snap_shot(app, "closed-agent")?;

        // 10. closed-away
        app.handle_activity(r#"{"op":"end","id":"showcase-agent"}"#, Some(factories));
        let s = app.lang.strings();
        let report = AwayReport {
            duration: Duration::from_secs(42 * 60),
            items: vec![
                AwayItem {
                    glyph: Glyphs::BELL.to_string(),
                    text: s.demo_meeting.to_string(),
                    at: now - chrono::Duration::minutes(35),
                },
                AwayItem {
                    glyph: "mark:claude".to_string(),
                    text: format!("Windows Terminal · mochi · {}", s.activity_done),
                    at: now - chrono::Duration::minutes(21),
                },
                AwayItem {
                    glyph: Glyphs::WATER.to_string(),
                    text: format!("{} · 750/2000 ml", s.water_reminder),
                    at: now - chrono::Duration::minutes(8),
                },
            ],
        };
        app.show_news(report, Some(factories));
        app.news_flight_t = 1.0;
        app.news_companion.land();
        snap_shot(app, "closed-away")?;

        // 11. Drag-to-notch approach & active drop zone
        app.hide_news(Some(factories));
        app.set_expanded(false, Some(factories));
        app.on_drag_approach((340.0, 52.0), 0.9, Some(factories));
        app.snap_all_springs();
        app.drag_approach = 0.9;
        app.drag_phase = 0.8;
        snap_shot(app, "closed-drag-approach")?;

        app.on_drag_enter(3, (420.0, 110.0), Some(factories));
        app.snap_all_springs();
        app.drag_anim = 1.0;
        app.drag_phase = 1.2;
        snap_shot(app, "open-shelf-drop")?;

        let tmp_drop = std::env::temp_dir().join("mochi-showcase-drop.txt");
        let _ = std::fs::write(&tmp_drop, b"mochi");
        app.on_drag_drop(
            &[tmp_drop.to_string_lossy().into_owned()],
            Some((420.0, 110.0)),
            Some(factories),
        );
        let _ = std::fs::remove_file(&tmp_drop);
        app.snap_all_springs();
        app.drop_burst_t = 0.28;
        app.shelf_flash_t = 0.72;
        app.drop_celebrate_count = 3;
        snap_shot(app, "open-shelf-drop-burst")?;
        app.clear_shelf();
        app.undo = None;
        app.drop_burst_t = 1.0;
        app.shelf_flash_t = 0.0;
        Ok(())
    })();

    let done_txt = match res {
        Ok(()) => "ok".to_string(),
        Err(e) => format!("error: {e}"),
    };
    let _ = std::fs::write(dir.join("done.txt"), done_txt);
}
