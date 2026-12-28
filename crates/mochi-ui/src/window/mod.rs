mod click;
mod drop_target;
mod input;
mod present;
mod services;
mod showcase;
mod tray;
mod wnd_proc;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::DataExchange::AddClipboardFormatListener;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{IDropTarget, OleInitialize, OleUninitialize, RegisterDragDrop};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GetMessageW, HICON, IDC_ARROW, IMAGE_ICON,
    LR_DEFAULTCOLOR, LWA_ALPHA, LoadCursorW, LoadImageW, MSG, MWMO_INPUTAVAILABLE,
    MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, PostMessageW, QS_ALLINPUT,
    RegisterClassExW, SW_SHOWNOACTIVATE, SetLayeredWindowAttributes, SetTimer, ShowWindow,
    TranslateMessage, WM_APP, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows_core::PCWSTR;

use mochi_winrt::audio::AudioEvent;
use mochi_winrt::calendar::{CalendarEvent, CalendarInfo};
use mochi_winrt::clipboard::read_clipboard_payload;
use mochi_winrt::lyrics::Lyrics;
use mochi_winrt::mochi_system::telemetry::SystemSnapshot;
use mochi_winrt::monitors::{DisplayInfo, Monitors};
use mochi_winrt::native::{Autostart, logical_cpu_count, process_cpu_time_us, to_wide};
use mochi_winrt::notifications::NotificationEvent;
use mochi_winrt::paths::HudMessage;
use mochi_winrt::pipe::ActivityPipe;
use mochi_winrt::system_actions::SystemActionEvent;
use mochi_winrt::tasks::{RemoteTask, TaskListInfo};
use mochi_winrt::updates::DownloadedUpdate;
use mochi_winrt::watchers::{
    create_single_instance_mutex, is_session_locked, register_session_notifications,
};
use mochi_winrt::weather::{WeatherPlace, WeatherReport};

use crate::d2d::{D2dFactories, D2dSurface};
use crate::render::{HitMap, HitMapOrigin};
use crate::settings_win::open_settings_window;
use crate::state::{FramePacing, NotchApp};

use drop_target::MochiDropTarget;
use present::{render_and_present, sync_click_through, sync_drag_approach};
use services::{drain_bg_events, start_services};
use showcase::run_showcase_shots;
use tray::{add_tray_icon, apply_capture_exclusion, update_hotkeys};
use wnd_proc::{attach_host_userdata, notch_wnd_proc};

pub(super) const WM_TRAY: u32 = WM_APP + 1;
pub(super) const WM_WAKE: u32 = WM_APP + 2;
pub(super) const WM_SYNC_CLICK_THROUGH: u32 = WM_APP + 3;
pub(super) const WM_MOUSELEAVE: u32 = 0x02A3;
pub(super) const TIMER_MAIN: usize = 1;
pub(super) const TIMER_HOVER_WATCH: usize = 2;
pub(super) const HOTKEY_TOGGLE: i32 = 0x5961;
pub(super) const HOTKEY_JUMP: i32 = 0x594A;
pub(super) const HOTKEY_MIC: i32 = 0x594D;

pub(super) const CMD_OPEN: usize = 1001;
pub(super) const CMD_HIDE: usize = 1002;
pub(super) const CMD_SETTINGS: usize = 1003;
pub(super) const CMD_UPDATES: usize = 1004;
pub(super) const CMD_DEMO: usize = 1005;
pub(super) const CMD_QUIT: usize = 1006;
pub(super) const CMD_INSTALL_UPDATE: usize = 1007;

pub struct LaunchOptions {
    pub bench: Option<String>,
    pub bench_variant: Option<String>,
    pub shots_dir: Option<PathBuf>,
    pub frames_path: Option<PathBuf>,
    pub show_page: Option<(String, u64)>,
    pub open_settings: bool,
    pub demo: bool,
    pub ambient: bool,
    pub autostart: bool,
}

