use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

use chrono::{Datelike, Local, Timelike};

use mochi_winrt::google::GoogleAuth;
use mochi_winrt::lyrics::LyricsService;
use mochi_winrt::mochi_system::actions::QuickActionsSnapshot;
use mochi_winrt::mochi_system::telemetry::{SystemSubTab, TelemetryHistory};
use mochi_winrt::notifications::NotificationAccess;
use mochi_winrt::paths::AppStore;
use mochi_winrt::strings::{Language, LiveLanguage};
use mochi_winrt::watchers::{KeyboardWatcher, PowerWatcher, is_motion_reduced};

use crate::features::companion::state::{CompanionAnimator, GazeState};
use crate::features::focus::state::FocusController;
use crate::features::hud::state::HudQueue;
use crate::features::notifications::state::NotificationCenter;
use crate::theme::DEFAULT_ACCENT;

use super::{
    COMPACT_IDLE, COMPACT_RADIUS, FrameTimings, HoverTarget, NotchApp, NotchPage, OnlineSyncConfig,
    Spring, TAB_COUNT, TAB_INACTIVE_W,
};

impl NotchApp {
    pub fn new(
        bench: Option<String>,
        bench_variant: Option<String>,
        shots_dir: Option<PathBuf>,
        frames_path: Option<PathBuf>,
    ) -> Self {
        let store = if cfg!(test) {
            AppStore::in_memory()
        } else {
            AppStore::load()
        };
        let lang = Language::resolve(store.data.settings.language.as_deref());
        let live_lang = LiveLanguage::new(lang);
        let focus = FocusController::new(&store.data.settings);
        let now_local = Local::now();
        let now_str = now_local.format("%H:%M").to_string();
        let today = now_local.date_naive();
        let reduce_motion = if cfg!(test) {
            false
        } else {
            is_motion_reduced()
        };
        let initial_online_cfg = OnlineSyncConfig {
            lang,
            calendar_ids: store.data.settings.calendar_ids.clone(),
            tasks_sync_enabled: store.data.settings.tasks_sync_enabled,
            tasks_list_id: store.data.settings.tasks_list_id.clone(),
            weather_coords: if store.data.settings.weather_enabled {
                store
                    .data
                    .settings
                    .weather_latitude
                    .zip(store.data.settings.weather_longitude)
            } else {
                None
            },
            update_check_enabled: store.data.settings.update_check_enabled
                || store.data.settings.auto_update_enabled,
        };

        let mut app = Self {
            store,
            lang,
            live_lang,
            page: NotchPage::Media,
            expanded: false,
            pending_expand: false,
            hover_deadline: None,
            hover_from: (0, 0),
            peeking: false,
            animating: false,
            pinned_until: None,
            hidden_by_user: false,
            fullscreen_app: false,
            session_locked: false,
            capturable: shots_dir.is_some(),
            keyboard_mode: false,
            previous_foreground: 0,
            drop_hinting: false,
            dragging_out: false,
            drag_approaching: false,
            drag_approach: 0.0,
            drag_approach_target: 0.0,
            drag_anim: 0.0,
            drag_phase: 0.0,
            drag_cursor_dip: None,
            drag_file_count: 0,
            drag_opened_notch: false,
            drag_prev_page: None,
            drop_burst_t: 1.0,
            drop_burst_pos: None,
            shelf_flash_t: 0.0,
            shelf_flash_count: 0,
            drop_celebrate_count: 0,

            width: Spring::new(COMPACT_IDLE.0, 0.1),
            height: Spring::new(COMPACT_IDLE.1, 0.1),
            radius: Spring::new(COMPACT_RADIUS, 0.1),
            expand: Spring::new(0.0, 0.002),
            hud: Spring::new(0.0, 0.002),
            ambient: Spring::new(0.0, 0.002),
            bubble: Spring::new(0.0, 0.002),

            tab_slot_w: std::array::from_fn(|i| {
                let mut s = Spring::new(if i == 0 { 76.0 } else { TAB_INACTIVE_W }, 0.1);
                s.stiffness = 460.0;
                s.damping_ratio = 0.82;
                s
            }),
            tab_pill_x: {
                let mut s = Spring::new(0.0, 0.1);
                s.stiffness = 480.0;
                s.damping_ratio = 0.80;
                s
            },
            tab_pill_w: {
                let mut s = Spring::new(76.0, 0.1);
                s.stiffness = 480.0;
                s.damping_ratio = 0.80;
                s
            },
            tab_hover_anim: [0.0; TAB_COUNT],
            gear_hover_anim: 0.0,
            tab_bounce_t: 1.0,
            page_slide_dir: 0.0,
            page_slide_t: 1.0,

            compact_text: now_str,
            compact_incoming: None,
            compact_swap_phase: 0.0,
            compact_marquee_offset: 0.0,
            compact_marquee_active: false,
            title_marquee_offset: 0.0,
            title_marquee_active: false,
            title_reveal_at: None,

            media_state: None,
            next_source: None,
            artwork_id: 0,
            artwork_frame: None,
            accent: DEFAULT_ACCENT,
            accent_from: DEFAULT_ACCENT,
            accent_to: DEFAULT_ACCENT,
            accent_t: 1.0,
            equalizer_phase: 0.0,
            equalizer_bars: [0.18; 5],
            seeking: false,
            seek_fraction: 0.0,
            lyrics: None,
            lyrics_track: None,
            lyric_index: -1,
            lyric_scroll_y: 0.0,
            lyric_scroll_from: 0.0,
            lyric_scroll_to: 0.0,
            lyric_scroll_t: 1.0,
            lyric_line_anim: Vec::new(),
            lyric_line_heights: Vec::new(),
            lyric_heights_key: (None, 0),

            hud_queue: HudQueue::default(),
            hud_active: false,
            hud_deadline: None,
            hud_width: 0.0,
            hud_bar_fill: 0.0,
            hud_bar_target: 0.0,
            chimed_tags: HashSet::new(),
            news_active: false,
            news_deadline: None,
            news_report: None,
            news_flight_t: 1.0,
            overlay_is_news: false,
            ambient_shown: false,
            force_ambient: false,
            visor_gaze: GazeState::default(),
            visor_sleeping: false,
            zzz_step: 0,
            zzz_accum: 0.0,

            music_companion: CompanionAnimator::default(),
            news_companion: CompanionAnimator::default(),
            hud_companion: CompanionAnimator::default(),
            hud_companion_land_at: None,
            clock_companion: CompanionAnimator::default(),
            idle_companion: CompanionAnimator::default(),
            drop_companion: CompanionAnimator::default(),
            header_cozmo: CompanionAnimator::default(),

            presence_state: 0,
            is_away: false,
            last_idle_secs: 0.0,
            away_items: Vec::new(),
            simulated_idle_secs: None,

            camera_apps: Vec::new(),
            mic_apps: Vec::new(),
            mic_muted: false,

            activities: Vec::new(),
            activity_requests: VecDeque::new(),
            bubble_item: None,
            panel_width: 320.0,
            panel_below: false,
            last_jump_id: None,
            last_jump_at: None,
            agent_pulse_phase: 0.0,
            agent_prompt_input: String::new(),
            agent_prompt_focused: false,
            copilot_hooks_on: false,

            notifications: NotificationCenter::new(),
            notifications_scroll: 0.0,
            win_notif_access: NotificationAccess::Unspecified,
            notif_pulse_t: 0.0,

            clipboard_items: Vec::new(),
            clipboard_scroll: 0.0,
            clipboard_selected: 0,
            next_clipboard_id: 1,
            last_clipboard_seq: 0,
            clipboard_copied_id: None,
            clipboard_copied_until: None,

            google_auth: Arc::new(Mutex::new(GoogleAuth::new())),
            calendars: Vec::new(),
            calendar_events: Vec::new(),
            calendar_fetching: false,
            calendar_connecting: false,
            calendar_cancel: None,
            calendar_error: None,
            calendar_last_fetched: None,
            upcoming_event: None,
            upcoming_text: None,
            agenda_scroll: 0.0,
            calendar_view_year: today.year(),
            calendar_view_month: today.month(),
            calendar_selected_date: today,

            focus,
            focus_was_active: false,
            focus_picker_open: false,
            focus_picker_scroll: 0.0,

            tasks_scroll: 0.0,
            task_input: String::new(),
            task_input_focused: false,
            tasks_syncing: false,
            tasks_error: None,
            task_lists: Vec::new(),
            tasks_last_synced: None,

            shelf_items: Vec::new(),
            shelf_scroll: 0.0,
            next_image_id: 1000,
            undo: None,

            weather_report: None,
            weather_places: Vec::new(),
            weather_searching: false,
            weather_picker_open: false,
            weather_search_input: String::new(),
            weather_search_focused: false,
            weather_anim_phase: 0.0,

            pray_schedule: None,
            pray_sent_tags: HashSet::new(),
            pray_picker_open: false,
            pray_search_input: String::new(),
            pray_search_focused: false,
            pray_places: Vec::new(),
            pray_anim_phase: 0.0,

            quick_actions: QuickActionsSnapshot::default(),
            action_slider_drag: None,
            action_confirm: None,
            action_error: None,
            system_subtab: SystemSubTab::Overview,
            system_snapshot: None,
            system_history: TelemetryHistory::default(),

            update_checking: false,
            update_installing: false,
            update_available: None,
            update_error: None,
            update_pending_exit: false,

            keyboard_watcher: KeyboardWatcher::new(),
            power_watcher: PowerWatcher::new(),
            media_service: None,
            audio_service: None,
            action_service: None,
            sysinfo_service: None,
            lyrics_service: Arc::new(LyricsService::new()),
            stop_flag: Arc::new(AtomicBool::new(false)),
            online_sync: Arc::new((Mutex::new(initial_online_cfg), Condvar::new())),

            hover: HoverTarget::None,
            pressed: HoverTarget::None,
            cursor_dip: (0.0, 0.0),
            window_screen_origin: (0, 0),
            window_scale: 1.0,
            display_dip_width: 1920.0,
            window_w: 644.0,
            window_h: 120.0,
            refresh_angle: 0.0,
            reduce_motion,
            dirty: true,
            store_dirty_at: None,
            last_os_poll: Instant::now(),
            last_gaze_idle_at: Instant::now(),
            last_clock_sec: now_local.second(),
            last_clock_minute: u32::MAX,
            clock_text: String::new(),
            last_focus_sec: u64::MAX,
            last_prayer_check_min: u32::MAX,

            bench,
            bench_variant,
            shots_dir,
            frame_timings: FrameTimings::new(frames_path),
            bench_cycle: 1,
            bench_step: 0,
            bench_next_step_at: None,
            bench_done: false,
            bench_cursor_px: None,
        };

        if !cfg!(test) && app.bench.is_none() && app.shots_dir.is_none() {
            let setup = mochi_winrt::agent_setup::AgentSetup::for_this_user();
            if !app.store.data.settings.copilot_hooks_initialized
                && app.store.data.settings.activities_enabled
                && mochi_winrt::agent_setup::AgentSetup::has_cli()
                && setup.status("copilot") == mochi_winrt::agent_setup::AgentStatus::Off
            {
                let _ = setup.set("copilot", true);
                app.store.data.settings.copilot_hooks_initialized = true;
                app.store.save_now();
            } else if setup.status("copilot") == mochi_winrt::agent_setup::AgentStatus::On {
                setup.upgrade_copilot_if_needed();
            }
            if setup.status("cursor") == mochi_winrt::agent_setup::AgentStatus::On {
                setup.upgrade_cursor_if_needed();
            }
            app.copilot_hooks_on =
                setup.status("copilot") == mochi_winrt::agent_setup::AgentStatus::On;
        }
        app.load_shelf_from_store();
        app.load_clipboard_from_store();
        app.recompute_prayer_schedule();
        app.sync_tab_dock_targets(None);
        app.update_companion();
        app.update_targets(None);
        app.snap_all_springs();
        app.animating = false;
        app.fit_window(true);
        app
    }

