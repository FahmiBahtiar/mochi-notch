mod animations;
mod bench;
mod init;
mod layout;
mod periodic;
#[cfg(test)]
mod tests;
mod types;

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

use chrono::{NaiveDate, NaiveDateTime};

use mochi_winrt::audio::AudioService;
use mochi_winrt::calendar::{CalendarEvent, CalendarInfo};
use mochi_winrt::google::GoogleAuth;
use mochi_winrt::http::open_url;
use mochi_winrt::lyrics::{Lyrics, LyricsService};
use mochi_winrt::media::{MediaService, MediaState};
use mochi_winrt::mochi_prayer::port::PrayerSchedule;
pub use mochi_winrt::mochi_presence::port::{AwayItem, AwayReport};
pub use mochi_winrt::mochi_spring::port::Spring;
use mochi_winrt::mochi_system::actions::{PowerConfirmAction, QuickActionsSnapshot};
use mochi_winrt::mochi_system::telemetry::{SystemSnapshot, SystemSubTab, TelemetryHistory};
use mochi_winrt::notifications::NotificationAccess;
use mochi_winrt::paths::AppStore;
use mochi_winrt::strings::{Language, LiveLanguage};
use mochi_winrt::sysinfo::SystemMonitorService;
use mochi_winrt::system_actions::SystemActionService;
use mochi_winrt::tasks::TaskListInfo;
use mochi_winrt::watchers::{KeyboardWatcher, PowerWatcher};
use mochi_winrt::weather::{WeatherPlace, WeatherReport};

use crate::d2d::D2dFactories;
pub use crate::features::activities::state::{Activity, BubbleItem};
pub use crate::features::clipboard::state::ClipboardItem;
pub use crate::features::companion::state::{CompanionAnimator, GazeState};
pub use crate::features::focus::state::{FocusController, FocusState, focus_notice_to_hud};
pub use crate::features::hud::state::HudQueue;
pub use crate::features::notifications::state::NotificationCenter;
pub use crate::features::shelf::state::{ShelfEntry, UndoState};
use crate::theme::{Color, DecodedFrame};

pub use types::*;

pub struct NotchApp {
    pub store: AppStore,
    pub lang: Language,
    pub live_lang: LiveLanguage,
    pub page: NotchPage,
    pub expanded: bool,
    pub pending_expand: bool,
    pub hover_deadline: Option<Instant>,
    pub hover_from: (i32, i32),
    pub peeking: bool,
    pub animating: bool,
    pub pinned_until: Option<Instant>,
    pub hidden_by_user: bool,
    pub fullscreen_app: bool,
    pub session_locked: bool,
    pub capturable: bool,
    pub keyboard_mode: bool,
    pub previous_foreground: isize,
    pub drop_hinting: bool,
    pub dragging_out: bool,
    pub drag_approaching: bool,
    pub drag_approach: f64,
    pub drag_approach_target: f64,
    pub drag_anim: f64,
    pub drag_phase: f64,
    pub drag_cursor_dip: Option<(f64, f64)>,
    pub drag_file_count: usize,
    pub drag_opened_notch: bool,
    pub drag_prev_page: Option<NotchPage>,
    pub drop_burst_t: f64,
    pub drop_burst_pos: Option<(f64, f64)>,
    pub shelf_flash_t: f64,
    pub shelf_flash_count: usize,
    pub drop_celebrate_count: usize,

    // Springs
    pub width: Spring,
    pub height: Spring,
    pub radius: Spring,
    pub expand: Spring,
    pub hud: Spring,
    pub ambient: Spring,
    pub bubble: Spring,

    // Tab dock & page slide
    pub tab_slot_w: [Spring; TAB_COUNT],
    pub tab_active_widths: [f64; TAB_COUNT],
    pub tab_active_widths_key: Option<(Language, bool)>,
    pub tab_pill_x: Spring,
    pub tab_pill_w: Spring,
    pub tab_hover_anim: [f64; TAB_COUNT],
    pub gear_hover_anim: f64,
    pub tab_bounce_t: f64,
    pub page_slide_dir: f64,
    pub page_slide_t: f64,

    // Compact text swap & marquee
    pub compact_text: String,
    pub compact_incoming: Option<String>,
    pub compact_swap_phase: f64, // 0 = idle, >0..1 = out, 1..2 = in
    pub compact_marquee_offset: f64,
    pub compact_marquee_active: bool,
    pub title_marquee_offset: f64,
    pub title_marquee_active: bool,
    pub title_reveal_at: Option<Instant>,

