use std::sync::atomic::AtomicBool;
use std::sync::{Arc, mpsc};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use mochi_winrt::calendar::{CalendarEvent, CalendarInfo};
use mochi_winrt::error::{GoogleError, UpdateError};
use mochi_winrt::google::GoogleAuth;
use mochi_winrt::paths::AppPaths;
use mochi_winrt::tasks::{RemoteTask, TaskListInfo};
use mochi_winrt::updates::DownloadedUpdate;
use mochi_winrt::weather::{WeatherPlace, WeatherReport};

use crate::async_tasks::{
    spawn_calendar_fetch, spawn_locate_task, spawn_tasks_fetch, spawn_update_check_task,
    spawn_update_install_task, spawn_weather_fetch, spawn_weather_search_task,
};

use super::{SettingsState, WM_GOOGLE_DONE, WM_SETTINGS_ASYNC};

pub(super) enum SettingsAsyncResult {
    UpdatesChecked(Option<String>),
    UpdateInstallDone(Result<DownloadedUpdate, UpdateError>),
    WeatherSearched(Vec<WeatherPlace>),
    WeatherLocated(Option<(f64, f64)>),
    WeatherFetched(Option<WeatherReport>),
    CalendarSynced(Result<(Vec<CalendarInfo>, Vec<CalendarEvent>), GoogleError>),
    TasksSynced(Result<(Vec<TaskListInfo>, String, Vec<RemoteTask>), GoogleError>),
}

