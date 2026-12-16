use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use mochi_system::actions::{QuickActionsSnapshot, ToggleState, clamp_brightness};
use windows::Devices::Radios::RadioKind;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetSuspendState,
    SetThreadExecutionState,
};
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::Wmi::IWbemServices;
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SC_MONITORPOWER, SendNotifyMessageW, WM_SYSCOMMAND,
};

mod brightness;
mod power;
mod radio;
mod theme;

use brightness::{connect_wmi_root, read_brightness, set_brightness_value};
use power::{cycle_active_power_plan, read_power_plan};
use radio::{probe_radios, probe_wifi_connection, set_radio_state};
use theme::{read_dark_mode, set_dark_mode};

#[derive(Debug, Clone)]
pub enum SystemActionEvent {
    Snapshot(QuickActionsSnapshot),
    Error(String),
}

enum ActionWorkerCmd {
    Refresh,
    SetBrightness(u8),
    ToggleWifi,
    ToggleBluetooth,
    ToggleKeepAwake,
    ToggleDarkMode,
    CyclePowerPlan,
    LockScreen,
    DisplayOff,
    Sleep,
}

pub struct SystemActionService {
    cmd_tx: mpsc::SyncSender<ActionWorkerCmd>,
    snapshot: Arc<Mutex<QuickActionsSnapshot>>,
}

impl SystemActionService {
    pub fn start(
        stop: Arc<AtomicBool>,
        on_event: Arc<dyn Fn(SystemActionEvent) + Send + Sync>,
    ) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::sync_channel::<ActionWorkerCmd>(64);
        let snapshot = Arc::new(Mutex::new(QuickActionsSnapshot::default()));
        let snap_bg = Arc::clone(&snapshot);
        let tx_init = cmd_tx.clone();

        std::thread::Builder::new()
            .name("mochi-actions".to_string())
            .stack_size(512 * 1024)
            .spawn(move || {
                // SAFETY: Initializes COM MTA on this dedicated action worker thread.
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                run_action_loop(stop, cmd_rx, snap_bg, on_event);
            })
            .ok();

        let _ = tx_init.try_send(ActionWorkerCmd::Refresh);

        Self { cmd_tx, snapshot }
    }

    pub fn snapshot(&self) -> QuickActionsSnapshot {
        self.snapshot.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn refresh(&self) {
        let _ = self.cmd_tx.try_send(ActionWorkerCmd::Refresh);
    }

    pub fn set_brightness(&self, level: u8) {
        let _ = self
            .cmd_tx
            .try_send(ActionWorkerCmd::SetBrightness(clamp_brightness(level)));
    }

    pub fn toggle_wifi(&self) {
        let _ = self.cmd_tx.try_send(ActionWorkerCmd::ToggleWifi);
    }

    pub fn toggle_bluetooth(&self) {
        let _ = self.cmd_tx.try_send(ActionWorkerCmd::ToggleBluetooth);
    }

    pub fn toggle_keep_awake(&self) {
        let _ = self.cmd_tx.try_send(ActionWorkerCmd::ToggleKeepAwake);
    }

    pub fn toggle_dark_mode(&self) {
        let _ = self.cmd_tx.try_send(ActionWorkerCmd::ToggleDarkMode);
    }

    pub fn cycle_power_plan(&self) {
        let _ = self.cmd_tx.try_send(ActionWorkerCmd::CyclePowerPlan);
    }

    pub fn lock_screen(&self) {
        let _ = self.cmd_tx.try_send(ActionWorkerCmd::LockScreen);
    }

    pub fn display_off(&self) {
        let _ = self.cmd_tx.try_send(ActionWorkerCmd::DisplayOff);
    }

    pub fn sleep(&self) {
        let _ = self.cmd_tx.try_send(ActionWorkerCmd::Sleep);
    }
}

