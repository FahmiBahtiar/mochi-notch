use std::time::{Duration, Instant};

use chrono::{Local, Timelike};

use mochi_winrt::mochi_spring;

use crate::d2d::{D2dFactories, FontKind, TextStyle};
use crate::features::companion::state::CompanionMode;

use super::{
    BUBBLE_GAP, BUBBLE_WIDTH, COMPACT_AMBIENT, COMPACT_IDLE, COMPACT_IDLE_TIMER,
    COMPACT_IDLE_WEATHER, COMPACT_IDLE_WITH_COMPANION, COMPACT_RADIUS, EAR, EXPANDED_RADIUS,
    EXPANDED_SHORT, EXPANDED_WIDE, HUD_HEIGHT, HUD_MIN_WIDTH, NEWS_WIDTH, NotchApp, NotchPage,
    PEEK_HEIGHT, PEEK_WIDTH, PRIVACY_GAP, TAB_COUNT, TAB_GAP, TAB_INACTIVE_W,
};

impl NotchApp {
    pub fn set_expanded(&mut self, expanded: bool, factories: Option<&D2dFactories>) {
        if self.expanded == expanded {
            return;
        }
        self.expanded = expanded;
        self.peeking = false;
        if expanded {
            self.interrupt_hud();
            self.hide_news(factories);
            self.clock_companion.stop();
            self.header_cozmo.perch();
            self.sync_tab_dock_targets(factories);
            self.compact_marquee_active = false;
            self.compact_marquee_offset = 0.0;
            self.compact_swap_phase = 0.0;
            self.compact_incoming = None;
            self.title_reveal_at = Some(Instant::now() + Duration::from_millis(450));
        } else {
            self.header_cozmo.stop();
            self.tab_hover_anim = [0.0; TAB_COUNT];
            self.gear_hover_anim = 0.0;
            self.action_slider_drag = None;
            self.action_confirm = None;
            self.title_reveal_at = None;
            self.title_marquee_active = false;
            self.title_marquee_offset = 0.0;
            self.compact_marquee_active = false;
            self.compact_marquee_offset = 0.0;
            self.compact_swap_phase = 0.0;
            self.compact_incoming = None;
            self.task_input_focused = false;
            self.agent_prompt_focused = false;
            self.weather_search_focused = false;
            self.weather_picker_open = false;
            self.pray_search_focused = false;
            self.pray_picker_open = false;
            self.drop_hinting = false;
            self.drag_approaching = false;
            self.drag_approach_target = 0.0;
            self.drag_opened_notch = false;
            self.drag_prev_page = None;
            self.focus_picker_open = false;
        }
        self.update_targets(factories);
        self.sync_sysinfo_active();
        if expanded {
            if self.page == NotchPage::Action {
                if let Some(ref svc) = self.action_service {
                    svc.refresh();
                }
                if let Some(ref svc) = self.audio_service {
                    svc.refresh_render_state();
                }
            }
        } else {
            self.show_next_hud(factories);
            self.update_companion();
        }
    }