pub(super) enum BgEvent {
    MediaChanged,
    Audio(AudioEvent),
    Camera(Vec<String>),
    Hud(HudMessage),
    Network(HudMessage, bool),
    LyricsLoaded(String, Option<Lyrics>),
    ActivityLine(String, mpsc::SyncSender<String>),
    CalendarLoaded(Vec<CalendarInfo>, Vec<CalendarEvent>),
    CalendarError(mochi_winrt::error::GoogleError),
    GoogleAuthDone(Result<serde_json::Value, mochi_winrt::error::GoogleError>),
    TasksLoaded(Vec<TaskListInfo>, String, Vec<RemoteTask>),
    TasksError(mochi_winrt::error::GoogleError),
    WeatherLoaded(Option<WeatherReport>),
    WeatherPlacesLoaded(Vec<WeatherPlace>),
    WeatherLocated(Option<(f64, f64)>),
    PrayPlacesLoaded(Vec<WeatherPlace>),
    PrayLocated(Option<(f64, f64)>),
    UpdateCheckDone {
        tag: Option<String>,
        notify_hud: bool,
    },
    UpdateInstallDone(Result<DownloadedUpdate, mochi_winrt::error::UpdateError>),
    SystemNotification(NotificationEvent),
    SystemAction(SystemActionEvent),
    SystemSnapshot(SystemSnapshot),
    AgentSetupChecked {
        copilot_on: bool,
        initialized_now: bool,
    },
}

pub(super) struct PerfBench {
    pub name: String,
    pub started_at: Instant,
    pub warmup_done: bool,
    pub sample_start_wall: Instant,
    pub sample_start_cpu_us: u64,
    pub renders: u64,
    pub render_work_us: u64,
    pub timer_main: u64,
    pub timer_hover: u64,
    pub wakes: u64,
    pub loop_iters: u64,
    pub finished: bool,
}

impl PerfBench {
    fn new(name: Option<&str>) -> Option<Self> {
        let name = name?;
        if matches!(name, "transitions" | "showcase") {
            return None;
        }
        let now = Instant::now();
        Some(Self {
            name: name.to_string(),
            started_at: now,
            warmup_done: false,
            sample_start_wall: now,
            sample_start_cpu_us: 0,
            renders: 0,
            render_work_us: 0,
            timer_main: 0,
            timer_hover: 0,
            wakes: 0,
            loop_iters: 0,
            finished: false,
        })
    }
}

pub(super) struct WindowHost {
    pub hwnd: HWND,
    pub app: Rc<RefCell<NotchApp>>,
    pub factories: Rc<D2dFactories>,
    pub surface: D2dSurface,
    pub hits: HitMap,
    pub hits_origin: HitMapOrigin,
    pub bg_rx: mpsc::Receiver<BgEvent>,
    pub bg_tx: mpsc::SyncSender<BgEvent>,
    pub tray_icon: HICON,
    pub tray_added: bool,
    pub hotkey_reg: bool,
    pub jump_reg: bool,
    pub mic_reg: bool,
    pub drop_registered: bool,
    pub clipboard_listening: bool,
    pub session_notif_reg: bool,
    pub excluded_capture: Option<bool>,
    pub tracking_mouse: bool,
    pub click_through: bool,
    pub sync_pending: bool,
    pub hover_watch_ms: u32,
    pub main_timer_ms: u32,
    pub last_hover_cursor: Option<(i32, i32)>,
    pub last_hover_btn_down: bool,
    pub last_hover_near: bool,
    pub last_cursor_move_at: Instant,
    pub last_monitor_setting: Option<String>,
    pub rendering: bool,
    pub was_visible: bool,
    pub cached_disp: DisplayInfo,
    pub cached_scale: f64,
    pub last_scale: f64,
    pub last_pos: (i32, i32, i32, i32),
    pub last_lyrics_req: Option<String>,
    pub bench_done_at: Option<Instant>,
    pub perf_bench: Option<PerfBench>,
    pub _pipe: Option<ActivityPipe>,
    pub _watchers: Vec<mochi_winrt::raii::WatcherHandle>,
}

struct OleGuard(bool);

impl Drop for OleGuard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: Matches `OleInitialize` at startup; declared before COM objects so it drops last.
            unsafe {
                OleUninitialize();
            }
        }
    }
}

