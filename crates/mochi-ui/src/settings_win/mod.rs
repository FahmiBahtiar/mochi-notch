mod actions;
mod async_ops;
mod header;
mod render;
mod sections;
mod widgets;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, EndPaint, InvalidateRect, PAINTSTRUCT, SRCCOPY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyWindow, GWLP_USERDATA, GetClientRect, GetForegroundWindow, GetSystemMetrics,
    GetWindowLongPtrW, HICON, HWND_NOTOPMOST, HWND_TOPMOST, ICON_BIG, ICON_SMALL, IDC_ARROW,
    IsIconic, IsWindow, LoadCursorW, RegisterClassExW, SM_CXSCREEN, SM_CYSCREEN, SW_RESTORE,
    SW_SHOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageW,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_APP, WM_CHAR, WM_CLOSE,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT, WM_SETICON, WM_SIZE, WNDCLASSEXW,
    WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_OVERLAPPEDWINDOW, WS_SYSMENU,
};
use windows_core::PCWSTR;

use mochi_winrt::agent_setup::{AgentSetup, AgentStatus, UserPath};
use mochi_winrt::google::GoogleAuth;
use mochi_winrt::monitors::Monitors;
use mochi_winrt::native::{Autostart, to_wide};
use mochi_winrt::updates::launch_silent_installer;

use crate::d2d::{D2dFactories, D2dSurface};
use crate::render::RectF;
use crate::state::NotchApp;
use crate::window::load_app_icon;

use actions::{SettingAction, handle_setting_action};
use async_ops::{
    SettingsAsyncResult, spawn_settings_calendar_refresh, spawn_settings_tasks_refresh,
    spawn_settings_weather_refresh, spawn_settings_weather_search,
};
use render::draw_settings;

const WM_GOOGLE_DONE: u32 = WM_APP + 10;
const WM_SETTINGS_ASYNC: u32 = WM_APP + 11;

type GoogleOAuthResult =
    Result<(serde_json::Value, Vec<&'static str>, bool), mochi_winrt::error::GoogleError>;

#[derive(Debug, Clone, Default)]
struct CachedGoogleStatus {
    configured: bool,
    signed_in: bool,
    has_cal: bool,
    has_tasks: bool,
    email: String,
}

#[derive(Debug, Clone)]
struct CachedAgentStatus {
    copilot: AgentStatus,
    claude: AgentStatus,
    cursor: AgentStatus,
    codex: AgentStatus,
    antigravity: AgentStatus,
    on_path: bool,
}

impl CachedAgentStatus {
    fn load() -> Self {
        let setup = AgentSetup::for_this_user();
        let cli_dir = AgentSetup::cli_dir();
        Self {
            copilot: setup.status("copilot"),
            claude: setup.status("claude"),
            cursor: setup.status("cursor"),
            codex: setup.status("codex"),
            antigravity: setup.status("antigravity"),
            on_path: AgentSetup::has_cli() && UserPath::contains(&cli_dir),
        }
    }
}

fn load_google_status(app: &NotchApp, reload_client: bool) -> CachedGoogleStatus {
    app.google_auth
        .lock()
        .map(|mut g| {
            let configured = if reload_client {
                g.reload_client()
            } else {
                g.is_configured()
            };
            let signed_in = g.is_signed_in();
            let has_cal = signed_in
                && g.has_scopes(&[GoogleAuth::CALENDAR_LIST_SCOPE, GoogleAuth::EVENTS_SCOPE]);
            let has_tasks = signed_in && g.has_scopes(&[GoogleAuth::TASKS_SCOPE]);
            let email = g
                .credential
                .as_ref()
                .map(|c| c.email.clone())
                .unwrap_or_default();
            CachedGoogleStatus {
                configured,
                signed_in,
                has_cal,
                has_tasks,
                email,
            }
        })
        .unwrap_or_default()
}

struct SettingsState {
    app: Rc<RefCell<NotchApp>>,
    factories: Rc<D2dFactories>,
    surface: D2dSurface,
    hwnd: HWND,
    scroll_y: f32,
    max_scroll: f32,
    view_top: f32,
    view_bottom: f32,
    show_welcome: bool,
    active_section: usize,
    section_ys: Vec<f32>,
    weather_query: String,
    weather_focused: bool,
    hover_action: Option<SettingAction>,
    hits: Vec<(RectF, SettingAction)>,
    google_rx: Option<mpsc::Receiver<GoogleOAuthResult>>,
    google_cancel: Option<Arc<AtomicBool>>,
    google_status: Option<(String, bool)>,
    async_tx: mpsc::SyncSender<SettingsAsyncResult>,
    async_rx: mpsc::Receiver<SettingsAsyncResult>,
    cached_google: CachedGoogleStatus,
    cached_agents: CachedAgentStatus,
    cached_autostart: bool,
    cached_monitor_label: String,
    icon_big: HICON,
    icon_small: HICON,
    on_changed: Rc<dyn Fn()>,
}

thread_local! {
    static SETTINGS_HWND: RefCell<Option<HWND>> = const { RefCell::new(None) };
}

/// # Safety
/// `ptr` must be a live pointer produced by `Rc::into_raw` that has not yet been reclaimed.
unsafe fn clone_settings_rc(ptr: *const RefCell<SettingsState>) -> Rc<RefCell<SettingsState>> {
    // SAFETY: Caller guarantees `ptr` is a valid `Rc` allocation until `WM_NCDESTROY`.
    unsafe {
        Rc::increment_strong_count(ptr);
        Rc::from_raw(ptr)
    }
}

fn bring_settings_to_front(hwnd: HWND) {
    // SAFETY: `hwnd` is a valid Settings window handle owned by this UI thread.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        if GetForegroundWindow() != hwnd {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE,
            );
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_NOTOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE,
            );
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

