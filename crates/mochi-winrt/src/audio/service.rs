use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use mochi_system::actions::clamp_volume;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioEndpointVolumeCallback};
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionEvents,
    IAudioSessionManager2, IAudioSessionNotification, IMMDeviceEnumerator, IMMNotificationClient,
    MMDeviceEnumerator, eCapture, eCommunications, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows_core::{GUID, Interface};

use crate::paths::{Glyphs, HudKind, HudMessage};
use crate::raii::ComGuard;
use crate::strings::LiveLanguage;

use super::AudioEvent;
use super::callbacks::{
    DeviceNotifyClient, SessionCreatedNotify, SessionEventsNotify, VolumeCallback,
};
use super::devices::{
    describe_device, device_id, enumerate_render_devices, set_default_audio_endpoint,
    volume_message,
};
use super::processes::process_display_name;

enum AudioCmd {
    RebindRender(bool),
    RebindMicMute,
    ToggleMicMute,
    RefreshMicApps,
    RebindMicDevices,
    SetMasterVolume(f32),
    ToggleMasterMute,
    SetDefaultRenderDevice(String),
    CycleRenderDevice,
    RefreshRenderState,
    Shutdown,
}

pub struct AudioService {
    cmd_tx: std::sync::mpsc::SyncSender<AudioCmd>,
    mic_muted: Arc<AtomicBool>,
    mic_apps: Arc<Mutex<Vec<String>>>,
}

impl AudioService {
    pub fn start(
        lang: impl Into<LiveLanguage>,
        on_event: Arc<dyn Fn(AudioEvent) + Send + Sync>,
    ) -> Self {
        let lang = lang.into();
        let (cmd_tx, cmd_rx) = std::sync::mpsc::sync_channel::<AudioCmd>(128);
        let mic_muted = Arc::new(AtomicBool::new(false));
        let mic_apps = Arc::new(Mutex::new(Vec::new()));

        let tx_bg = cmd_tx.clone();
        let muted_bg = Arc::clone(&mic_muted);
        let apps_bg = Arc::clone(&mic_apps);
        std::thread::Builder::new()
            .name("mochi-audio".to_string())
            .stack_size(256 * 1024)
            .spawn(move || {
                let _com = ComGuard::mta();
                run_audio_loop(lang, tx_bg, cmd_rx, muted_bg, apps_bg, on_event);
            })
            .ok();

        Self {
            cmd_tx,
            mic_muted,
            mic_apps,
        }
    }

    pub fn is_mic_muted(&self) -> bool {
        self.mic_muted.load(Ordering::Relaxed)
    }