pub fn run_desktop(opts: LaunchOptions) -> i32 {
    // SAFETY: Setting per-monitor DPI awareness v2 and initializing OLE STA before creating any window.
    let ole_guard = OleGuard(unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        OleInitialize(None).is_ok()
    });

    let _mutex = if opts.shots_dir.is_none() && opts.bench.is_none() {
        match create_single_instance_mutex() {
            Some(m) => Some(m),
            None => return 0,
        }
    } else {
        None
    };

    let Ok(factories) = D2dFactories::new() else {
        return 1;
    };
    let factories = Rc::new(factories);

    let mut app = NotchApp::new(
        opts.bench.clone(),
        opts.bench_variant.clone(),
        opts.shots_dir.clone(),
        opts.frames_path.clone(),
    );

    if opts.bench.as_deref() == Some("showcase")
        && let Some(ref dir) = opts.shots_dir
    {
        run_showcase_shots(&mut app, &factories, dir);
        return 0;
    }

    let disp = Monitors::resolve(app.store.data.settings.monitor.as_deref(), app.lang);
    let scale = Monitors::scale_at(disp.x + disp.width / 2, disp.y);
    app.display_dip_width = f64::from(disp.width) / scale.max(0.5);
    let initial_monitor_setting = app.store.data.settings.monitor.clone();
    let pw = (app.window_w * scale).round() as i32;
    let ph = (app.window_h * scale).round() as i32;

    let (bg_tx, bg_rx) = mpsc::sync_channel::<BgEvent>(256);
    let app_rc = Rc::new(RefCell::new(app));

    let class_name = to_wide("MochiNotchWindow");
    // SAFETY: GetModuleHandleW(None) returns current module handle.
    let hinst = unsafe { GetModuleHandleW(None) }.unwrap_or_default();
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(notch_wnd_proc),
        hInstance: hinst.into(),
        // SAFETY: Loading standard arrow cursor.
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
        lpszClassName: PCWSTR(class_name.as_ptr()),
        ..Default::default()
    };
    // SAFETY: Registering notch window class.
    unsafe {
        RegisterClassExW(&wc);
    }

    let title = to_wide("Mochi");
    let x = disp.x + (disp.width - pw) / 2;
    let y = disp.y;

    let create_notch_hwnd = |extra_ex: windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE| {
        let ex_style = extra_ex | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        // SAFETY: Creating topmost non-activating popup window for the notch overlay.
        unsafe {
            CreateWindowExW(
                ex_style,
                PCWSTR(class_name.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                x,
                y,
                pw,
                ph,
                None,
                None,
                Some(hinst.into()),
                None,
            )
        }
    };

    // Prefer hardware Direct2D (`ID2D1DeviceContext` on D3D11) + DirectComposition
    // (`WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED`) to eliminate CPU rasterization and
    // `UpdateLayeredWindow` staging copies while keeping cross-process `WS_EX_TRANSPARENT`
    // click-through working on Windows 10/11 (without `WS_EX_LAYERED`, Windows ignores
    // `WS_EX_TRANSPARENT` across processes, turning the shadow padding around the notch
    // into an invisible wall). Fall back cleanly to `WS_EX_LAYERED` + software DC if unavailable.
    let (hwnd, surface) = match create_notch_hwnd(WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED) {
        Ok(dcomp_hwnd) => {
            // SAFETY: Setting `LWA_ALPHA = 255` on a `WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED`
            // window keeps per-pixel premultiplied alpha from the DirectComposition swapchain
            // intact while ensuring full visibility across Windows 10 2004+ and Windows 11.
            unsafe {
                let _ = SetLayeredWindowAttributes(dcomp_hwnd, COLORREF(0), 255, LWA_ALPHA);
            }
            match D2dSurface::new_composition(&factories, dcomp_hwnd, pw, ph, scale) {
                Ok(surf) => (dcomp_hwnd, surf),
                Err(_) => {
                    // SAFETY: Releasing DirectComposition window before creating layered fallback window.
                    unsafe {
                        let _ = DestroyWindow(dcomp_hwnd);
                    }
                    let Ok(layered_hwnd) = create_notch_hwnd(WS_EX_LAYERED) else {
                        return 1;
                    };
                    let Ok(surf) = D2dSurface::new(&factories, pw, ph, scale) else {
                        // SAFETY: Destroying window on surface creation failure.
                        unsafe {
                            let _ = DestroyWindow(layered_hwnd);
                        }
                        return 1;
                    };
                    (layered_hwnd, surf)
                }
            }
        }
        Err(_) => {
            let Ok(layered_hwnd) = create_notch_hwnd(WS_EX_LAYERED) else {
                return 1;
            };
            let Ok(surf) = D2dSurface::new(&factories, pw, ph, scale) else {
                // SAFETY: Destroying window on surface creation failure.
                unsafe {
                    let _ = DestroyWindow(layered_hwnd);
                }
                return 1;
            };
            (layered_hwnd, surf)
        }
    };
    mochi_winrt::paths::Log::info("render", surface.backend_label());

    let tray_icon = load_app_icon(32);
    let mut host = WindowHost {
        hwnd,
        app: Rc::clone(&app_rc),
        factories: Rc::clone(&factories),
        surface,
        hits: HitMap::default(),
        hits_origin: HitMapOrigin::default(),
        bg_rx,
        bg_tx,
        tray_icon,
        tray_added: false,
        hotkey_reg: false,
        jump_reg: false,
        mic_reg: false,
        drop_registered: false,
        clipboard_listening: false,
        session_notif_reg: false,
        excluded_capture: None,
        tracking_mouse: false,
        click_through: false,
        sync_pending: false,
        hover_watch_ms: 0,
        main_timer_ms: 250,
        last_hover_cursor: None,
        last_hover_btn_down: false,
        last_hover_near: false,
        last_cursor_move_at: Instant::now()
            .checked_sub(Duration::from_secs(10))
            .unwrap_or_else(Instant::now),
        last_monitor_setting: initial_monitor_setting,
        rendering: false,
        was_visible: true,
        cached_disp: disp,
        cached_scale: scale,
        last_scale: scale,
        last_pos: (x, y, pw, ph),
        last_lyrics_req: None,
        bench_done_at: None,
        perf_bench: PerfBench::new(opts.bench.as_deref()),
        _pipe: None,
        _watchers: Vec::new(),
    };

    // Start background services unless running isolated bench
    if opts.bench.is_none() {
        start_services(&mut host);
    } else if let Ok(mut a) = host.app.try_borrow_mut() {
        a.start_bench(Some(&host.factories));
    }

    if let Some((ref page, secs)) = opts.show_page
        && let Ok(mut a) = host.app.try_borrow_mut()
    {
        a.show_page(page, secs, Some(&host.factories));
    }
    if opts.autostart {
        Autostart::upgrade();
    }
    if opts.demo
        && let Ok(mut a) = host.app.try_borrow_mut()
    {
        a.set_expanded(false, Some(&host.factories));
        a.simulated_idle_secs = Some(180.0);
        a.presence_state = 1;
        a.update_companion();
        a.update_targets(Some(&host.factories));
    }
    if opts.ambient
        && let Ok(mut a) = host.app.try_borrow_mut()
    {
        a.force_ambient = true;
        a.ambient_shown = true;
        a.presence_state = 1;
        a.update_companion();
        a.update_targets(Some(&host.factories));
    }
    let is_new_store = host.app.try_borrow().is_ok_and(|a| a.store.is_new);
    if opts.open_settings
        || (is_new_store
            && opts.bench.is_none()
            && opts.show_page.is_none()
            && !opts.demo
            && !opts.ambient)
    {
        let app_c = Rc::clone(&host.app);
        let fac_c = Rc::clone(&host.factories);
        let hwnd_raw = hwnd.0 as usize;
        open_settings_window(
            app_c,
            fac_c,
            is_new_store,
            Rc::new(move || {
                // SAFETY: Posting wake message to notch window.
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(hwnd_raw as *mut _)),
                        WM_WAKE,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }),
        );
    }

    update_hotkeys(&mut host);
    apply_capture_exclusion(&mut host);
    if opts.bench.is_none() {
        add_tray_icon(&mut host);
    }

    let host_rc = Rc::new(RefCell::new(host));
    attach_host_userdata(hwnd, &host_rc);
    // SAFETY: Registering OLE drop target, clipboard listener, session notifications, and starting 250ms timer.
    unsafe {
        if let Ok(mut host_ref) = host_rc.try_borrow_mut() {
            if ole_guard.0 {
                let drop_target: IDropTarget = MochiDropTarget { hwnd }.into();
                if RegisterDragDrop(hwnd, &drop_target).is_ok() {
                    host_ref.drop_registered = true;
                }
            }
            if AddClipboardFormatListener(hwnd).is_ok() {
                host_ref.clipboard_listening = true;
            }
            if opts.bench.is_none() && opts.shots_dir.is_none() {
                host_ref.session_notif_reg = register_session_notifications(hwnd);
                if let Ok(mut app) = host_ref.app.try_borrow_mut() {
                    app.session_locked = is_session_locked();
                }
            }
        }
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetTimer(Some(hwnd), TIMER_MAIN, 250, None);
    }
    if opts.bench.is_none()
        && opts.shots_dir.is_none()
        && let Some((seq, payload)) = read_clipboard_payload()
        && let Ok(host_ref) = host_rc.try_borrow()
        && let Ok(mut app) = host_ref.app.try_borrow_mut()
    {
        app.capture_clipboard_payload(seq, payload, Some(&host_ref.factories));
    }
    if let Ok(mut host_ref) = host_rc.try_borrow_mut() {
        update_hotkeys(&mut host_ref);
        render_and_present(&mut host_ref);
        sync_click_through(&mut host_ref);
    }

    // Main message + adaptive vsync/ambient loop
    let mut msg = MSG::default();
    let mut last_frame = Instant::now();
    let mut fast_dwm_count: u32 = 0;
    loop {
        let (pacing, recording_bench, ambient_ms) = host_rc
            .try_borrow()
            .ok()
            .and_then(|host| {
                host.app.try_borrow().ok().map(|app| {
                    (
                        app.frame_pacing(),
                        app.frame_timings.recording,
                        app.ambient_interval_ms(),
                    )
                })
            })
            .unwrap_or((FramePacing::Idle, false, 42));

        match pacing {
            FramePacing::Transition => {
                // SAFETY: Draining all queued Win32 messages without blocking.
                while unsafe { PeekMessageW(&raw mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                    if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_QUIT {
                        drop(host_rc);
                        drop(factories);
                        drop(ole_guard);
                        return msg.wParam.0 as i32;
                    }
                    // SAFETY: Standard Win32 message dispatch.
                    unsafe {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                // Lock cleanly to DWM vblank without halving 100-120 Hz monitors;
                // cap ultra-high-Hz displays (240 Hz+) around ~120 Hz.
                let dwm_start = Instant::now();
                // SAFETY: DwmFlush waits for next DWM composition vblank.
                let dwm_ok = unsafe { DwmFlush() }.is_ok();
                if !dwm_ok {
                    fast_dwm_count = 0;
                    std::thread::sleep(Duration::from_millis(16));
                } else if dwm_start.elapsed() < Duration::from_millis(2) {
                    fast_dwm_count = fast_dwm_count.saturating_add(1);
                    if fast_dwm_count >= 3 {
                        std::thread::sleep(Duration::from_millis(16));
                    }
                } else {
                    fast_dwm_count = 0;
                }
                if !recording_bench && last_frame.elapsed() < Duration::from_millis(7) {
                    continue;
                }
            }
            FramePacing::Ambient => {
                fast_dwm_count = 0;
                // SAFETY: Draining all queued Win32 messages without blocking.
                while unsafe { PeekMessageW(&raw mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                    if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_QUIT {
                        drop(host_rc);
                        drop(factories);
                        drop(ole_guard);
                        return msg.wParam.0 as i32;
                    }
                    // SAFETY: Standard Win32 message dispatch.
                    unsafe {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                let ambient_interval = Duration::from_millis(ambient_ms);
                let elapsed = last_frame.elapsed();
                if elapsed < ambient_interval {
                    let wait_ms = (ambient_interval - elapsed)
                        .as_millis()
                        .clamp(1, u128::from(ambient_ms)) as u32;
                    // SAFETY: Kernel wait for either Win32 input/messages or the ambient frame deadline.
                    unsafe {
                        let _ = MsgWaitForMultipleObjectsEx(
                            None,
                            wait_ms,
                            QS_ALLINPUT,
                            MWMO_INPUTAVAILABLE,
                        );
                    }
                    if last_frame.elapsed() < ambient_interval {
                        continue;
                    }
                }
            }
            FramePacing::Idle => {
                fast_dwm_count = 0;
                // SAFETY: Blocking wait when idle (0% CPU).
                let ret = unsafe { GetMessageW(&raw mut msg, None, 0, 0) };
                if ret.0 <= 0 {
                    drop(host_rc);
                    drop(factories);
                    drop(ole_guard);
                    return msg.wParam.0 as i32;
                }
                // SAFETY: Standard Win32 message dispatch.
                unsafe {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                last_frame = Instant::now();
                let close_hwnd = if let Ok(mut host_ref) = host_rc.try_borrow_mut() {
                    if let Some(ref mut pb) = host_ref.perf_bench {
                        pb.loop_iters += 1;
                    }
                    let mut should_exit = drain_bg_events(&mut host_ref);
                    let dirty = host_ref.app.try_borrow().is_ok_and(|a| a.dirty);
                    if dirty {
                        render_and_present(&mut host_ref);
                    }
                    should_exit |= tick_perf_bench(&mut host_ref);
                    if should_exit {
                        Some(host_ref.hwnd)
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(hwnd_close) = close_hwnd {
                    // SAFETY: Closing window without holding any borrow.
                    unsafe {
                        let _ = DestroyWindow(hwnd_close);
                    }
                }
                continue;
            }
        }

        let now = Instant::now();
        let dt = now.duration_since(last_frame).as_secs_f64();
        last_frame = now;

        let close_hwnd = if let Ok(mut host_ref) = host_rc.try_borrow_mut() {
            if let Some(ref mut pb) = host_ref.perf_bench {
                pb.loop_iters += 1;
            }
            let mut should_exit = drain_bg_events(&mut host_ref);
            sync_drag_approach(&mut host_ref);
            if let Ok(mut app) = host_ref.app.try_borrow_mut() {
                app.poll_periodic(Some(&host_ref.factories));
            }
            let work_start = Instant::now();
            let should_render = if let Ok(mut app) = host_ref.app.try_borrow_mut() {
                app.step_animations(dt);
                app.dirty || app.frame_timings.recording
            } else {
                false
            };
            if should_render {
                render_and_present(&mut host_ref);
            }
            let work_ms = work_start.elapsed().as_secs_f64() * 1000.0;
            let done = if let Ok(mut app) = host_ref.app.try_borrow_mut() {
                app.frame_timings.record_frame(work_ms);
                app.bench_done
            } else {
                false
            };
            should_exit |= tick_perf_bench(&mut host_ref);
            if done {
                let exit_now = match host_ref.bench_done_at {
                    Some(t) => t.elapsed() >= Duration::from_secs(2),
                    None => {
                        host_ref.bench_done_at = Some(Instant::now());
                        false
                    }
                };
                should_exit |= exit_now;
            }
            if should_exit {
                Some(host_ref.hwnd)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(hwnd_close) = close_hwnd {
            // SAFETY: Closing window after bench/update completion without holding any borrow.
            unsafe {
                let _ = DestroyWindow(hwnd_close);
            }
        }
    }
}

fn tick_perf_bench(host: &mut WindowHost) -> bool {
    let Some(ref mut pb) = host.perf_bench else {
        return false;
    };
    if pb.finished {
        return false;
    }
    if !pb.warmup_done {
        if pb.started_at.elapsed() >= Duration::from_secs(1) {
            pb.warmup_done = true;
            pb.sample_start_wall = Instant::now();
            pb.sample_start_cpu_us = process_cpu_time_us().map_or(0, |(k, u)| k + u);
            pb.renders = 0;
            pb.render_work_us = 0;
            pb.timer_main = 0;
            pb.timer_hover = 0;
            pb.wakes = 0;
            pb.loop_iters = 0;
        }
        return false;
    }
    let elapsed = pb.sample_start_wall.elapsed();
    if elapsed < Duration::from_secs(4) {
        return false;
    }
    pb.finished = true;
    let end_cpu_us = process_cpu_time_us().map_or(0, |(k, u)| k + u);
    let cpu_us = end_cpu_us.saturating_sub(pb.sample_start_cpu_us);
    let wall_ms = elapsed.as_secs_f64() * 1000.0;
    let cpu_ms = cpu_us as f64 / 1000.0;
    let render_ms = pb.render_work_us as f64 / 1000.0;
    let avg_render_ms = if pb.renders > 0 {
        render_ms / pb.renders as f64
    } else {
        0.0
    };
    let cores = logical_cpu_count().max(1);
    let cpu_pct = (cpu_ms / (wall_ms * cores as f64)) * 100.0;
    let core_pct = (cpu_ms / wall_ms) * 100.0;
    let rps = pb.renders as f64 / (wall_ms / 1000.0);
    let summary = format!(
        "bench={} wall_ms={:.1} cpu_ms={:.2} render_ms={:.2} avg_render_ms={:.2} cpu_pct={:.3}% core_pct={:.2}% cores={} renders={} rps={:.1} timer_main={} timer_hover={} wakes={} loop_iters={}",
        pb.name,
        wall_ms,
        cpu_ms,
        render_ms,
        avg_render_ms,
        cpu_pct,
        core_pct,
        cores,
        pb.renders,
        rps,
        pb.timer_main,
        pb.timer_hover,
        pb.wakes,
        pb.loop_iters
    );
    mochi_winrt::paths::Log::info("bench", &summary);
    if let Ok(mut app) = host.app.try_borrow_mut() {
        app.frame_timings.note(&summary);
    }
    true
}

/// Loads Mochi's application icon from the executable's embedded PE `.rsrc` resource (ID 1).
pub(crate) fn load_app_icon(target_size: i32) -> HICON {
    // SAFETY: Loading icon resource ID 1 from the current executable module (`mochi_icon.res`).
    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else {
            return HICON::default();
        };
        LoadImageW(
            Some(hinst.into()),
            PCWSTR(std::ptr::without_provenance(1)),
            IMAGE_ICON,
            target_size,
            target_size,
            LR_DEFAULTCOLOR,
        )
        .map(|h| HICON(h.0))
        .unwrap_or_default()
    }
}

#[cfg(test)]
pub(crate) fn load_ico_from_bytes(ico: &[u8], target_size: u32) -> HICON {
    use windows::Win32::UI::WindowsAndMessaging::CreateIconFromResourceEx;
    if ico.len() < 22 {
        return HICON::default();
    }
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    if count == 0 || ico.len() < 6 + count * 16 {
        return HICON::default();
    }
    let mut best_idx = 0usize;
    let mut best_diff = u32::MAX;
    for i in 0..count {
        let entry = 6 + i * 16;
        let w = match ico[entry] {
            0 => 256,
            v => u32::from(v),
        };
        let diff = w.abs_diff(target_size);
        if diff < best_diff {
            best_diff = diff;
            best_idx = i;
        }
    }
    let entry = 6 + best_idx * 16;
    let size = u32::from_le_bytes([
        ico[entry + 8],
        ico[entry + 9],
        ico[entry + 10],
        ico[entry + 11],
    ]) as usize;
    let offset = u32::from_le_bytes([
        ico[entry + 12],
        ico[entry + 13],
        ico[entry + 14],
        ico[entry + 15],
    ]) as usize;
    if offset + size > ico.len() {
        return HICON::default();
    }
    let dim = target_size as i32;
    // SAFETY: Creating icon from embedded ICO resource bytes.
    unsafe {
        CreateIconFromResourceEx(
            &ico[offset..offset + size],
            true,
            0x0003_0000,
            dim,
            dim,
            LR_DEFAULTCOLOR,
        )
        .unwrap_or_default()
    }
}