pub(super) fn start_google_oauth(
    st: &mut SettingsState,
    wanted: Vec<&'static str>,
    enable_tasks: bool,
) {
    if st.google_cancel.is_some() {
        return;
    }
    let Ok((lang, session_res)) = st.app.try_borrow().map(|app| {
        let lang = app.lang;
        let res = app
            .google_auth
            .lock()
            .map_err(|_| GoogleError::LockPoisoned)
            .and_then(|mut g| g.begin_oauth(&wanted, lang));
        (lang, res)
    }) else {
        return;
    };
    match session_res {
        Ok(session) => {
            let cancel = Arc::new(AtomicBool::new(false));
            let cancel_bg = Arc::clone(&cancel);
            let (tx, rx) = mpsc::sync_channel(1);
            st.google_cancel = Some(cancel);
            st.google_rx = Some(rx);
            st.google_status = Some((lang.strings().google_continue_in_browser.to_string(), false));
            let hwnd_raw = st.hwnd.0 as usize;
            let _ = std::thread::Builder::new()
                .name("mochi-oauth-wait".to_string())
                .spawn(move || {
                    let res = session
                        .wait_and_exchange(cancel_bg, lang)
                        .map(|doc| (doc, wanted, enable_tasks));
                    let _ = tx.send(res);
                    // SAFETY: Notifying Settings window that OAuth finished.
                    unsafe {
                        let _ = PostMessageW(
                            Some(HWND(hwnd_raw as *mut _)),
                            WM_GOOGLE_DONE,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                });
        }
        Err(err) => {
            let dir = AppPaths::data_dir();
            st.google_status = Some((format!("{err} ({})", dir.display()), true));
        }
    }
}

fn post_settings_async(hwnd_raw: usize) {
    // SAFETY: Posting WM_SETTINGS_ASYNC to Settings window from a background worker thread.
    unsafe {
        let _ = PostMessageW(
            Some(HWND(hwnd_raw as *mut _)),
            WM_SETTINGS_ASYNC,
            WPARAM(0),
            LPARAM(0),
        );
    }
}

pub(super) fn spawn_settings_update_check(st: &SettingsState) {
    {
        let Ok(mut app) = st.app.try_borrow_mut() else {
            return;
        };
        if app.update_checking {
            return;
        }
        app.update_checking = true;
        app.update_error = None;
    }
    let tx = st.async_tx.clone();
    let hwnd_raw = st.hwnd.0 as usize;
    spawn_update_check_task(move |tag| {
        let _ = tx.send(SettingsAsyncResult::UpdatesChecked(tag));
        post_settings_async(hwnd_raw);
    });
}

pub(super) fn spawn_settings_update_install(st: &SettingsState) {
    {
        let Ok(mut app) = st.app.try_borrow_mut() else {
            return;
        };
        if app.update_installing {
            return;
        }
        app.update_installing = true;
        app.update_error = None;
    }
    let tx = st.async_tx.clone();
    let hwnd_raw = st.hwnd.0 as usize;
    spawn_update_install_task(move |res| {
        let _ = tx.send(SettingsAsyncResult::UpdateInstallDone(res));
        post_settings_async(hwnd_raw);
    });
}

pub(super) fn spawn_settings_weather_search(st: &SettingsState, query: String) {
    if query.trim().is_empty() {
        return;
    }
    let Ok(lang) = st.app.try_borrow_mut().map(|mut app| {
        app.weather_searching = true;
        app.lang
    }) else {
        return;
    };
    let tx = st.async_tx.clone();
    let hwnd_raw = st.hwnd.0 as usize;
    spawn_weather_search_task(query, lang, move |places| {
        let _ = tx.send(SettingsAsyncResult::WeatherSearched(places));
        post_settings_async(hwnd_raw);
    });
}

pub(super) fn spawn_settings_weather_locate(st: &SettingsState) {
    let tx = st.async_tx.clone();
    let hwnd_raw = st.hwnd.0 as usize;
    spawn_locate_task(move |coords| {
        let _ = tx.send(SettingsAsyncResult::WeatherLocated(coords));
        post_settings_async(hwnd_raw);
    });
}

pub(super) fn spawn_settings_weather_refresh(st: &SettingsState) {
    let Ok((coords, lang)) = st.app.try_borrow().map(|app| {
        (
            app.store
                .data
                .settings
                .weather_latitude
                .zip(app.store.data.settings.weather_longitude),
            app.lang,
        )
    }) else {
        return;
    };
    let Some((lat, lon)) = coords else {
        return;
    };
    let tx = st.async_tx.clone();
    let hwnd_raw = st.hwnd.0 as usize;
    spawn_weather_fetch(lat, lon, lang, move |rep| {
        let _ = tx.send(SettingsAsyncResult::WeatherFetched(rep));
        post_settings_async(hwnd_raw);
    });
}

pub(super) fn spawn_settings_calendar_refresh(st: &SettingsState) {
    let Ok(mut app) = st.app.try_borrow_mut() else {
        return;
    };
    if app.calendar_fetching {
        return;
    }
    let can_fetch = app.google_auth.lock().is_ok_and(|g| {
        g.is_signed_in()
            && g.has_scopes(&[GoogleAuth::CALENDAR_LIST_SCOPE, GoogleAuth::EVENTS_SCOPE])
    });
    if !can_fetch {
        return;
    }
    app.calendar_fetching = true;
    let auth = Arc::clone(&app.google_auth);
    let ids = app.store.data.settings.calendar_ids.clone();
    drop(app);
    let tx = st.async_tx.clone();
    let hwnd_raw = st.hwnd.0 as usize;
    spawn_calendar_fetch(auth, ids, move |res| {
        let _ = tx.send(SettingsAsyncResult::CalendarSynced(res));
        post_settings_async(hwnd_raw);
    });
}

pub(super) fn spawn_settings_tasks_refresh(st: &SettingsState) {
    let Ok(mut app) = st.app.try_borrow_mut() else {
        return;
    };
    if app.tasks_syncing || !app.store.data.settings.tasks_sync_enabled {
        return;
    }
    let can_fetch = app
        .google_auth
        .lock()
        .is_ok_and(|g| g.is_signed_in() && g.has_scopes(&[GoogleAuth::TASKS_SCOPE]));
    if !can_fetch {
        return;
    }
    app.tasks_syncing = true;
    let auth = Arc::clone(&app.google_auth);
    let preferred_lid = app.store.data.settings.tasks_list_id.clone();
    drop(app);
    let tx = st.async_tx.clone();
    let hwnd_raw = st.hwnd.0 as usize;
    spawn_tasks_fetch(auth, preferred_lid, move |res| {
        let _ = tx.send(SettingsAsyncResult::TasksSynced(res));
        post_settings_async(hwnd_raw);
    });
}
