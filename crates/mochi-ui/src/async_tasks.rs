use std::sync::{Arc, Mutex};

use mochi_winrt::calendar::{CalendarEvent, CalendarInfo, fetch_calendars_and_events};
use mochi_winrt::error::{GoogleError, UpdateError};
use mochi_winrt::google::GoogleAuth;
use mochi_winrt::location::locate_once;
use mochi_winrt::strings::Language;
use mochi_winrt::tasks::{RemoteTask, TaskListInfo, fetch_google_task_lists, fetch_google_tasks};
use mochi_winrt::updates::{
    DownloadedUpdate, download_and_verify_update, fetch_latest_release_tag,
};
use mochi_winrt::weather::{WeatherPlace, WeatherReport, fetch_weather, search_weather_places};

pub(crate) fn spawn_calendar_fetch<F>(
    auth: Arc<Mutex<GoogleAuth>>,
    ids: Option<Vec<String>>,
    on_done: F,
) where
    F: FnOnce(Result<(Vec<CalendarInfo>, Vec<CalendarEvent>), GoogleError>) + Send + 'static,
{
    let _ = std::thread::Builder::new()
        .name("mochi-fetch-calendar".to_string())
        .spawn(move || {
            let res = fetch_calendars_and_events(&auth, ids.as_deref());
            on_done(res);
        });
}

pub(crate) fn spawn_tasks_fetch<F>(
    auth: Arc<Mutex<GoogleAuth>>,
    preferred_lid: Option<String>,
    on_done: F,
) where
    F: FnOnce(Result<(Vec<TaskListInfo>, String, Vec<RemoteTask>), GoogleError>) + Send + 'static,
{
    let _ = std::thread::Builder::new()
        .name("mochi-fetch-tasks".to_string())
        .spawn(move || {
            let res = match fetch_google_task_lists(&auth) {
                Ok(lists) => {
                    let lid = preferred_lid.or_else(|| lists.first().map(|l| l.id.clone()));
                    if let Some(lid) = lid {
                        fetch_google_tasks(&auth, &lid).map(|remote| (lists, lid, remote))
                    } else {
                        Err(GoogleError::Message("No task list".to_string()))
                    }
                }
                Err(e) => Err(e),
            };
            on_done(res);
        });
}

pub(crate) fn spawn_weather_fetch<F>(lat: f64, lon: f64, lang: Language, on_done: F)
where
    F: FnOnce(Option<WeatherReport>) + Send + 'static,
{
    let _ = std::thread::Builder::new()
        .name("mochi-fetch-weather".to_string())
        .spawn(move || {
            let rep = fetch_weather(lat, lon, lang);
            on_done(rep);
        });
}

pub(crate) fn spawn_weather_search_task<F>(query: String, lang: Language, on_done: F)
where
    F: FnOnce(Vec<WeatherPlace>) + Send + 'static,
{
    let _ = std::thread::Builder::new()
        .name("mochi-search-weather".to_string())
        .spawn(move || {
            let places = search_weather_places(&query, lang);
            on_done(places);
        });
}

pub(crate) fn spawn_locate_task<F>(on_done: F)
where
    F: FnOnce(Option<(f64, f64)>) + Send + 'static,
{
    let _ = std::thread::Builder::new()
        .name("mochi-locate".to_string())
        .spawn(move || {
            let coords = locate_once();
            on_done(coords);
        });
}

pub(crate) fn spawn_update_check_task<F>(on_done: F)
where
    F: FnOnce(Option<String>) + Send + 'static,
{
    let _ = std::thread::Builder::new()
        .name("mochi-check-updates".to_string())
        .spawn(move || {
            let tag = fetch_latest_release_tag();
            on_done(tag);
        });
}

pub(crate) fn spawn_update_install_task<F>(on_done: F)
where
    F: FnOnce(Result<DownloadedUpdate, UpdateError>) + Send + 'static,
{
    let _ = std::thread::Builder::new()
        .name("mochi-install-update".to_string())
        .spawn(move || {
            let res = download_and_verify_update(env!("CARGO_PKG_VERSION"));
            on_done(res);
        });
}