    // Media & Lyrics
    pub media_state: Option<MediaState>,
    pub next_source: Option<String>,
    pub artwork_id: u64,
    pub artwork_frame: Option<DecodedFrame>,
    pub accent: Color,
    pub accent_from: Color,
    pub accent_to: Color,
    pub accent_t: f64,
    pub equalizer_phase: f64,
    pub equalizer_bars: [f64; 5],
    pub seeking: bool,
    pub seek_fraction: f64,
    pub lyrics: Option<Lyrics>,
    pub lyrics_track: Option<String>,
    pub lyric_index: isize,
    pub lyric_scroll_y: f64,
    pub lyric_scroll_from: f64,
    pub lyric_scroll_to: f64,
    pub lyric_scroll_t: f64,
    pub lyric_line_anim: Vec<(f64, f64)>, // (brightness 0..1, scale 1..1.04)
    pub lyric_line_heights: Vec<(f32, f32)>,
    pub lyric_heights_key: (Option<String>, u32),

    // HUD & News & Ambient
    pub hud_queue: HudQueue,
    pub hud_active: bool,
    pub hud_deadline: Option<Instant>,
    pub hud_width: f64,
    pub hud_bar_fill: f64,
    pub hud_bar_target: f64,
    pub chimed_tags: HashSet<String>,
    pub news_active: bool,
    pub news_deadline: Option<Instant>,
    pub news_report: Option<AwayReport>,
    pub news_flight_t: f64,
    pub overlay_is_news: bool,
    pub ambient_shown: bool,
    pub force_ambient: bool,
    pub visor_gaze: GazeState,
    pub visor_sleeping: bool,
    pub zzz_step: usize,
    pub zzz_accum: f64,

    // Companion animators
    pub music_companion: CompanionAnimator,
    pub news_companion: CompanionAnimator,
    pub hud_companion: CompanionAnimator,
    pub hud_companion_land_at: Option<Instant>,
    pub clock_companion: CompanionAnimator,
    pub idle_companion: CompanionAnimator,
    pub drop_companion: CompanionAnimator,
    pub header_cozmo: CompanionAnimator,

    // Presence
    pub presence_state: u8, // 0 Active, 1 Idle, 2 Asleep
    pub is_away: bool,
    pub last_idle_secs: f64,
    pub away_items: Vec<AwayItem>,
    pub simulated_idle_secs: Option<f64>,

    // Privacy
    pub camera_apps: Vec<String>,
    pub mic_apps: Vec<String>,
    pub mic_muted: bool,

    // Activities & Bubble
    pub activities: Vec<Activity>,
    pub activity_requests: VecDeque<Instant>,
    pub bubble_item: Option<BubbleItem>,
    pub panel_width: f64,
    pub panel_below: bool,
    pub last_jump_id: Option<String>,
    pub last_jump_at: Option<Instant>,
    pub agent_pulse_phase: f64,
    pub agent_prompt_input: String,
    pub agent_prompt_focused: bool,
    pub copilot_hooks_on: bool,

    // Notification Center
    pub notifications: NotificationCenter,
    pub notifications_scroll: f64,
    pub win_notif_access: NotificationAccess,
    pub notif_pulse_t: f64,

    pub clipboard_items: Vec<ClipboardItem>,
    pub clipboard_scroll: f64,
    pub clipboard_selected: usize,
    pub next_clipboard_id: u64,
    pub last_clipboard_seq: u32,
    pub clipboard_copied_id: Option<u64>,
    pub clipboard_copied_until: Option<Instant>,

    // Calendar, Focus, Water, Tasks, Shelf, Weather, Updates
    pub google_auth: Arc<Mutex<GoogleAuth>>,
    pub calendars: Vec<CalendarInfo>,
    pub calendar_events: Vec<CalendarEvent>,
    pub calendar_fetching: bool,
    pub calendar_connecting: bool,
    pub calendar_cancel: Option<Arc<AtomicBool>>,
    pub calendar_error: Option<String>,
    pub calendar_last_fetched: Option<NaiveDateTime>,
    pub upcoming_event: Option<CalendarEvent>,
    pub upcoming_text: Option<String>,
    pub agenda_scroll: f64,
    pub calendar_view_year: i32,
    pub calendar_view_month: u32,
    pub calendar_selected_date: NaiveDate,

    pub focus: FocusController,
    pub focus_was_active: bool,
    pub focus_picker_open: bool,
    pub focus_picker_scroll: f64,

    pub tasks_scroll: f64,
    pub task_input: String,
    pub task_input_focused: bool,
    pub tasks_syncing: bool,
    pub tasks_error: Option<String>,
    pub task_lists: Vec<TaskListInfo>,
    pub tasks_last_synced: Option<NaiveDateTime>,

    pub shelf_items: Vec<ShelfEntry>,
    pub shelf_scroll: f64,
    pub next_image_id: u64,
    pub undo: Option<UndoState>,

    pub weather_report: Option<WeatherReport>,
    pub weather_places: Vec<WeatherPlace>,
    pub weather_searching: bool,
    pub weather_picker_open: bool,
    pub weather_search_input: String,
    pub weather_search_focused: bool,