    pub fn snap_all_springs(&mut self) {
        self.width.snap();
        self.height.snap();
        self.radius.snap();
        self.expand.snap();
        self.hud.snap();
        self.ambient.snap();
        self.bubble.snap();
        self.drag_anim = if self.drop_hinting { 1.0 } else { 0.0 };
        self.drag_approach = if self.drag_approaching {
            self.drag_approach_target
        } else {
            0.0
        };
        for s in &mut self.tab_slot_w {
            s.snap();
        }
        self.tab_pill_x.snap();
        self.tab_pill_w.snap();
        self.tab_bounce_t = 1.0;
        self.page_slide_t = 1.0;
        self.accent = self.accent_to;
        self.accent_t = 1.0;
        self.hud_bar_fill = self.hud_bar_target;
        self.lyric_scroll_y = self.lyric_scroll_to;
        self.lyric_scroll_t = 1.0;
        if let Some(inc) = self.compact_incoming.take() {
            self.compact_text = inc;
        }
        self.compact_swap_phase = 0.0;
        for (i, anim) in self.lyric_line_anim.iter_mut().enumerate() {
            if i as isize == self.lyric_index {
                *anim = (1.0, 1.04);
            } else {
                *anim = (0.0, 1.0);
            }
        }
        if self.visor_sleeping {
            self.visor_gaze.norm_x = 0.0;
            self.visor_gaze.norm_y = 0.2;
            self.visor_gaze.scale_x = 1.0;
            self.visor_gaze.scale_y = 0.12;
        }
    }
}