pub fn open_settings_window(
    app: Rc<RefCell<NotchApp>>,
    factories: Rc<D2dFactories>,
    show_welcome: bool,
    on_changed: Rc<dyn Fn()>,
) {
    if let Some(existing) = SETTINGS_HWND.with(|c| *c.borrow()) {
        // SAFETY: Checking whether cached HWND is still a live window.
        if unsafe { IsWindow(Some(existing)) }.as_bool() {
            bring_settings_to_front(existing);
            return;
        }
        SETTINGS_HWND.with(|c| *c.borrow_mut() = None);
    }

    let class_name = to_wide("MochiSettingsWindow");
    // SAFETY: GetModuleHandleW(None) returns current module handle.
    let hinst = unsafe { GetModuleHandleW(None) }.unwrap_or_default();
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(settings_wnd_proc),
        hInstance: hinst.into(),
        // SAFETY: Loading standard arrow cursor.
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
        lpszClassName: PCWSTR(class_name.as_ptr()),
        ..Default::default()
    };
    // SAFETY: Registering window class once.
    unsafe {
        RegisterClassExW(&wc);
    }

    let Ok((title, init_scale, cached_google, cached_monitor_label)) = app.try_borrow().map(|a| {
        let disp = Monitors::resolve(a.store.data.settings.monitor.as_deref(), a.lang);
        let scale = Monitors::scale_at(disp.x + disp.width / 2, disp.y).max(1.0);
        (
            to_wide(a.lang.strings().settings_title),
            scale,
            load_google_status(&a, true),
            disp.label,
        )
    }) else {
        return;
    };
    // SAFETY: Querying primary screen dimensions for centering.
    let (sw, sh) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let w = ((940.0 * init_scale).round() as i32).min((sw - 40).max(400));
    let h = ((780.0 * init_scale).round() as i32).min((sh - 40).max(400));
    let x = (sw - w) / 2;
    let y = (sh - h) / 2;

    let surface = match D2dSurface::new(&factories, w, h, init_scale) {
        Ok(s) => s,
        Err(_) => return,
    };
    let icon_big = load_app_icon(32);
    let icon_small = load_app_icon(16);
    let (async_tx, async_rx) = mpsc::sync_channel(64);
    let cached_agents = CachedAgentStatus::load();
    let cached_autostart = Autostart::is_enabled();
    let state_rc = Rc::new(RefCell::new(SettingsState {
        app,
        factories,
        surface,
        hwnd: HWND::default(),
        scroll_y: 0.0,
        max_scroll: 0.0,
        view_top: 56.0,
        view_bottom: 780.0,
        show_welcome,
        active_section: 0,
        section_ys: Vec::new(),
        weather_query: String::new(),
        weather_focused: false,
        hover_action: None,
        hits: Vec::new(),
        google_rx: None,
        google_cancel: None,
        google_status: None,
        async_tx,
        async_rx,
        cached_google,
        cached_agents,
        cached_autostart,
        cached_monitor_label,
        icon_big,
        icon_small,
        on_changed,
    }));

    // SAFETY: Creating overlapped settings window without lpCreateParams; GWLP_USERDATA is attached only after creation succeeds.
    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPEDWINDOW | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(hinst.into()),
            None,
        )
    };
    let Ok(hwnd) = hwnd else {
        // SAFETY: Destroying owned icons if window creation failed.
        unsafe {
            if !icon_big.is_invalid() {
                let _ = DestroyIcon(icon_big);
            }
            if !icon_small.is_invalid() {
                let _ = DestroyIcon(icon_small);
            }
        }
        return;
    };
    state_rc.borrow_mut().hwnd = hwnd;
    let ptr: *const RefCell<SettingsState> = Rc::into_raw(state_rc);
    // SAFETY: Storing owning `Rc<RefCell<SettingsState>>` pointer in GWLP_USERDATA; reclaimed in `WM_NCDESTROY`.
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
    }
    SETTINGS_HWND.with(|c| *c.borrow_mut() = Some(hwnd));
    let dark: i32 = 1;
    // SAFETY: Enabling dark title bar and setting Mochi window icons.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        if !icon_big.is_invalid() {
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_BIG as usize)),
                Some(LPARAM(icon_big.0 as isize)),
            );
        }
        if !icon_small.is_invalid() {
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(ICON_SMALL as usize)),
                Some(LPARAM(icon_small.0 as isize)),
            );
        }
    }
    bring_settings_to_front(hwnd);
}