    pub fn tab_label(&self, idx: usize) -> &'static str {
        let s = self.lang.strings();
        match idx {
            1 => s.tab_agenda,
            2 => s.tab_focus,
            3 => s.tab_water,
            4 => s.tab_pray,
            5 => s.tab_tasks,
            6 => s.tab_shelf,
            7 => s.tab_notifications,
            8 => s.tab_clipboard,
            9 => s.tab_weather,
            10 => s.tab_action,
            11 => s.tab_system,
            _ => s.tab_media,
        }
    }

    pub fn tab_active_width(&self, idx: usize, factories: Option<&D2dFactories>) -> f64 {
        let key = (self.lang, factories.is_some());
        if self.tab_active_widths_key == Some(key) {
            return self.tab_active_widths[idx];
        }
        self.measure_tab_active_width(idx, factories)
    }

    fn measure_tab_active_width(&self, idx: usize, factories: Option<&D2dFactories>) -> f64 {
        let label = self.tab_label(idx);
        let lw = if let Some(f) = factories {
            f64::from(
                f.measure_text(
                    label,
                    100.0,
                    TextStyle::measure(FontKind::Ui, 11.0).semibold(),
                )
                .0,
            )
        } else {
            label.chars().count() as f64 * 6.2
        };
        (24.0 + lw + 12.0).clamp(54.0, 92.0)
    }

    pub fn ensure_tab_active_widths(&mut self, factories: Option<&D2dFactories>) {
        let key = (self.lang, factories.is_some());
        if self.tab_active_widths_key == Some(key) {
            return;
        }
        for i in 0..TAB_COUNT {
            self.tab_active_widths[i] = self.measure_tab_active_width(i, factories);
        }
        self.tab_active_widths_key = Some(key);
    }

    pub fn sync_tab_dock_targets(&mut self, factories: Option<&D2dFactories>) {
        self.ensure_tab_active_widths(factories);
        let active = self.page as usize;
        let mut x = 0.0;
        for i in 0..TAB_COUNT {
            let w = if i == active {
                self.tab_active_widths[i]
            } else {
                TAB_INACTIVE_W
            };
            self.tab_slot_w[i].target = w;
            if i == active {
                self.tab_pill_x.target = x;
                self.tab_pill_w.target = w;
            }
            x += w + TAB_GAP;
        }
    }

    pub fn select_page(&mut self, page: NotchPage, factories: Option<&D2dFactories>) {
        if self.page == page {
            return;
        }
        let prev = self.page;
        self.page = page;
        self.task_input_focused = false;
        self.agent_prompt_focused = false;
        self.weather_search_focused = false;
        self.weather_picker_open = false;
        self.pray_search_focused = false;
        self.pray_picker_open = false;
        self.focus_picker_open = false;
        self.action_slider_drag = None;
        self.action_confirm = None;
        self.update_targets(factories);
        self.sync_tab_dock_targets(factories);
        self.sync_sysinfo_active();
        if self.expanded && page == NotchPage::Action {
            if let Some(ref svc) = self.action_service {
                svc.refresh();
            }
            if let Some(ref svc) = self.audio_service {
                svc.refresh_render_state();
            }
        }
        let animate = self.expand.value > 0.01 && !self.reduce_motion;
        if animate {
            self.tab_bounce_t = 0.0;
            self.page_slide_dir = if page > prev { 1.0 } else { -1.0 };
            self.page_slide_t = 0.0;
        } else {
            for s in &mut self.tab_slot_w {
                s.snap();
            }
            self.tab_pill_x.snap();
            self.tab_pill_w.snap();
            self.tab_bounce_t = 1.0;
            self.page_slide_t = 1.0;
        }
        self.dirty = true;
    }

    pub fn step_page(&mut self, delta: i32, factories: Option<&D2dFactories>) {
        let pages = NotchPage::ALL;
        let cur = self.page as isize;
        let next = (cur + delta as isize).rem_euclid(pages.len() as isize) as usize;
        self.select_page(pages[next], factories);
    }

    pub fn show_page(&mut self, name: &str, seconds: u64, factories: Option<&D2dFactories>) {
        let page = match name.to_ascii_lowercase().as_str() {
            "agenda" | "calendar" | "kalender" => NotchPage::Agenda,
            "focus" | "fokus" => NotchPage::Focus,
            "water" | "air" => NotchPage::Water,
            "pray" | "sholat" | "salat" => NotchPage::Pray,
            "tasks" | "tugas" => NotchPage::Tasks,
            "shelf" | "rak" => NotchPage::Shelf,
            "notifications" | "alerts" | "notifikasi" => NotchPage::Notifications,
            "clipboard" | "clip" | "riwayat" => NotchPage::Clipboard,
            "weather" | "cuaca" => NotchPage::Weather,
            "action" | "actions" | "aksi" | "controls" => NotchPage::Action,
            "system" | "sys" | "sistem" | "stats" => NotchPage::System,
            _ => NotchPage::Media,
        };
        self.select_page(page, factories);
        self.capturable = true;
        self.pinned_until = Some(Instant::now() + Duration::from_secs(seconds.clamp(1, 300)));
        self.hover_deadline = None;
        self.set_expanded(true, factories);
    }

    pub fn update_targets(&mut self, factories: Option<&D2dFactories>) {
        let has_media = self.media_state.is_some();
        let has_lyrics = has_media && self.lyrics.is_some();
        let ambient = self.ambient_shown;
        let has_weather = self.weather_report.is_some();
        let compact_weather =
            has_weather && !has_media && !self.focus.is_active() && self.upcoming_text.is_none();
        let show_clock_companion = self.clock_companion.mode != CompanionMode::Still
            && !has_media
            && !self.focus.is_active()
            && self.upcoming_text.is_none();

        let mut compact = if ambient {
            COMPACT_AMBIENT
        } else if has_media {
            self.media_compact(factories)
        } else if self.upcoming_text.is_some() {
            self.event_compact(factories)
        } else if self.focus.is_active() {
            COMPACT_IDLE_TIMER
        } else if compact_weather {
            COMPACT_IDLE_WEATHER
        } else if show_clock_companion {
            COMPACT_IDLE_WITH_COMPANION
        } else {
            COMPACT_IDLE
        };

        let dots = if !self.privacy_shown() || ambient {
            0
        } else {
            usize::from(!self.camera_apps.is_empty()) + usize::from(!self.mic_apps.is_empty())
        };
        let privacy_room = if dots == 0 {
            0.0
        } else {
            (dots as f64) * 6.0 + ((dots - 1) as f64) * 3.0 + PRIVACY_GAP
        };
        compact.0 += 2.0 * privacy_room;

        let expanded_sz = match self.page {
            NotchPage::Agenda
            | NotchPage::Pray
            | NotchPage::Tasks
            | NotchPage::Shelf
            | NotchPage::Notifications
            | NotchPage::Clipboard
            | NotchPage::Weather
            | NotchPage::Action
            | NotchPage::System => EXPANDED_WIDE,
            NotchPage::Media if has_lyrics => EXPANDED_WIDE,
            _ => EXPANDED_SHORT,
        };
        self.layout_activity_panel(expanded_sz.0);

        let show_news = self.news_active && !self.expanded;
        let show_hud = !show_news && self.hud_active && !self.expanded;
        if show_news || show_hud {
            self.overlay_is_news = show_news;
        }

        let news_count = self
            .news_report
            .as_ref()
            .map_or(0, |r| r.items.len().min(4));
        let target = if self.expanded {
            expanded_sz
        } else if show_news {
            (NEWS_WIDTH, 50.0 + 22.0 * (news_count as f64))
        } else if show_hud {
            (
                compact
                    .0
                    .max(HUD_MIN_WIDTH.max(self.hud_width) + 2.0 * privacy_room),
                HUD_HEIGHT,
            )
        } else if self.drag_approaching && self.drag_approach_target > 0.01 {
            let ap = self.drag_approach_target.clamp(0.0, 1.0);
            (compact.0.max(210.0) + 24.0 * ap, compact.1 + 12.0 * ap)
        } else if self.peeking {
            (compact.0 + PEEK_WIDTH, compact.1 + PEEK_HEIGHT)
        } else {
            compact
        };

        let motion =
            mochi_spring::port::shape_motion(self.expanded, self.store.data.settings.calm_motion);
        for s in [
            &mut self.width,
            &mut self.height,
            &mut self.radius,
            &mut self.expand,
            &mut self.ambient,
        ] {
            s.stiffness = motion.stiffness;
            s.damping_ratio = motion.damping_ratio;
        }

        let radius_target = if self.expanded {
            EXPANDED_RADIUS
        } else if show_news {
            22.0
        } else if self.drag_approaching && self.drag_approach_target > 0.01 {
            COMPACT_RADIUS + 5.0 * self.drag_approach_target.clamp(0.0, 1.0)
        } else {
            COMPACT_RADIUS
        };
        let expand_target = if self.expanded { 1.0 } else { 0.0 };
        let hud_target = if show_hud || show_news { 1.0 } else { 0.0 };
        let ambient_target = if ambient { 1.0 } else { 0.0 };
        let bubble_target = if self.bubble_item.is_some() && !self.expanded {
            1.0
        } else {
            0.0
        };
        // A refresh that recomputes the same targets has no spring to run.
        // Flagging it as animating would make the last rendered hit map look
        // stale forever while collapsed in the blocking idle message loop,
        // because nothing steps (and clears) the flag in that state.
        let targets_changed = self.width.target != target.0
            || self.height.target != target.1
            || self.radius.target != radius_target
            || self.expand.target != expand_target
            || self.hud.target != hud_target
            || self.ambient.target != ambient_target
            || self.bubble.target != bubble_target;
        self.width.target = target.0;
        self.height.target = target.1;
        self.radius.target = radius_target;
        self.expand.target = expand_target;
        self.hud.target = hud_target;
        self.ambient.target = ambient_target;
        self.bubble.target = bubble_target;

        if self.expanded && self.page == NotchPage::Media && self.media_state.is_none() {
            self.idle_companion.perch();
        } else {
            self.idle_companion.stop();
        }

        let (old_w, old_h) = (self.window_w, self.window_h);
        if targets_changed || self.animating {
            self.fit_window(false);
        }
        if targets_changed
            || (self.window_w - old_w).abs() > 0.5
            || (self.window_h - old_h).abs() > 0.5
        {
            self.animating = true;
            self.dirty = true;
        }
    }

    pub fn fit_window(&mut self, allow_shrink: bool) {
        let (side_room, bottom_room, overshoot) = if allow_shrink {
            (30.0, 36.0, 1.0)
        } else {
            (40.0, 48.0, 1.06)
        };
        let bubble_room =
            if (self.bubble_item.is_some() && !self.expanded) || self.bubble.value > 0.001 {
                2.0 * (BUBBLE_GAP + BUBBLE_WIDTH + EAR)
            } else {
                0.0
            };
        let has_panel = !self.activities.is_empty() && (self.expanded || self.expand.value > 0.001);
        let (pw, ph) = if !has_panel {
            (0.0, 0.0)
        } else if self.panel_below {
            (0.0, BUBBLE_GAP + self.panel_height())
        } else {
            (2.0 * (BUBBLE_GAP + self.panel_width + EAR), 0.0)
        };

        let mut w = self.width.value.max(self.width.target) * overshoot
            + 2.0 * EAR
            + 2.0 * side_room
            + bubble_room.max(pw);
        let mut h = (self.height.value.max(self.height.target) * overshoot)
            .max(self.height.value.max(self.height.target) + ph)
            + bottom_room;

        w = w.max(160.0);
        h = h.max(64.0);
        w = (w / 2.0).ceil() * 2.0;
        h = h.ceil();

        if !allow_shrink {
            w = w.max(self.window_w);
            h = h.max(self.window_h);
        }
        if (self.window_w - w).abs() > 0.5 || (self.window_h - h).abs() > 0.5 {
            self.dirty = true;
        }
        self.window_w = w;
        self.window_h = h;
    }

    pub fn set_compact_text(&mut self, text: impl Into<String>) {
        let text = text.into();
        if self.compact_swap_phase > 0.0 && self.compact_swap_phase < 1.0 {
            self.compact_incoming = Some(text);
            return;
        }
        if text == self.compact_text {
            return;
        }
        if self.reduce_motion
            || self.expanded
            || self.expand.value > 0.05
            || self.compact_text.is_empty()
        {
            self.compact_text = text;
            self.compact_swap_phase = 0.0;
            self.compact_incoming = None;
        } else {
            self.compact_incoming = Some(text);
            self.compact_swap_phase = 0.001;
        }
        self.dirty = true;
    }

    pub fn update_clock(&mut self, factories: Option<&D2dFactories>) {
        let now = Local::now().naive_local();
        let minute_key = now.hour() * 60 + now.minute();
        if self.media_state.is_none()
            && self.calendar_events.is_empty()
            && self.activities.is_empty()
            && !self.focus.is_active()
            && self.upcoming_text.is_none()
            && self.last_clock_minute == minute_key
        {
            return;
        }
        self.last_clock_minute = minute_key;
        let time = format!("{:02}:{:02}", now.hour(), now.minute());
        self.clock_text.clone_from(&time);
        let upcoming_ev = if self.store.data.settings.calendar_in_compact {
            self.calendar_events
                .iter()
                .filter(|e| {
                    !e.all_day && e.start > now && (e.start - now) <= chrono::Duration::minutes(15)
                })
                .min_by_key(|e| e.start)
                .cloned()
        } else {
            None
        };
        self.upcoming_event = upcoming_ev.clone();
        let upcoming = if self.media_state.is_none()
            && let Some(ref ev) = upcoming_ev
        {
            Some(format!("{} {}", ev.title, self.format_until(ev.start, now)))
        } else {
            None
        };
        if upcoming != self.upcoming_text {
            self.upcoming_text = upcoming.clone();
            self.update_targets(factories);
        }
        if self.media_state.is_none() {
            self.set_compact_text(upcoming.unwrap_or(time));
        }
        self.update_bubble();
    }
}
