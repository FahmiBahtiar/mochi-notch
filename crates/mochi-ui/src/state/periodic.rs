use std::time::{Duration, Instant};

use chrono::{Local, Timelike};

use mochi_winrt::native::get_cursor_pos;
use mochi_winrt::native::get_idle_ms;
use mochi_winrt::paths::Glyphs;

use crate::d2d::D2dFactories;
use crate::features::focus::state::{FocusState, focus_notice_to_hud};

use super::{AwayItem, AwayReport, HoverTarget, NotchApp, NotchPage};

impl NotchApp {
    pub fn poll_periodic(&mut self, factories: Option<&D2dFactories>) {
        let now_inst = Instant::now();
        let now_local = Local::now().naive_local();
        let needs_sec_tick = self.expanded
            && (self.page == NotchPage::Pray
                || (self.page == NotchPage::Media
                    && self.media_state.as_ref().is_some_and(|m| m.is_playing)));
        if needs_sec_tick && now_local.second() != self.last_clock_sec {
            self.last_clock_sec = now_local.second();
            self.dirty = true;
        }

        // Store debounced save
        if let Some(at) = self.store_dirty_at
            && now_inst >= at
        {
            self.store_dirty_at = None;
            self.store.save_now();
        }

        // Undo toast expiry
        if let Some(ref u) = self.undo
            && now_inst >= u.expires_at
        {
            self.undo = None;
            self.dirty = true;
        }

        // Clipboard copied badge expiry
        if let Some(until) = self.clipboard_copied_until
            && now_inst >= until
        {
            self.clipboard_copied_until = None;
            self.clipboard_copied_id = None;
            self.dirty = true;
        }

        // Action confirmation & error expiry
        if let Some((_, until)) = self.action_confirm
            && now_inst >= until
        {
            self.action_confirm = None;
            self.dirty = true;
        }
        if let Some((_, until)) = self.action_error
            && now_inst >= until
        {
            self.action_error = None;
            self.dirty = true;
        }

        // HUD expiry
        if self.hud_active
            && let Some(dl) = self.hud_deadline
            && now_inst >= dl
        {
            self.hide_hud(factories);
        }

        // News expiry
        if self.news_active
            && let Some(dl) = self.news_deadline
            && now_inst >= dl
        {
            self.hide_news(factories);
        }

        // Pinned preview expiry
        if let Some(pin) = self.pinned_until
            && now_inst >= pin
            && self.expanded
            && self.hover == HoverTarget::None
            && !self.is_dragging_slider()
            && !self.task_input_focused
            && !self.agent_prompt_focused
            && !self.weather_search_focused
            && !self.pray_search_focused
        {
            self.pinned_until = None;
            self.set_expanded(false, factories);
        }

        // Hover delay
        if let Some(dl) = self.hover_deadline
            && now_inst >= dl
        {
            self.hover_deadline = None;
            if self.pending_expand {
                if self.hover != HoverTarget::Bubble {
                    if let Some(pt) = get_cursor_pos() {
                        let dx = f64::from(pt.0 - self.hover_from.0);
                        let dy = f64::from(pt.1 - self.hover_from.1);
                        if (dx * dx + dy * dy).sqrt() > 24.0 {
                            self.hover_from = pt;
                            self.hover_deadline = Some(
                                now_inst
                                    + Duration::from_millis(
                                        self.store.data.settings.hover_delay_ms.max(0) as u64,
                                    ),
                            );
                        } else {
                            self.set_expanded(true, factories);
                        }
                    } else {
                        self.set_expanded(true, factories);
                    }
                }
            } else if self.expanded && !self.pending_expand {
                if self.animating {
                    // Mouse-move handlers arm this 350 ms deadline whenever
                    // they see HoverTarget::None, but the hit map is
                    // deliberately unusable while a spring is in flight. That
                    // None means "unknown", not "cursor left", so defer — do
                    // not collapse a panel the user just opened merely
                    // because it is animating.
                    self.hover_deadline = Some(now_inst + Duration::from_millis(50));
                } else if self.cursor_dip_is_outside_expanded() {
                    if !self.dragging_out && !self.drop_hinting {
                        self.set_expanded(false, factories);
                    }
                } else {
                    // Settled and the cursor is still over the notch/panel:
                    // the deadline was armed by a stale-map miss. Drop it;
                    // the next genuine leave re-arms it from the settled map.
                    self.hover_deadline = None;
                }
            } else if !self.dragging_out && !self.drop_hinting {
                self.set_expanded(false, factories);
            }
        }

        // Activity expiry
        let before_act = self.activities.len();
        self.activities.retain(|a| a.expires > now_inst);
        if self.activities.len() != before_act {
            self.update_bubble();
            self.update_targets(factories);
        }

        // Focus timer tick
        let (focused, focus_notice) = self.focus.tick(&self.store.data.settings);
        if self.focus.state == FocusState::Running {
            let rem_secs = self.focus.remaining().as_secs();
            if rem_secs != self.last_focus_sec {
                self.last_focus_sec = rem_secs;
                self.dirty = true;
            }
        } else {
            self.last_focus_sec = u64::MAX;
        }
        if let Some(dur) = focused {
            let key = Local::now().format("%Y-%m-%d").to_string();
            let secs = dur.as_secs_f64().round() as i32;
            *self.store.data.focus.days.entry(key).or_insert(0) += secs;
            self.store_dirty_at = Some(now_inst + Duration::from_millis(500));
        }
        if let Some(notice) = focus_notice {
            let m = focus_notice_to_hud(notice, &self.store.data.settings, self.lang);
            self.show_hud(m, factories);
        }
        if self.focus.is_active() != self.focus_was_active {
            self.focus_was_active = self.focus.is_active();
            self.update_companion();
            self.update_targets(factories);
        }

        // Keyboard, Power & Presence (throttled to 100ms so 100Hz animation frames stay jitter-free)
        if now_inst.duration_since(self.last_os_poll) >= Duration::from_millis(100) {
            self.last_os_poll = now_inst;
            if self.bench.as_deref() == Some("idle-mouse") {
                let (cx, cy) = self.bench_cursor_px.unwrap_or((400, 500));
                let nx = if cx + 18 > 900 { 320 } else { cx + 18 };
                let ny = if cy + 7 > 700 { 420 } else { cy + 7 };
                self.bench_cursor_px = Some((nx, ny));
            }
            for m in self.keyboard_watcher.poll(self.lang) {
                self.show_hud(m, factories);
            }
            if let Some(m) = self.power_watcher.poll(self.lang) {
                self.show_hud(m, factories);
            }

            // Presence
            let idle_secs = self.simulated_idle_secs.unwrap_or_else(|| {
                if self.bench.is_some() {
                    0.0
                } else {
                    (get_idle_ms() as f64) / 1000.0
                }
            });
            let idle_after =
                f64::from(self.store.data.settings.companion_idle_minutes.max(1)) * 60.0;
            let sleep_after = f64::from(
                self.store
                    .data
                    .settings
                    .companion_sleep_minutes
                    .max(self.store.data.settings.companion_idle_minutes + 1),
            ) * 60.0;
            let next_pres = if idle_secs >= sleep_after {
                2
            } else if idle_secs >= idle_after {
                1
            } else {
                0
            };
            if !self.is_away && idle_secs >= 300.0 {
                self.is_away = true;
                if self.store.data.settings.pause_focus_when_away
                    && !self.media_state.as_ref().is_some_and(|m| m.is_playing)
                {
                    let (paused, focused) = self.focus.pause_after_idle(
                        Duration::from_secs_f64(idle_secs),
                        &self.store.data.settings,
                    );
                    if let Some(dur) = focused {
                        let key = Local::now().format("%Y-%m-%d").to_string();
                        *self.store.data.focus.days.entry(key).or_insert(0) +=
                            dur.as_secs_f64().round() as i32;
                    }
                    if paused {
                        self.away_items.push(AwayItem {
                            glyph: Glyphs::TIMER.to_string(),
                            text: self.lang.strings().away_focus_paused.to_string(),
                            at: now_local,
                        });
                    }
                }
            }
            if next_pres == 0 && idle_secs < self.last_idle_secs && self.last_idle_secs >= 60.0 {
                let items = std::mem::take(&mut self.away_items);
                let dur = Duration::from_secs_f64(self.last_idle_secs);
                self.is_away = false;
                if self.store.data.settings.away_summary_enabled
                    && !items.is_empty()
                    && self.is_visible()
                    && !self.expanded
                {
                    self.show_news(
                        AwayReport {
                            duration: dur,
                            items,
                        },
                        factories,
                    );
                }
            }
            self.last_idle_secs = idle_secs;
            if next_pres != self.presence_state {
                self.presence_state = next_pres;
                self.update_companion();
                self.update_targets(factories);
            }
        }

        // Lyrics sync
        self.update_lyric_line(factories);

        // Prayer schedule & notifications (only check once per minute or before first schedule)
        let pray_min = now_local.hour() * 60 + now_local.minute();
        if self.pray_schedule.is_none() || pray_min != self.last_prayer_check_min {
            self.last_prayer_check_min = pray_min;
            self.check_prayer_notifications(now_local, factories);
        }

        // Bench transitions driver
        if self.bench.as_deref() == Some("transitions")
            && let Some(next_at) = self.bench_next_step_at
            && now_inst >= next_at
            && !self.bench_done
        {
            self.step_bench_transitions(factories);
        }
    }
}