// SAFETY: Standard Win32 window procedure for SettingsWindow.
unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: Retrieving `Rc<RefCell<SettingsState>>` pointer from GWLP_USERDATA.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const RefCell<SettingsState>;
    if ptr.is_null() {
        // SAFETY: Default window proc before GWLP_USERDATA is attached or after WM_NCDESTROY.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    if msg == WM_NCDESTROY {
        // SAFETY: Reclaiming the window's owning `Rc` reference on final teardown.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Rc::from_raw(ptr));
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
    }
    // SAFETY: `ptr` remains valid until `WM_NCDESTROY`.
    let state_rc = unsafe { clone_settings_rc(ptr) };

    match msg {
        WM_SIZE => {
            // SAFETY: Invalidate client area on resize.
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            // SAFETY: `lparam` points to the suggested RECT for the new monitor DPI.
            let suggested = unsafe { &*(lparam.0 as *const RECT) };
            // SAFETY: Resizing and repositioning window to suggested DPI rect.
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            if let Ok(mut st) = state_rc.try_borrow_mut() {
                let label = st.app.try_borrow().ok().map(|a| {
                    Monitors::resolve(a.store.data.settings.monitor.as_deref(), a.lang).label
                });
                if let Some(label) = label {
                    st.cached_monitor_label = label;
                }
            }
            // SAFETY: Requesting repaint on display change.
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            // SAFETY: BeginPaint/EndPaint pair for WM_PAINT.
            let hdc = unsafe { BeginPaint(hwnd, &raw mut ps) };
            let mut rc = RECT::default();
            // SAFETY: Querying client rect and DPI.
            let (cw, ch, scale) = unsafe {
                let _ = GetClientRect(hwnd, &raw mut rc);
                let dpi = GetDpiForWindow(hwnd);
                (
                    (rc.right - rc.left).max(1),
                    (rc.bottom - rc.top).max(1),
                    if dpi > 0 { f64::from(dpi) / 96.0 } else { 1.0 },
                )
            };
            if let Ok(mut st) = state_rc.try_borrow_mut() {
                st.surface.ensure_size(cw, ch, scale);
                if st.surface.begin_draw() {
                    draw_settings(&mut st, cw as f32 / scale as f32, ch as f32 / scale as f32);
                    st.surface.end_draw();
                    // SAFETY: Blitting rendered DIB from `st.surface.mem_dc()` to window DC.
                    unsafe {
                        let _ = BitBlt(hdc, 0, 0, cw, ch, Some(st.surface.mem_dc()), 0, 0, SRCCOPY);
                    }
                }
            }
            // SAFETY: Ending paint.
            unsafe {
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
            if let Ok(mut st) = state_rc.try_borrow_mut() {
                st.scroll_y = (st.scroll_y - delta * 48.0).clamp(0.0, st.max_scroll);
                st.active_section = st
                    .section_ys
                    .iter()
                    .rposition(|&sy| st.scroll_y + 24.0 >= sy)
                    .unwrap_or(0);
            }
            // SAFETY: Requesting repaint.
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            // SAFETY: Querying DPI for window.
            let dpi = unsafe { GetDpiForWindow(hwnd) };
            let scale = if dpi > 0 {
                f32::from(dpi as u16) / 96.0
            } else {
                1.0
            };
            let x = ((lparam.0 & 0xFFFF) as i16) as f32 / scale;
            let y = (((lparam.0 >> 16) & 0xFFFF) as i16) as f32 / scale;
            let changed = if let Ok(mut st) = state_rc.try_borrow_mut() {
                let next_hover = st
                    .hits
                    .iter()
                    .rev()
                    .find(|(r, _)| r.contains(x, y))
                    .map(|(_, a)| a.clone());
                if next_hover != st.hover_action {
                    st.hover_action = next_hover;
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if changed {
                // SAFETY: Requesting repaint.
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            // SAFETY: Querying DPI for window.
            let dpi = unsafe { GetDpiForWindow(hwnd) };
            let scale = if dpi > 0 {
                f32::from(dpi as u16) / 96.0
            } else {
                1.0
            };
            let x = ((lparam.0 & 0xFFFF) as i16) as f32 / scale;
            let y = (((lparam.0 >> 16) & 0xFFFF) as i16) as f32 / scale;
            let mut repaint = false;
            let mut notify_cb: Option<Rc<dyn Fn()>> = None;
            if let Ok(mut st) = state_rc.try_borrow_mut() {
                if let Some((_, act)) = st
                    .hits
                    .iter()
                    .rev()
                    .find(|(r, _)| r.contains(x, y))
                    .cloned()
                {
                    notify_cb = handle_setting_action(&mut st, act);
                    repaint = true;
                } else {
                    st.weather_focused = false;
                }
            }
            if let Some(cb) = notify_cb {
                cb();
            }
            if repaint {
                // SAFETY: Requesting repaint.
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => LRESULT(0),
        WM_CHAR => {
            let mut repaint = false;
            if let Ok(mut st) = state_rc.try_borrow_mut()
                && st.weather_focused
            {
                let ch = char::from_u32((wparam.0 & 0xFFFF) as u32);
                match ch {
                    Some('\x08') => {
                        st.weather_query.pop();
                    }
                    Some('\r') => {
                        let q = st.weather_query.clone();
                        spawn_settings_weather_search(&st, q);
                    }
                    Some(c) if !c.is_control() && st.weather_query.chars().count() < 80 => {
                        st.weather_query.push(c);
                    }
                    _ => {}
                }
                repaint = true;
            }
            if repaint {
                // SAFETY: Requesting repaint.
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == 0x1B {
                // SAFETY: Closing settings window on Escape without holding any borrow.
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            // SAFETY: Destroying settings window without holding any borrow.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_GOOGLE_DONE => {
            let mut notify_cb: Option<Rc<dyn Fn()>> = None;
            if let Ok(mut st) = state_rc.try_borrow_mut() {
                let st = &mut *st;
                st.google_cancel = None;
                if let Some(rx) = st.google_rx.take()
                    && let Ok(res) = rx.try_recv()
                    && let Ok(mut app) = st.app.try_borrow_mut()
                {
                    let lang = app.lang;
                    match res {
                        Ok((doc, wanted, enable_tasks)) => {
                            let ok = app
                                .google_auth
                                .lock()
                                .map_err(|_| mochi_winrt::error::GoogleError::LockPoisoned)
                                .and_then(|mut g| g.finish_oauth(doc, &wanted, lang));
                            match ok {
                                Ok(all_granted) => {
                                    if enable_tasks {
                                        app.store.data.settings.tasks_sync_enabled = true;
                                        app.store.save_now();
                                    }
                                    st.google_status = if all_granted {
                                        None
                                    } else {
                                        Some((
                                            lang.strings().google_some_unchecked.to_string(),
                                            true,
                                        ))
                                    };
                                    st.cached_google = load_google_status(&app, false);
                                    drop(app);
                                    spawn_settings_calendar_refresh(st);
                                    if enable_tasks {
                                        spawn_settings_tasks_refresh(st);
                                    }
                                    notify_cb = Some(Rc::clone(&st.on_changed));
                                }
                                Err(e) => {
                                    st.google_status = Some((e.to_string(), true));
                                }
                            }
                        }
                        Err(e) => {
                            st.google_status = Some((e.to_string(), true));
                        }
                    }
                }
            }
            if let Some(cb) = notify_cb {
                cb();
            }
            // SAFETY: Requesting repaint after Google OAuth completes.
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_SETTINGS_ASYNC => {
            let (notify_cb, close_settings) = if let Ok(st) = state_rc.try_borrow_mut() {
                let mut notify_host = false;
                let mut close_settings = false;
                while let Ok(res) = st.async_rx.try_recv() {
                    match res {
                        SettingsAsyncResult::UpdatesChecked(tag) => {
                            if let Ok(mut app) = st.app.try_borrow_mut() {
                                app.apply_update_tag(tag);
                                app.update_error = None;
                                notify_host = true;
                            }
                        }
                        SettingsAsyncResult::UpdateInstallDone(res) => {
                            if let Ok(mut app) = st.app.try_borrow_mut() {
                                app.update_installing = false;
                                match res {
                                    Ok(downloaded) => {
                                        app.update_error = None;
                                        app.store.save_now();
                                        match launch_silent_installer(&downloaded.installer_path) {
                                            Ok(()) => {
                                                app.update_pending_exit = true;
                                                close_settings = true;
                                                notify_host = true;
                                            }
                                            Err(e) => app.update_error = Some(e.to_string()),
                                        }
                                    }
                                    Err(e) => app.update_error = Some(e.to_string()),
                                }
                            }
                        }
                        SettingsAsyncResult::WeatherSearched(places) => {
                            if let Ok(mut app) = st.app.try_borrow_mut() {
                                app.apply_weather_places(places);
                            }
                        }
                        SettingsAsyncResult::WeatherLocated(coords) => {
                            if let Some((lat, lon)) = coords {
                                if let Ok(mut app) = st.app.try_borrow_mut() {
                                    app.store.data.settings.weather_latitude = Some(lat);
                                    app.store.data.settings.weather_longitude = Some(lon);
                                    app.store.data.settings.weather_place =
                                        Some(format!("{lat:.2}, {lon:.2}"));
                                    app.store.data.settings.weather_enabled = true;
                                    app.store.save_now();
                                }
                                spawn_settings_weather_refresh(&st);
                                notify_host = true;
                            }
                        }
                        SettingsAsyncResult::WeatherFetched(rep) => {
                            if let Ok(mut app) = st.app.try_borrow_mut() {
                                app.apply_weather_report(rep, None);
                                notify_host = true;
                            }
                        }
                        SettingsAsyncResult::CalendarSynced(res) => {
                            if let Ok(mut app) = st.app.try_borrow_mut() {
                                app.calendar_fetching = false;
                                match res {
                                    Ok((cals, evs)) => {
                                        app.calendars = cals;
                                        app.calendar_events = evs;
                                        app.calendar_last_fetched =
                                            Some(chrono::Local::now().naive_local());
                                        app.calendar_error = None;
                                    }
                                    Err(e) => app.calendar_error = Some(e.to_string()),
                                }
                                app.dirty = true;
                                notify_host = true;
                            }
                        }
                        SettingsAsyncResult::TasksSynced(res) => {
                            if let Ok(mut app) = st.app.try_borrow_mut() {
                                app.tasks_syncing = false;
                                match res {
                                    Ok((lists, lid, remote)) => {
                                        app.apply_remote_tasks_snapshot(lists, lid, &remote);
                                    }
                                    Err(e) => app.tasks_error = Some(e.to_string()),
                                }
                                app.dirty = true;
                                notify_host = true;
                            }
                        }
                    }
                }
                (
                    if notify_host {
                        Some(Rc::clone(&st.on_changed))
                    } else {
                        None
                    },
                    close_settings,
                )
            } else {
                (None, false)
            };
            if let Some(cb) = notify_cb {
                cb();
            }
            if close_settings {
                // SAFETY: Closing Settings window without holding any borrow before silent installer replaces binaries.
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return LRESULT(0);
            }
            // SAFETY: Requesting repaint after async settings work completes.
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            if let Ok(mut st) = state_rc.try_borrow_mut() {
                if let Some(ref cancel) = st.google_cancel {
                    cancel.store(true, Ordering::Relaxed);
                }
                // SAFETY: Destroying owned window icons.
                unsafe {
                    if !st.icon_big.is_invalid() {
                        let _ = DestroyIcon(st.icon_big);
                        st.icon_big = HICON::default();
                    }
                    if !st.icon_small.is_invalid() {
                        let _ = DestroyIcon(st.icon_small);
                        st.icon_small = HICON::default();
                    }
                }
            }
            SETTINGS_HWND.with(|c| *c.borrow_mut() = None);
            mochi_winrt::native::trim_working_set();
            LRESULT(0)
        }
        // SAFETY: Forwarding unhandled window messages to the default Win32 window procedure.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