    pub fn mic_apps(&self) -> Vec<String> {
        self.mic_apps.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn toggle_mic_mute(&self) {
        let _ = self.cmd_tx.try_send(AudioCmd::ToggleMicMute);
    }

    pub fn refresh_mic_apps(&self) {
        let _ = self.cmd_tx.try_send(AudioCmd::RefreshMicApps);
    }

    pub fn set_master_volume(&self, level: f32) {
        let _ = self
            .cmd_tx
            .try_send(AudioCmd::SetMasterVolume(clamp_volume(level)));
    }

    pub fn toggle_master_mute(&self) {
        let _ = self.cmd_tx.try_send(AudioCmd::ToggleMasterMute);
    }

    pub fn set_default_render_device(&self, id: String) {
        let _ = self.cmd_tx.try_send(AudioCmd::SetDefaultRenderDevice(id));
    }

    pub fn cycle_render_device(&self) {
        let _ = self.cmd_tx.try_send(AudioCmd::CycleRenderDevice);
    }

    pub fn refresh_render_state(&self) {
        let _ = self.cmd_tx.try_send(AudioCmd::RefreshRenderState);
    }
}

impl Drop for AudioService {
    fn drop(&mut self) {
        let _ = self.cmd_tx.try_send(AudioCmd::Shutdown);
    }
}

fn run_audio_loop(
    lang: LiveLanguage,
    cmd_tx: std::sync::mpsc::SyncSender<AudioCmd>,
    cmd_rx: std::sync::mpsc::Receiver<AudioCmd>,
    mic_muted: Arc<AtomicBool>,
    mic_apps: Arc<Mutex<Vec<String>>>,
    on_event: Arc<dyn Fn(AudioEvent) + Send + Sync>,
) {
    // SAFETY: CoCreateInstance creates the standard Windows MMDeviceEnumerator COM object.
    let Ok(enumerator): windows_core::Result<IMMDeviceEnumerator> =
        (unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) })
    else {
        return;
    };

    let tx_dev = cmd_tx.clone();
    let tx_top = cmd_tx.clone();
    let dev_client: IMMNotificationClient = DeviceNotifyClient {
        on_default_changed: Arc::new(move |flow, role| {
            if flow == eRender && role == eMultimedia {
                let _ = tx_dev.try_send(AudioCmd::RebindRender(true));
            } else if flow == eCapture && role == eCommunications {
                let _ = tx_dev.try_send(AudioCmd::RebindMicMute);
            }
        }),
        on_topology_changed: Arc::new(move || {
            let _ = tx_top.try_send(AudioCmd::RebindMicDevices);
            let _ = tx_top.try_send(AudioCmd::RefreshRenderState);
        }),
    }
    .into();
    // SAFETY: `dev_client` is a valid COM object implementing `IMMNotificationClient`.
    let _ = unsafe { enumerator.RegisterEndpointNotificationCallback(&dev_client) };

    let mut render_vol: Option<(IAudioEndpointVolume, IAudioEndpointVolumeCallback)> = None;
    let mut render_id: Option<String> = None;
    let mut mic_vol: Option<(IAudioEndpointVolume, IAudioEndpointVolumeCallback)> = None;
    let mut managers: Vec<(IAudioSessionManager2, IAudioSessionNotification)> = Vec::new();
    let mut tracked_sessions: HashMap<String, (IAudioSessionControl2, IAudioSessionEvents)> =
        HashMap::new();

    let _ = cmd_tx.try_send(AudioCmd::RebindRender(false));
    let _ = cmd_tx.try_send(AudioCmd::RebindMicMute);
    let _ = cmd_tx.try_send(AudioCmd::RebindMicDevices);

    let mut batch: Vec<AudioCmd> = Vec::with_capacity(8);
    'outer: while let Ok(first) = cmd_rx.recv() {
        batch.clear();
        let mut shutdown = false;
        let mut need_rebind_mic_devices = false;
        let mut need_refresh_render = false;
        let mut need_refresh_mic_apps = false;
        let mut latest_vol: Option<f32> = None;

        let mut push_cmd = |c: AudioCmd| -> bool {
            match c {
                AudioCmd::Shutdown => return true,
                AudioCmd::RebindMicDevices => need_rebind_mic_devices = true,
                AudioCmd::RefreshRenderState => need_refresh_render = true,
                AudioCmd::RefreshMicApps => need_refresh_mic_apps = true,
                AudioCmd::SetMasterVolume(v) => latest_vol = Some(v),
                other => batch.push(other),
            }
            false
        };
        if push_cmd(first) {
            shutdown = true;
        }
        while !shutdown {
            match cmd_rx.try_recv() {
                Ok(next) => {
                    if push_cmd(next) {
                        shutdown = true;
                    }
                }
                Err(_) => break,
            }
        }
        if shutdown {
            break;
        }
        if let Some(v) = latest_vol {
            batch.push(AudioCmd::SetMasterVolume(v));
        }
        if need_rebind_mic_devices {
            batch.push(AudioCmd::RebindMicDevices);
        }
        if need_refresh_render {
            batch.push(AudioCmd::RefreshRenderState);
        }
        if need_refresh_mic_apps && !need_rebind_mic_devices {
            batch.push(AudioCmd::RefreshMicApps);
        }

        for cmd in batch.drain(..) {
            match cmd {
                AudioCmd::Shutdown => break 'outer,
                AudioCmd::RebindRender(announce) => {
                    if let Some((v, cb)) = render_vol.take() {
                        // SAFETY: Unregistering previously registered callback.
                        unsafe {
                            let _ = v.UnregisterControlChangeNotify(&cb);
                        }
                    }
                    // SAFETY: Querying default render endpoint.
                    if let Ok(dev) =
                        unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) }
                    {
                        let id = device_id(&dev);
                        // SAFETY: Activating IAudioEndpointVolume on the render device.
                        if let Ok(vol) =
                            unsafe { dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }
                        {
                            // SAFETY: Reading initial master volume and mute state.
                            let init_level =
                                unsafe { vol.GetMasterVolumeLevelScalar() }.unwrap_or(0.5);
                            // SAFETY: Reading initial mute state.
                            let init_muted = unsafe { vol.GetMute() }
                                .map(|b| b.as_bool())
                                .unwrap_or(false);
                            on_event(AudioEvent::RenderVolumeChanged {
                                volume: clamp_volume(init_level),
                                muted: init_muted,
                            });

                            let ev_cb = Arc::clone(&on_event);
                            let lang_cb = lang.clone();
                            let cb: IAudioEndpointVolumeCallback = VolumeCallback {
                                on_notify: Arc::new(move |level, muted| {
                                    ev_cb(AudioEvent::RenderVolumeChanged {
                                        volume: clamp_volume(level),
                                        muted,
                                    });
                                    ev_cb(AudioEvent::Hud(volume_message(
                                        level,
                                        muted,
                                        lang_cb.get(),
                                    )));
                                }),
                            }
                            .into();
                            // SAFETY: Registering callback on `vol`.
                            if unsafe { vol.RegisterControlChangeNotify(&cb) }.is_ok() {
                                render_vol = Some((vol, cb));
                            }
                        }
                        let changed = render_id.is_some() && render_id != id;
                        render_id = id.clone();
                        let (name, headphones) = describe_device(&dev, lang.get());
                        let devices =
                            enumerate_render_devices(&enumerator, id.as_deref(), lang.get());
                        on_event(AudioEvent::RenderDevicesChanged {
                            active_name: name.clone(),
                            active_headphones: headphones,
                            devices,
                        });
                        if announce && changed {
                            let mut msg = HudMessage::new(
                                if headphones {
                                    Glyphs::HEADPHONES
                                } else {
                                    Glyphs::SPEAKERS
                                },
                                name,
                            );
                            msg.kind = HudKind::AudioDevice;
                            on_event(AudioEvent::Hud(msg));
                        }
                    }
                }
                AudioCmd::SetMasterVolume(level) => {
                    let clamped = clamp_volume(level);
                    if let Some((ref vol, _)) = render_vol {
                        // SAFETY: Setting master scalar volume on active render endpoint.
                        unsafe {
                            let _ = vol.SetMasterVolumeLevelScalar(clamped, &GUID::zeroed());
                            if clamped > 0.001 {
                                let _ = vol.SetMute(false, &GUID::zeroed());
                            }
                        }
                    }
                }
                AudioCmd::ToggleMasterMute => {
                    if let Some((ref vol, _)) = render_vol {
                        // SAFETY: Reading and toggling mute state on active render endpoint.
                        unsafe {
                            let cur = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                            let _ = vol.SetMute(!cur, &GUID::zeroed());
                        }
                    }
                }
                AudioCmd::SetDefaultRenderDevice(target_id) => {
                    let _ = set_default_audio_endpoint(&target_id);
                }
                AudioCmd::CycleRenderDevice => {
                    let devices =
                        enumerate_render_devices(&enumerator, render_id.as_deref(), lang.get());
                    if devices.len() > 1 {
                        let cur_idx = devices.iter().position(|d| d.is_default).unwrap_or(0);
                        let next = &devices[(cur_idx + 1) % devices.len()];
                        let _ = set_default_audio_endpoint(&next.id);
                    }
                }
                AudioCmd::RefreshRenderState => {
                    let (active_name, active_headphones) =
                    // SAFETY: Querying default render endpoint.
                    if let Ok(dev) = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) }
                    {
                        render_id = device_id(&dev);
                        if let Ok(vol) =
                            // SAFETY: Activating IAudioEndpointVolume on render device.
                            unsafe { dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }
                        {
                            // SAFETY: Reading master volume and mute state.
                            let level = unsafe { vol.GetMasterVolumeLevelScalar() }.unwrap_or(0.5);
                            // SAFETY: Reading mute state.
                            let muted = unsafe { vol.GetMute() }
                                .map(|b| b.as_bool())
                                .unwrap_or(false);
                            on_event(AudioEvent::RenderVolumeChanged {
                                volume: clamp_volume(level),
                                muted,
                            });
                        }
                        describe_device(&dev, lang.get())
                    } else {
                        (lang.get().strings().hud_audio_output.to_string(), false)
                    };
                    let devices =
                        enumerate_render_devices(&enumerator, render_id.as_deref(), lang.get());
                    on_event(AudioEvent::RenderDevicesChanged {
                        active_name,
                        active_headphones,
                        devices,
                    });
                }
                AudioCmd::RebindMicMute => {
                    if let Some((v, cb)) = mic_vol.take() {
                        // SAFETY: Unregistering previously registered callback.
                        unsafe {
                            let _ = v.UnregisterControlChangeNotify(&cb);
                        }
                    }
                    // SAFETY: Querying default capture communications endpoint.
                    if let Ok(dev) =
                        unsafe { enumerator.GetDefaultAudioEndpoint(eCapture, eCommunications) }
                    {
                        // SAFETY: Activating IAudioEndpointVolume on the capture device.
                        if let Ok(vol) =
                            unsafe { dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }
                        {
                            // SAFETY: Reading current mute state.
                            let muted = unsafe { vol.GetMute() }
                                .map(|b| b.as_bool())
                                .unwrap_or(false);
                            mic_muted.store(muted, Ordering::Relaxed);
                            let muted_ref = Arc::clone(&mic_muted);
                            let ev_cb = Arc::clone(&on_event);
                            let cb: IAudioEndpointVolumeCallback = VolumeCallback {
                                on_notify: Arc::new(move |_level, m| {
                                    let prev = muted_ref.swap(m, Ordering::Relaxed);
                                    if prev != m {
                                        ev_cb(AudioEvent::MicMuteChanged(m));
                                    }
                                }),
                            }
                            .into();
                            // SAFETY: Registering callback on `vol`.
                            if unsafe { vol.RegisterControlChangeNotify(&cb) }.is_ok() {
                                mic_vol = Some((vol, cb));
                            }
                        }
                    } else {
                        mic_muted.store(false, Ordering::Relaxed);
                    }
                }
                AudioCmd::ToggleMicMute => {
                    let target_mute = !mic_muted.load(Ordering::Relaxed);
                    for role in [eCommunications, eConsole] {
                        // SAFETY: Querying capture endpoint for role.
                        if let Ok(dev) =
                            unsafe { enumerator.GetDefaultAudioEndpoint(eCapture, role) }
                            && let Ok(vol) =
                                unsafe { dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }
                        {
                            // SAFETY: Setting mute state with empty event context GUID.
                            unsafe {
                                let _ = vol.SetMute(target_mute, &GUID::zeroed());
                            }
                        }
                    }
                }
                AudioCmd::RebindMicDevices => {
                    for (ctrl, ev) in tracked_sessions.drain().map(|(_, v)| v) {
                        // SAFETY: Unregistering session events.
                        unsafe {
                            let _ = ctrl.UnregisterAudioSessionNotification(&ev);
                        }
                    }
                    for (mgr, notif) in managers.drain(..) {
                        // SAFETY: Unregistering session notification.
                        unsafe {
                            let _ = mgr.UnregisterSessionNotification(&notif);
                        }
                    }
                    // SAFETY: Enumerating active capture endpoints.
                    if let Ok(col) =
                        unsafe { enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE) }
                    {
                        // SAFETY: Reading device count.
                        let count = unsafe { col.GetCount() }.unwrap_or(0);
                        for i in 0..count {
                            // SAFETY: Accessing device `i` and activating `IAudioSessionManager2`.
                            if let Ok(dev) = unsafe { col.Item(i) }
                                && let Ok(mgr) = unsafe {
                                    dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)
                                }
                            {
                                // SAFETY: Enumerating once activates session notifications.
                                let _ = unsafe { mgr.GetSessionEnumerator() };
                                let tx_s = cmd_tx.clone();
                                let notif: IAudioSessionNotification = SessionCreatedNotify {
                                    on_change: Arc::new(move || {
                                        let _ = tx_s.try_send(AudioCmd::RefreshMicApps);
                                    }),
                                }
                                .into();
                                // SAFETY: Registering session notification.
                                if unsafe { mgr.RegisterSessionNotification(&notif) }.is_ok() {
                                    managers.push((mgr, notif));
                                }
                            }
                        }
                    }
                    let _ = cmd_tx.try_send(AudioCmd::RefreshMicApps);
                }
                AudioCmd::RefreshMicApps => {
                    let mut seen = std::collections::HashSet::new();
                    let mut apps = BTreeSet::new();
                    // SAFETY: GetCurrentProcessId has no preconditions.
                    let self_pid = unsafe { GetCurrentProcessId() };

                    for (mgr, _) in &managers {
                        // SAFETY: Enumerating audio sessions on capture manager.
                        let Ok(enum_s) = (unsafe { mgr.GetSessionEnumerator() }) else {
                            continue;
                        };
                        // SAFETY: Reading session count.
                        let count = unsafe { enum_s.GetCount() }.unwrap_or(0);
                        for i in 0..count {
                            // SAFETY: Getting session `i` and casting to `IAudioSessionControl2`.
                            let Ok(ctrl1) = (unsafe { enum_s.GetSession(i) }) else {
                                continue;
                            };
                            let Ok(ctrl2) = ctrl1.cast::<IAudioSessionControl2>() else {
                                continue;
                            };
                            // SAFETY: Reading session instance identifier.
                            let Ok(id_pw) = (unsafe { ctrl2.GetSessionInstanceIdentifier() })
                            else {
                                continue;
                            };
                            // SAFETY: `id_pw` is a COM-allocated PWSTR.
                            let id = unsafe { id_pw.to_string() }.unwrap_or_default();
                            // SAFETY: `id_pw` was allocated by COM task allocator.
                            unsafe { CoTaskMemFree(Some(id_pw.0.cast())) };
                            if id.is_empty() {
                                continue;
                            }
                            seen.insert(id.clone());
                            if !tracked_sessions.contains_key(&id) {
                                let tx_e = cmd_tx.clone();
                                let ev: IAudioSessionEvents = SessionEventsNotify {
                                    on_change: Arc::new(move || {
                                        let _ = tx_e.try_send(AudioCmd::RefreshMicApps);
                                    }),
                                }
                                .into();
                                // SAFETY: Registering session events.
                                if unsafe { ctrl2.RegisterAudioSessionNotification(&ev) }.is_ok() {
                                    tracked_sessions.insert(id.clone(), (ctrl2.clone(), ev));
                                }
                            }
                            // SAFETY: Reading session state and process ID.
                            let state = unsafe { ctrl2.GetState() };
                            // SAFETY: Reading session process ID.
                            let pid = unsafe { ctrl2.GetProcessId() }.unwrap_or(0);
                            if state == Ok(AudioSessionStateActive) && pid != 0 && pid != self_pid {
                                apps.insert(process_display_name(pid));
                            }
                        }
                    }

                    tracked_sessions.retain(|id, (ctrl, ev)| {
                        if seen.contains(id) {
                            true
                        } else {
                            // SAFETY: Unregistering stale session events.
                            unsafe {
                                let _ = ctrl.UnregisterAudioSessionNotification(&*ev);
                            }
                            false
                        }
                    });

                    let next_list: Vec<String> = apps.into_iter().collect();
                    let changed = if let Ok(mut guard) = mic_apps.lock() {
                        if *guard != next_list {
                            *guard = next_list.clone();
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    };
                    if changed {
                        on_event(AudioEvent::MicAppsChanged(next_list));
                    }
                }
            }
        }
    }

    // Unregister COM callbacks on clean shutdown to break channel ref cycles.
    // SAFETY: Unregistering previously registered endpoint notification client.
    unsafe {
        let _ = enumerator.UnregisterEndpointNotificationCallback(&dev_client);
    }
    if let Some((v, cb)) = render_vol.take() {
        // SAFETY: Unregistering render volume callback.
        unsafe {
            let _ = v.UnregisterControlChangeNotify(&cb);
        }
    }
    if let Some((v, cb)) = mic_vol.take() {
        // SAFETY: Unregistering capture volume callback.
        unsafe {
            let _ = v.UnregisterControlChangeNotify(&cb);
        }
    }
    for (ctrl, ev) in tracked_sessions.drain().map(|(_, v)| v) {
        // SAFETY: Unregistering audio session events.
        unsafe {
            let _ = ctrl.UnregisterAudioSessionNotification(&ev);
        }
    }
    for (mgr, notif) in managers.drain(..) {
        // SAFETY: Unregistering session creation notification.
        unsafe {
            let _ = mgr.UnregisterSessionNotification(&notif);
        }
    }
}
