use std::path::PathBuf;
use std::time::{Duration, Instant};

use mochi_winrt::strings::Language;

pub const EAR: f64 = 8.0;
pub const COMPACT_IDLE: (f64, f64) = (120.0, 30.0);
pub const COMPACT_IDLE_WITH_COMPANION: (f64, f64) = (126.0, 30.0);
pub const COMPACT_IDLE_TIMER: (f64, f64) = (160.0, 30.0);
pub const COMPACT_IDLE_WEATHER: (f64, f64) = (180.0, 30.0);
pub const COMPACT_MEDIA: (f64, f64) = (260.0, 32.0);
pub const COMPACT_EVENT: (f64, f64) = (300.0, 32.0);
pub const COMPACT_EVENT_TIMER: (f64, f64) = (380.0, 32.0);
pub const EXPANDED_WIDTH: f64 = 520.0;
pub const EXPANDED_SHORT: (f64, f64) = (EXPANDED_WIDTH, 224.0);
pub const EXPANDED_WIDE: (f64, f64) = (760.0, 224.0);
pub const COMPACT_AMBIENT: (f64, f64) = (120.0, 30.0);
pub const NEWS_WIDTH: f64 = 460.0;
pub const HUD_MIN_WIDTH: f64 = 340.0;
pub const HUD_PADDING: f64 = 22.0;
pub const HUD_HEIGHT: f64 = 36.0;
pub const COMPACT_RADIUS: f64 = 15.0;
pub const EXPANDED_RADIUS: f64 = 30.0;
pub const PEEK_WIDTH: f64 = 8.0;
pub const PEEK_HEIGHT: f64 = 3.0;
pub const PRIVACY_GAP: f64 = 8.0;
pub const BUBBLE_WIDTH: f64 = 54.0;
pub const BUBBLE_HEIGHT: f64 = 32.0;
pub const BUBBLE_GAP: f64 = 6.0;
pub const TAB_INACTIVE_W: f64 = 24.0;
pub const TAB_GAP: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NotchPage {
    Media = 0,
    Agenda = 1,
    Focus = 2,
    Water = 3,
    Pray = 4,
    Tasks = 5,
    Shelf = 6,
    Notifications = 7,
    Clipboard = 8,
    Weather = 9,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramePacing {
    Idle,
    Ambient,
    Transition,
}

#[derive(Debug, Clone)]
pub struct FrameTimings {
    pub path: Option<PathBuf>,
    pub recording: bool,
    pub label: String,
    pub cycle: i32,
    pub frame: i32,
    pub start: Instant,
    pub last: Instant,
    pub moving: bool,
    pub pending: String,
}

impl FrameTimings {
    pub fn new(path: Option<PathBuf>) -> Self {
        let now = Instant::now();
        Self {
            path,
            recording: false,
            label: String::new(),
            cycle: 0,
            frame: 0,
            start: now,
            last: now,
            moving: false,
            pending: String::new(),
        }
    }

    pub fn enabled(&self) -> bool {
        self.path.is_some()
    }

    pub fn begin(&mut self, label: &str, cycle: i32) {
        if self.path.is_none() {
            return;
        }
        self.end();
        self.label = label.to_string();
        self.cycle = cycle;
        self.frame = 0;
        self.moving = false;
        let now = Instant::now();
        self.start = now;
        self.last = now;
        self.recording = true;
    }

    pub fn record_frame(&mut self, work_ms: f64) {
        if !self.recording {
            return;
        }
        let now = Instant::now();
        let interval_ms = now.duration_since(self.last).as_secs_f64() * 1000.0;
        self.last = now;
        self.pending.push_str(&format!(
            "{};{};{};{:.2};{:.2}\r\n",
            self.label, self.cycle, self.frame, interval_ms, work_ms
        ));
        self.frame += 1;
        let elapsed = now.duration_since(self.start);
        if (!self.moving && elapsed >= Duration::from_millis(300))
            || elapsed >= Duration::from_millis(1500)
        {
            self.end();
        }
    }

    pub fn end(&mut self) {
        if !self.recording {
            return;
        }
        self.recording = false;
        if let Some(ref p) = self.path
            && !self.pending.is_empty()
        {
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(p)
            {
                use std::io::Write;
                let _ = f.write_all(self.pending.as_bytes());
            }
            self.pending.clear();
        }
    }

    pub fn note(&mut self, text: &str) {
        self.end();
        if let Some(ref p) = self.path
            && let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(p)
        {
            use std::io::Write;
            let _ = writeln!(f, "#{text}");
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoverTarget {
    None,
    Notch,
    Bubble,
    ActivityPanel,
    Tab(usize),
    SettingsBtn,
    RefreshBtn,
    SwitchPlayerBtn,
    RemovePlayerBtn,
    PrevBtn,
    PlayPauseBtn,
    NextBtn,
    ProgressTrack,
    LyricLine(usize),
    AgendaEmptyBtn,
    AgendaJoin(usize),
    CalendarPrevMonth,
    CalendarNextMonth,
    CalendarToday,
    CalendarDay(i32, u32, u32),
    FocusPrimary,
    FocusSecondary,
    FocusTaskCheck,
    FocusTaskPick,
    FocusPickClose,
    FocusPickRow(usize),
    WaterDrink,
    WaterUndo,
    TaskToggle(usize),
    TaskRemove(usize),
    TaskAddBtn,
    TaskInput,
    ShelfTile(usize),
    ShelfRemove(usize),
    ShelfClear,
    UndoBtn,
    StripGo(usize),
    StripChat(usize),
    StripStop(usize),
    StripDismiss(usize),
    AgentPromptInput,
    AgentPromptSend,
    AgentNewChat,
    HeaderCopilotBtn,
    HeaderNotifBtn,
    NotifItem(usize),
    NotifDismiss(usize),
    NotifMarkAllRead,
    NotifClearAll,
    NotifOpenWinSettings,
    ClipItem(usize),
    ClipPin(usize),
    ClipRemove(usize),
    ClipClear,
    WeatherCityBtn,
    WeatherSearchInput,
    WeatherSearchBtn,
    WeatherLocateBtn,
    WeatherPickPlace(usize),
    WeatherClosePicker,
    PrayCityBtn,
    PrayAlertToggle,
    PrayPreAlertToggle,
    PrayMethodCycle,
    PrayMuteToggle(usize),
    PraySearchInput,
    PraySearchBtn,
    PrayLocateBtn,
    PrayPickPlace(usize),
    PrayClosePicker,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OnlineSyncConfig {
    pub lang: Language,
    pub calendar_ids: Option<Vec<String>>,
    pub tasks_sync_enabled: bool,
    pub tasks_list_id: Option<String>,
    pub weather_coords: Option<(f64, f64)>,
    pub update_check_enabled: bool,
}
