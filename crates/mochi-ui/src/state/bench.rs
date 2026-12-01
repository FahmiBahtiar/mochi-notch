use std::time::{Duration, Instant};

use chrono::Local;

use mochi_winrt::lyrics::Lyrics;
use mochi_winrt::media::MediaState;
use mochi_winrt::paths::{Glyphs, HudMessage};

use crate::d2d::D2dFactories;

use super::{NotchApp, NotchPage};

impl NotchApp {
    pub fn start_bench(&mut self, factories: Option<&D2dFactories>) {
        let Some(ref b) = self.bench.clone() else {
            return;
        };
        match b.as_str() {
            "idle" => {
                self.store.data.settings.companion_enabled = true;
                self.presence_state = 0;
                self.update_companion();
                self.update_targets(factories);
                self.snap_all_springs();
                self.animating = false;
            }
            "idle-mouse" => {
                self.store.data.settings.companion_enabled = true;
                self.presence_state = 0;
                self.bench_cursor_px = Some((400, 500));
                self.update_companion();
                self.update_targets(factories);
                self.snap_all_springs();
                self.animating = false;
            }
            "music" => self.simulate_bench_track(factories),
            "agent" => {
                let _ = self.handle_activity(
                    r#"{"op":"set","id":"bench-agent","title":"Copilot","text":"working","icon":"copilot","state":"running"}"#,
                    factories,
                );
                self.hide_hud(factories);
                self.snap_all_springs();
                self.animating = false;
            }
            "open" | "open-media" => {
                self.simulate_bench_track(factories);
                self.show_page("media", 300, factories);
            }
            "open-weather" => {
                let now = Local::now().naive_local();
                self.weather_report = Some(mochi_winrt::weather::WeatherReport {
                    temperature: 28.0,
                    feels_like: Some(30.0),
                    humidity: Some(72),
                    wind_kmh: Some(12.0),
                    uv_index: Some(5.0),
                    code: 2,
                    is_day: true,
                    high: Some(31.0),
                    low: Some(24.0),
                    rain_at: None,
                    rain_chance: 20,
                    icon: "PartlyCloudy".to_string(),
                    description: "Partly cloudy".to_string(),
                    temperature_text: "28°".to_string(),
                    hourly: Vec::new(),
                    fetched_at: now,
                });
                self.show_page("weather", 300, factories);
            }
            "focus" => {
                self.focus.start();
                self.update_companion();
                self.update_targets(factories);
            }
            "sleep" | "sleeping" => {
                self.store.data.settings.companion_enabled = true;
                self.simulated_idle_secs = Some(1800.0);
                self.presence_state = 2;
                self.update_companion();
                self.update_targets(factories);
            }
            "transitions" => {
                self.simulate_bench_track(factories);
                self.bench_cycle = 1;
                self.bench_step = 0;
                self.bench_next_step_at = Some(Instant::now() + Duration::from_secs(3));
            }
            _ => {}
        }
    }

    fn simulate_bench_track(&mut self, factories: Option<&D2dFactories>) {
        let mut lrc = String::new();
        let mut line = 1;
        let mut secs = 0;
        while secs < 600 {
            lrc.push_str(&format!(
                "[{:02}:{:02}.00] Line {} of benchmark lyrics\n",
                secs / 60,
                secs % 60,
                line
            ));
            line += 1;
            secs += 4;
        }
        self.lyrics_service.seed("Mochi", "Benchmark", &lrc);
        let parsed = Lyrics::parse(&lrc);
        let state = MediaState {
            title: "Benchmark".to_string(),
            artist: "Mochi".to_string(),
            source_app: String::new(),
            is_playing: true,
            position_secs: 0.0,
            duration_secs: 600.0,
            position_updated_at: Instant::now(),
            playback_rate: 1.0,
            thumbnail_bytes: None,
            thumbnail_id: 0,
        };
        self.apply_media_snapshot(Some(state), None, factories);
        self.set_lyrics(parsed, factories);
    }

    pub(super) fn step_bench_transitions(&mut self, factories: Option<&D2dFactories>) {
        if self.bench_cycle > 12 {
            self.frame_timings.note("end");
            self.bench_done = true;
            self.bench_next_step_at = None;
            return;
        }
        let labels = [
            "open",
            "tab-agenda",
            "tab-tasks",
            "tab-media",
            "close",
            "hud",
            "hud-exit",
        ];
        let label = labels[self.bench_step];
        self.frame_timings.begin(label, self.bench_cycle);
        match self.bench_step {
            0 => self.show_page("media", 300, factories),
            1 => self.select_page(NotchPage::Agenda, factories),
            2 => self.select_page(NotchPage::Tasks, factories),
            3 => self.select_page(NotchPage::Media, factories),
            4 => self.set_expanded(false, factories),
            5 => {
                let mut m = HudMessage::new(Glyphs::VOLUME_2, "Volume");
                m.value = Some("50".to_string());
                m.level = Some(0.5);
                m.duration_ms = 60_000;
                self.show_hud(m, factories);
            }
            6 => self.hide_hud(factories),
            _ => {}
        }
        self.frame_timings.moving = self.animating;
        self.bench_step += 1;
        if self.bench_step >= labels.len() {
            self.bench_step = 0;
            self.bench_cycle += 1;
        }
        self.bench_next_step_at = Some(Instant::now() + Duration::from_millis(1200));
    }
}