fn run_action_loop(
    stop: Arc<AtomicBool>,
    cmd_rx: mpsc::Receiver<ActionWorkerCmd>,
    snapshot: Arc<Mutex<QuickActionsSnapshot>>,
    on_event: Arc<dyn Fn(SystemActionEvent) + Send + Sync>,
) {
    let mut keep_awake = false;
    let mut wmi_svc = connect_wmi_root();
    let mut state = QuickActionsSnapshot::default();

    while !stop.load(Ordering::Relaxed) {
        let Ok(first) = cmd_rx.recv_timeout(Duration::from_secs(2)) else {
            continue;
        };
        if stop.load(Ordering::Relaxed) {
            break;
        }

        // Coalesce consecutive SetBrightness commands so slider drags stay responsive.
        let mut pending_brightness: Option<u8> = None;
        let mut cmds = Vec::with_capacity(4);
        match first {
            ActionWorkerCmd::SetBrightness(v) => pending_brightness = Some(v),
            other => cmds.push(other),
        }
        while let Ok(next) = cmd_rx.try_recv() {
            match next {
                ActionWorkerCmd::SetBrightness(v) => pending_brightness = Some(v),
                other => cmds.push(other),
            }
        }
        if let Some(v) = pending_brightness {
            cmds.push(ActionWorkerCmd::SetBrightness(v));
        }

        for cmd in cmds {
            match cmd {
                ActionWorkerCmd::Refresh => {
                    if wmi_svc.is_none() {
                        wmi_svc = connect_wmi_root();
                    }
                    probe_all(&mut state, keep_awake, wmi_svc.as_ref());
                }
                ActionWorkerCmd::SetBrightness(level) => {
                    if wmi_svc.is_none() {
                        wmi_svc = connect_wmi_root();
                    }
                    if set_brightness_value(level, wmi_svc.as_ref()) {
                        state.brightness = Some(level);
                    }
                }
                ActionWorkerCmd::ToggleWifi => {
                    let target_on = !state.wifi.is_on();
                    state.wifi = ToggleState::Busy;
                    emit_snapshot(&snapshot, &state, &on_event);
                    match set_radio_state(RadioKind::WiFi, target_on) {
                        Ok(next) => state.wifi = next,
                        Err(e) => {
                            on_event(SystemActionEvent::Error(e.to_string()));
                            probe_radios(&mut state);
                        }
                    }
                    probe_wifi_connection(&mut state);
                }
                ActionWorkerCmd::ToggleBluetooth => {
                    let target_on = !state.bluetooth.is_on();
                    state.bluetooth = ToggleState::Busy;
                    emit_snapshot(&snapshot, &state, &on_event);
                    match set_radio_state(RadioKind::Bluetooth, target_on) {
                        Ok(next) => state.bluetooth = next,
                        Err(e) => {
                            on_event(SystemActionEvent::Error(e.to_string()));
                            probe_radios(&mut state);
                        }
                    }
                }
                ActionWorkerCmd::ToggleKeepAwake => {
                    keep_awake = !keep_awake;
                    apply_keep_awake(keep_awake);
                    state.keep_awake = keep_awake;
                }
                ActionWorkerCmd::ToggleDarkMode => {
                    let next_dark = !state.dark_mode;
                    if set_dark_mode(next_dark) {
                        state.dark_mode = next_dark;
                    }
                }
                ActionWorkerCmd::CyclePowerPlan => {
                    if let Some(next_plan) = cycle_active_power_plan() {
                        state.power_plan = next_plan;
                    }
                }
                ActionWorkerCmd::LockScreen => {
                    // SAFETY: LockWorkStation takes no parameters.
                    unsafe {
                        let _ = LockWorkStation();
                    }
                }
                ActionWorkerCmd::DisplayOff => {
                    // SAFETY: Broadcasts monitor power-off command asynchronously.
                    unsafe {
                        let _ = SendNotifyMessageW(
                            HWND_BROADCAST,
                            WM_SYSCOMMAND,
                            WPARAM(SC_MONITORPOWER as usize),
                            LPARAM(2),
                        );
                    }
                }
                ActionWorkerCmd::Sleep => {
                    // SAFETY: Requests system sleep (S3/Modern Standby) without forcing apps.
                    unsafe {
                        let _ = SetSuspendState(false, false, false);
                    }
                }
            }
        }

        emit_snapshot(&snapshot, &state, &on_event);
    }

    if keep_awake {
        apply_keep_awake(false);
    }
}

fn emit_snapshot(
    shared: &Arc<Mutex<QuickActionsSnapshot>>,
    state: &QuickActionsSnapshot,
    on_event: &Arc<dyn Fn(SystemActionEvent) + Send + Sync>,
) {
    if let Ok(mut guard) = shared.lock() {
        *guard = state.clone();
    }
    on_event(SystemActionEvent::Snapshot(state.clone()));
}

fn probe_all(state: &mut QuickActionsSnapshot, keep_awake: bool, wmi_svc: Option<&IWbemServices>) {
    state.keep_awake = keep_awake;
    state.dark_mode = read_dark_mode();
    let (plan, supported) = read_power_plan();
    state.power_plan = plan;
    state.power_plan_supported = supported;
    probe_radios(state);
    probe_wifi_connection(state);
    let (bright, src) = read_brightness(wmi_svc);
    state.brightness = bright;
    state.brightness_source = src;
}

fn apply_keep_awake(enable: bool) {
    let flags = if enable {
        ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    // SAFETY: SetThreadExecutionState applies to the persistent `mochi-actions` thread.
    unsafe {
        let _ = SetThreadExecutionState(flags);
    }
}
