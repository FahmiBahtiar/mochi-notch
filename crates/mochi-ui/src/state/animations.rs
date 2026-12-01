use std::time::{Duration, Instant};

use chrono::{Local, Timelike};

use mochi_winrt::native::{get_cursor_pos, get_idle_ms};
use mochi_winrt::paths::Glyphs;

use crate::d2d::D2dFactories;
use crate::features::companion::state::CompanionMode;
use crate::features::focus::state::{FocusState, focus_notice_to_hud};

use super::{AwayItem, AwayReport, FramePacing, HoverTarget, NotchApp, NotchPage};

impl NotchApp {
    pub fn step_animations(&mut self, dt: f64, _factories: Option<&D2dFactories>) -> bool {
        let scene_dt = dt.min(0.1);
        let dt = dt.min(0.05);
        if self.reduce_motion {
            self.width.snap();
            self.height.snap();
            self.radius.snap();
            self.expand.snap();
            self.hud.snap();
            self.ambient.snap();
            self.bubble.snap();
        }
        let shape_moving = self.width.step(dt)
            | self.height.step(dt)
            | self.radius.step(dt)
            | self.expand.step(dt)
            | self.hud.step(dt)
            | self.ambient.step(dt)
            | self.bubble.step(dt);
        self.frame_timings.moving = shape_moving;
        let mut moving = shape_moving;

        if self.reduce_motion {
            for s in &mut self.tab_slot_w {
                s.snap();
            }
            self.tab_pill_x.snap();
            self.tab_pill_w.snap();
            self.tab_bounce_t = 1.0;
        } else {
            for s in &mut self.tab_slot_w {
                moving |= s.step(dt);
            }
            moving |= self.tab_pill_x.step(dt);
            moving |= self.tab_pill_w.step(dt);
            if self.tab_bounce_t < 1.0 {
                self.tab_bounce_t = (self.tab_bounce_t + dt / 0.36).min(1.0);
                moving = true;
            }
        }
        let hover_k = 1.0 - (-20.0 * dt).exp();
        for i in 0..10 {
            let target = if self.expanded && self.hover == HoverTarget::Tab(i) {
                1.0
            } else {
                0.0
            };
            if self.reduce_motion {
                self.tab_hover_anim[i] = target;
            } else if (self.tab_hover_anim[i] - target).abs() > 0.004 {
                self.tab_hover_anim[i] += (target - self.tab_hover_anim[i]) * hover_k;
                moving = true;
            } else {
                self.tab_hover_anim[i] = target;
            }
        }
        if self.notif_pulse_t > 0.0 {
            if self.reduce_motion {
                self.notif_pulse_t = 0.0;
            } else {
                self.notif_pulse_t = (self.notif_pulse_t - dt / 0.8).max(0.0);
                moving = true;
            }
        }
        let gear_target = if self.expanded && self.hover == HoverTarget::SettingsBtn {
            1.0
        } else {
            0.0
        };
        if self.reduce_motion {
            self.gear_hover_anim = gear_target;
        } else if (self.gear_hover_anim - gear_target).abs() > 0.004 {
            self.gear_hover_anim += (gear_target - self.gear_hover_anim) * hover_k;
            moving = true;
        } else {
            self.gear_hover_anim = gear_target;
        }
        if self.page_slide_t < 1.0 {
            self.page_slide_t = (self.page_slide_t + dt / 0.24).min(1.0);
            moving = true;
        }
        if self.accent_t < 1.0 {
            self.accent_t = (self.accent_t + dt / 0.5).min(1.0);
            self.accent = self.accent_from.lerp(self.accent_to, self.accent_t as f32);
            moving = true;
        }
        if (self.hud_bar_fill - self.hud_bar_target).abs() > 0.2 {
            let k = 1.0 - (-20.0 * dt).exp();
            self.hud_bar_fill += (self.hud_bar_target - self.hud_bar_fill) * k;
            moving = true;
        } else {
            self.hud_bar_fill = self.hud_bar_target;
        }
        if self.lyric_scroll_t < 1.0 {
            self.lyric_scroll_t = (self.lyric_scroll_t + dt / 0.45).min(1.0);
            let ease = 1.0 - (1.0 - self.lyric_scroll_t).powi(3);
            self.lyric_scroll_y =
                self.lyric_scroll_from + (self.lyric_scroll_to - self.lyric_scroll_from) * ease;
            moving = true;
        }
        for (i, (bright, scale)) in self.lyric_line_anim.iter_mut().enumerate() {
            let target_b = if i as isize == self.lyric_index {
                1.0
            } else {
                0.0
            };
            let target_s = if i as isize == self.lyric_index {
                1.04
            } else {
                1.0
            };
            if (*bright - target_b).abs() > 0.005 || (*scale - target_s).abs() > 0.001 {
                let k = 1.0 - (-10.0 * dt).exp();
                *bright += (target_b - *bright) * k;
                *scale += (target_s - *scale) * k;
                moving = true;
            } else {
                *bright = target_b;
                *scale = target_s;
            }
        }
        if self.compact_swap_phase > 0.0 {
            if self.compact_swap_phase < 1.0 {
                self.compact_swap_phase += dt / 0.14;
                if self.compact_swap_phase >= 1.0 {
                    if let Some(inc) = self.compact_incoming.take() {
                        self.compact_text = inc;
                    }
                    self.compact_swap_phase = 1.0;
                }
            } else {
                self.compact_swap_phase += dt / 0.22;
                if self.compact_swap_phase >= 2.0 {
                    self.compact_swap_phase = 0.0;
                }
            }
            moving = true;
        }
        if self.news_active && self.news_flight_t < 1.0 {
            self.news_flight_t = (self.news_flight_t + dt / 0.75).min(1.0);
            if self.news_flight_t >= 1.0 {
                self.news_companion.land();
            }
            moving = true;
        }

        // Drag-to-notch approach, active drop zone, and drop burst animations
        let approach_target = if self.drag_approaching && !self.expanded {
            self.drag_approach_target.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if self.reduce_motion {
            self.drag_approach = approach_target;
        } else if (self.drag_approach - approach_target).abs() > 0.004 {
            let k = 1.0 - (-18.0 * dt).exp();
            self.drag_approach += (approach_target - self.drag_approach) * k;
            moving = true;
        } else {
            self.drag_approach = approach_target;
        }

        let drag_target = if self.drop_hinting { 1.0 } else { 0.0 };
        if self.reduce_motion {
            self.drag_anim = drag_target;
        } else if (self.drag_anim - drag_target).abs() > 0.004 {
            let rate = if self.drop_hinting { 16.0 } else { 26.0 };
            let k = 1.0 - (-rate * dt).exp();
            self.drag_anim += (drag_target - self.drag_anim) * k;
            moving = true;
        } else {
            self.drag_anim = drag_target;
        }

        if !self.reduce_motion
            && (self.drag_approaching || self.drop_hinting || self.drag_anim > 0.01)
        {
            self.drag_phase = (self.drag_phase + dt * 4.2) % (std::f64::consts::TAU * 100.0);
            self.dirty = true;
        }

        if self.drop_burst_t < 1.0 {
            if self.reduce_motion {
                self.drop_burst_t = 1.0;
            } else {
                self.drop_burst_t = (self.drop_burst_t + dt / 0.92).min(1.0);
                moving = true;
            }
        }
        if self.shelf_flash_t > 0.0 {
            if self.reduce_motion {
                self.shelf_flash_t = 0.0;
            } else {
                self.shelf_flash_t = (self.shelf_flash_t - dt / 1.05).max(0.0);
                moving = true;
            }
        }

        // Equalizer (smooth 100Hz centered pill waveform)
        let eq_running = self.media_state.as_ref().is_some_and(|m| m.is_playing)
            && self.is_visible()
            && !self.expanded
            && self.music_companion.mode == CompanionMode::Still
            && !self.reduce_motion;
        if eq_running {
            const ENV: [f64; 5] = [0.68, 0.94, 0.86, 1.0, 0.72];
            const F1: [f64; 5] = [1.0, 1.35, 1.15, 1.45, 0.95];
            const F2: [f64; 5] = [1.7, 2.1, 1.9, 2.3, 1.6];
            const P1: [f64; 5] = [0.0, 1.1, 2.3, 0.6, 1.9];
            const P2: [f64; 5] = [0.7, 2.0, 0.3, 1.5, 2.8];
            self.equalizer_phase =
                (self.equalizer_phase + dt * 5.4) % (std::f64::consts::TAU * 100.0);
            let k = 1.0 - (-18.0 * dt).exp();
            for i in 0..5 {
                let w1 = (self.equalizer_phase * F1[i] + P1[i]).sin() * 0.5 + 0.5;
                let w2 = (self.equalizer_phase * F2[i] + P2[i]).sin() * 0.5 + 0.5;
                let target = (0.22 + ENV[i] * (0.52 * w1 + 0.26 * w2)).clamp(0.20, 1.0);
                self.equalizer_bars[i] += (target - self.equalizer_bars[i]) * k;
            }
            self.dirty = true;
        } else if self.media_state.is_some() && !self.expanded && self.is_visible() {
            let k = 1.0 - (-14.0 * dt).exp();
            let mut settled = true;
            for bar in &mut self.equalizer_bars {
                if self.reduce_motion {
                    *bar = 0.18;
                } else if (*bar - 0.18).abs() > 0.004 {
                    *bar += (0.18 - *bar) * k;
                    settled = false;
                } else {
                    *bar = 0.18;
                }
            }
            if !settled {
                self.dirty = true;
            }
        }

        // Companion animators
        let bench_allows_cursor =
            self.bench.is_none() || self.bench.as_deref() == Some("idle-mouse");
        let track_cursor = !cfg!(test)
            && bench_allows_cursor
            && self.shots_dir.is_none()
            && (self.ambient_shown
                || self.expanded
                || self.clock_companion.mode != CompanionMode::Still
                || self.idle_companion.mode != CompanionMode::Still);
        let (cursor_px, cursor_off) = if track_cursor {
            let raw_px = self.bench_cursor_px.or_else(get_cursor_pos);
            let near_or_open =
                self.expanded || raw_px.is_some_and(|p| self.is_cursor_near_notch(p));
            if near_or_open {
                let px = raw_px.map(|(x, y)| (f64::from(x), f64::from(y)));
                let scale = self.window_scale.max(0.5);
                let center_x =
                    f64::from(self.window_screen_origin.0) + (self.window_w * scale) / 2.0;
                let center_y = f64::from(self.window_screen_origin.1) + 15.0 * scale;
                let off = px.map(|(cx, cy)| ((cx - center_x) / scale, (cy - center_y) / scale));
                (px, off)
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };
        if self.ambient_shown && !self.expanded {
            if self.visor_gaze.step(
                dt,
                self.visor_sleeping,
                self.reduce_motion,
                cursor_px,
                cursor_off,
            ) {
                self.dirty = true;
            }
            if self.visor_sleeping {
                self.zzz_accum += dt;
                if self.zzz_accum >= 0.22 {
                    self.zzz_accum -= 0.22;
                    self.zzz_step = (self.zzz_step + 1) % 10;
                    self.dirty = true;
                }
            }
        }
        let drop_cursor_off = self.drag_cursor_dip.map(|(cx, cy)| {
            let ref_x = self.window_w * 0.5 - 48.0;
            let ref_y = 108.0;
            (cx - ref_x, cy - ref_y)
        });
        let header_cursor_off = if self.expanded {
            let pill_cx = self.window_w * 0.5 - self.width.target * 0.5 + 34.0;
            cursor_px.map(|(cx, cy)| {
                let scale = self.window_scale.max(0.5);
                let ox = f64::from(self.window_screen_origin.0) + pill_cx * scale;
                let oy = f64::from(self.window_screen_origin.1) + 24.0 * scale;
                ((cx - ox) / scale, (cy - oy) / scale)
            })
        } else {
            None
        };
        if self
            .music_companion
            .tick(dt, self.reduce_motion, None, None)
            | self.news_companion.tick(dt, self.reduce_motion, None, None)
            | self.hud_companion.tick(dt, self.reduce_motion, None, None)
            | self
                .clock_companion
                .tick(dt, self.reduce_motion, cursor_px, cursor_off)
            | self
                .idle_companion
                .tick(dt, self.reduce_motion, cursor_px, cursor_off)
            | self
                .drop_companion
                .tick(dt, self.reduce_motion, cursor_px, drop_cursor_off)
            | self
                .header_cozmo
                .tick(dt, self.reduce_motion, cursor_px, header_cursor_off)
        {
            self.dirty = true;
        }

        if let Some(land_at) = self.hud_companion_land_at
            && Instant::now() >= land_at
        {
            self.hud_companion_land_at = None;
            self.hud_companion.land();
            self.dirty = true;
        }

        if (self.page == NotchPage::Agenda && self.calendar_fetching)
            || (self.page == NotchPage::Tasks && self.tasks_syncing)
            || (self.page == NotchPage::Weather && self.weather_searching)
        {
            self.refresh_angle = (self.refresh_angle + dt * 360.0) % 360.0;
            self.dirty = true;
        } else {
            self.refresh_angle = 0.0;
        }

        if !self.reduce_motion
            && self.is_visible()
            && self.expanded
            && self.page == NotchPage::Weather
        {
            self.weather_anim_phase =
                (self.weather_anim_phase + scene_dt * 2.2) % (std::f64::consts::TAU * 100.0);
            self.dirty = true;
        }
        if !self.reduce_motion && self.is_visible() && self.expanded && self.page == NotchPage::Pray
        {
            self.pray_anim_phase =
                (self.pray_anim_phase + scene_dt * 1.8) % (std::f64::consts::TAU * 100.0);
            self.dirty = true;
        }

        if !self.reduce_motion
            && self.is_visible()
            && self.activities.iter().any(|a| a.state == "Running")
        {
            self.agent_pulse_phase =
                (self.agent_pulse_phase + dt * 4.5) % (std::f64::consts::TAU * 100.0);
            self.dirty = true;
        }

        if !moving && self.animating {
            self.animating = false;
            self.fit_window(true);
            self.frame_timings.moving = false;
        }
        if moving {
            self.dirty = true;
        }
        self.last_gaze_idle_at = Instant::now();
        moving
    }

    pub fn is_cursor_near_notch(&self, cursor_px: (i32, i32)) -> bool {
        let scale = self.window_scale.max(0.5);
        let center_x = f64::from(self.window_screen_origin.0) + (self.window_w * scale) * 0.5;
        let top_y = f64::from(self.window_screen_origin.1);
        let dx = (f64::from(cursor_px.0) - center_x).abs() / scale;
        let dy = (f64::from(cursor_px.1) - top_y) / scale;
        let half_w = self.width.value.max(120.0) * 0.5 + 140.0;
        dx <= half_w && (-16.0..=140.0).contains(&dy)
    }

    pub fn poll_idle_gaze(&mut self, cursor_px: Option<(f64, f64)>) -> bool {
        let now = Instant::now();
        let dt = now.duration_since(self.last_gaze_idle_at).as_secs_f64();
        self.last_gaze_idle_at = now;
        let bench_allows_cursor =
            self.bench.is_none() || self.bench.as_deref() == Some("idle-mouse");
        if self.reduce_motion
            || !self.is_visible()
            || !bench_allows_cursor
            || self.shots_dir.is_some()
        {
            return false;
        }
        let mut woke = false;
        if self.ambient_shown
            && !self.expanded
            && !self.visor_sleeping
            && !self.visor_gaze.is_animating(false, self.reduce_motion)
        {
            woke |= self.visor_gaze.advance_idle(dt, cursor_px);
        }
        if !self.expanded
            && self.clock_companion.mode == CompanionMode::Perched
            && !self.clock_companion.is_animating(self.reduce_motion)
        {
            woke |= self.clock_companion.advance_idle(dt, cursor_px);
        }
        if self.expanded
            && self.idle_companion.mode == CompanionMode::Perched
            && !self.idle_companion.is_animating(self.reduce_motion)
        {
            woke |= self.idle_companion.advance_idle(dt, cursor_px);
        }
        if self.expanded
            && self.header_cozmo.mode == CompanionMode::Perched
            && !self.header_cozmo.is_animating(self.reduce_motion)
        {
            woke |= self.header_cozmo.advance_idle(dt, cursor_px);
        }
        if self.drop_companion.mode == CompanionMode::Perched
            && !self.drop_companion.is_animating(self.reduce_motion)
        {
            woke |= self.drop_companion.advance_idle(dt, cursor_px);
        }
        if self.hud_active
            && self.hud_companion.mode == CompanionMode::Perched
            && !self.hud_companion.is_animating(self.reduce_motion)
        {
            woke |= self.hud_companion.advance_idle(dt, None);
        }
        if self.news_active
            && self.news_companion.mode == CompanionMode::Perched
            && !self.news_companion.is_animating(self.reduce_motion)
        {
            woke |= self.news_companion.advance_idle(dt, None);
        }
        woke
    }

    pub fn frame_pacing(&self) -> FramePacing {
        if self.frame_timings.recording || self.bench_next_step_at.is_some() {
            return FramePacing::Transition;
        }
        if !self.is_visible() {
            return FramePacing::Idle;
        }
        let tab_dock_moving = self.tab_bounce_t < 1.0
            || self
                .tab_slot_w
                .iter()
                .any(|s| (s.value - s.target).abs() > 0.15 || s.velocity.abs() > 0.5)
            || (self.tab_pill_x.value - self.tab_pill_x.target).abs() > 0.15
            || self.tab_pill_x.velocity.abs() > 0.5
            || (self.tab_pill_w.value - self.tab_pill_w.target).abs() > 0.15
            || self.tab_pill_w.velocity.abs() > 0.5
            || self.tab_hover_anim.iter().any(|&h| h > 0.005 && h < 0.995)
            || (self.gear_hover_anim > 0.005 && self.gear_hover_anim < 0.995);
        let transition = self.animating
            || tab_dock_moving
            || self.page_slide_t < 1.0
            || self.accent_t < 1.0
            || self.lyric_scroll_t < 1.0
            || self.compact_swap_phase > 0.0
            || (self.news_active && self.news_flight_t < 1.0)
            || (self.hud_bar_fill - self.hud_bar_target).abs() > 0.2
            || self.drag_approaching
            || self.drop_hinting
            || self.drag_approach > 0.005
            || self.drag_anim > 0.005
            || self.drop_burst_t < 1.0
            || self.shelf_flash_t > 0.005
            || self.notif_pulse_t > 0.005;
        if transition {
            return FramePacing::Transition;
        }
        let ambient = (self.media_state.as_ref().is_some_and(|m| m.is_playing)
            && !self.expanded
            && !self.reduce_motion)
            || (self.media_state.is_some()
                && !self.expanded
                && !self.reduce_motion
                && self
                    .equalizer_bars
                    .iter()
                    .any(|&b| (b - 0.18).abs() > 0.004))
            || (self.ambient_shown
                && !self.expanded
                && !self.visor_sleeping
                && self.visor_gaze.is_animating(false, self.reduce_motion))
            || (!self.expanded && self.clock_companion.is_animating(self.reduce_motion))
            || (self.expanded && self.idle_companion.is_animating(self.reduce_motion))
            || self.drop_companion.is_animating(self.reduce_motion)
            || (self.expanded && self.header_cozmo.is_animating(self.reduce_motion))
            || self.hud_companion.is_animating(self.reduce_motion)
            || self.music_companion.is_animating(self.reduce_motion)
            || self.news_companion.is_animating(self.reduce_motion)
            || (!self.reduce_motion && self.activities.iter().any(|a| a.state == "Running"))
            || (self.expanded && self.page == NotchPage::Weather && !self.reduce_motion)
            || (self.expanded && self.page == NotchPage::Pray && !self.reduce_motion)
            || (self.page == NotchPage::Agenda && self.calendar_fetching)
            || (self.page == NotchPage::Tasks && self.tasks_syncing)
            || (self.page == NotchPage::Weather && self.weather_searching);
        if ambient {
            FramePacing::Ambient
        } else {
            FramePacing::Idle
        }
    }

    pub fn ambient_interval_ms(&self) -> u64 {
        let fast_ambient = (self.media_state.as_ref().is_some_and(|m| m.is_playing)
            && !self.expanded
            && !self.reduce_motion)
            || (self.media_state.is_some()
                && !self.expanded
                && !self.reduce_motion
                && self
                    .equalizer_bars
                    .iter()
                    .any(|&b| (b - 0.18).abs() > 0.004))
            || (self.ambient_shown
                && !self.expanded
                && !self.visor_sleeping
                && self.visor_gaze.is_animating(false, self.reduce_motion))
            || (!self.expanded && self.clock_companion.is_animating(self.reduce_motion))
            || (self.expanded && self.idle_companion.is_animating(self.reduce_motion))
            || self.drop_companion.is_animating(self.reduce_motion)
            || (self.expanded && self.header_cozmo.is_animating(self.reduce_motion))
            || self.hud_companion.is_animating(self.reduce_motion)
            || self.music_companion.is_animating(self.reduce_motion)
            || self.news_companion.is_animating(self.reduce_motion)
            || (!self.reduce_motion && self.activities.iter().any(|a| a.state == "Running"))
            || (self.page == NotchPage::Agenda && self.calendar_fetching)
            || (self.page == NotchPage::Tasks && self.tasks_syncing)
            || (self.page == NotchPage::Weather && self.weather_searching);
        if fast_ambient { 42 } else { 84 }
    }

    pub fn needs_continuous_frames(&self) -> bool {
        self.frame_pacing() != FramePacing::Idle
    }

    pub fn poll_periodic(&mut self, factories: Option<&D2dFactories>) {
        let now_inst = Instant::now();
        let now_local = Local::now().naive_local();
        if self.expanded && now_local.second() != self.last_clock_sec {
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
            && !self.seeking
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