    pub pray_schedule: Option<PrayerSchedule>,
    pub pray_sent_tags: HashSet<String>,
    pub pray_picker_open: bool,
    pub pray_search_input: String,
    pub pray_search_focused: bool,
    pub pray_places: Vec<WeatherPlace>,

    // Action & System tabs
    pub quick_actions: QuickActionsSnapshot,
    pub action_slider_drag: Option<ActionSlider>,
    pub action_confirm: Option<(PowerConfirmAction, Instant)>,
    pub action_error: Option<(String, Instant)>,
    pub system_subtab: SystemSubTab,
    pub system_snapshot: Option<SystemSnapshot>,
    pub system_history: TelemetryHistory,

    pub update_checking: bool,
    pub update_installing: bool,
    pub update_available: Option<String>,
    pub update_error: Option<String>,
    pub update_pending_exit: bool,

    // Watchers & Services
    pub keyboard_watcher: KeyboardWatcher,
    pub power_watcher: PowerWatcher,
    pub media_service: Option<MediaService>,
    pub audio_service: Option<AudioService>,
    pub action_service: Option<SystemActionService>,
    pub sysinfo_service: Option<SystemMonitorService>,
    pub lyrics_service: Arc<LyricsService>,
    pub stop_flag: Arc<AtomicBool>,
    pub online_sync: Arc<(Mutex<OnlineSyncConfig>, Condvar)>,

    // UI interaction state
    pub hover: HoverTarget,
    pub pressed: HoverTarget,
    pub cursor_dip: (f64, f64),
    pub window_screen_origin: (i32, i32),
    pub window_scale: f64,
    pub display_dip_width: f64,
    pub window_w: f64,
    pub window_h: f64,
    pub refresh_angle: f64,
    pub reduce_motion: bool,
    pub dirty: bool,
    pub store_dirty_at: Option<Instant>,
    pub last_os_poll: Instant,
    pub last_gaze_idle_at: Instant,
    pub last_clock_sec: u32,
    pub last_clock_minute: u32,
    pub clock_text: String,
    pub last_focus_sec: u64,
    pub last_prayer_check_min: u32,

    // Bench & Shots
    pub bench: Option<String>,
    pub bench_variant: Option<String>,
    pub shots_dir: Option<PathBuf>,
    pub frame_timings: FrameTimings,
    pub bench_cycle: i32,
    pub bench_step: usize,
    pub bench_next_step_at: Option<Instant>,
    pub bench_done: bool,
    pub bench_cursor_px: Option<(i32, i32)>,
}

impl NotchApp {
    pub fn is_visible(&self) -> bool {
        !(self.session_locked
            || self.hidden_by_user
            || (self.fullscreen_app && self.store.data.settings.hide_in_fullscreen))
    }

    pub fn privacy_shown(&self) -> bool {
        self.store.data.settings.hud_privacy
            && (!self.camera_apps.is_empty() || !self.mic_apps.is_empty())
    }

    pub fn is_dragging_slider(&self) -> bool {
        self.seeking || self.action_slider_drag.is_some()
    }

    pub fn sync_sysinfo_active(&self) {
        if let Some(ref svc) = self.sysinfo_service {
            svc.set_active(self.expanded && self.page == NotchPage::System && self.is_visible());
        }
    }

    pub fn open_external_url(url: &str) {
        open_url(url);
    }

    pub fn open_local_path(path: &str) {
        mochi_winrt::http::open_local_path(path);
    }

    pub fn current_online_config(&self) -> OnlineSyncConfig {
        let s = &self.store.data.settings;
        OnlineSyncConfig {
            lang: self.lang,
            calendar_ids: s.calendar_ids.clone(),
            tasks_sync_enabled: s.tasks_sync_enabled,
            tasks_list_id: s.tasks_list_id.clone(),
            weather_coords: if s.weather_enabled {
                s.weather_latitude.zip(s.weather_longitude)
            } else {
                None
            },
            update_check_enabled: s.update_check_enabled || s.auto_update_enabled,
        }
    }

    pub fn sync_online_config(&self) {
        let next = self.current_online_config();
        let (lock, cvar) = &*self.online_sync;
        if let Ok(mut cur) = lock.lock()
            && *cur != next
        {
            *cur = next;
            cvar.notify_all();
        }
    }

    pub fn apply_language_setting(&mut self, factories: Option<&D2dFactories>) {
        self.lang = Language::resolve(self.store.data.settings.language.as_deref());
        self.live_lang.set(self.lang);
        self.sync_tab_dock_targets(factories);
        self.recompute_prayer_schedule();
        self.update_clock(factories);
        self.update_targets(factories);
        self.sync_online_config();
    }
}
