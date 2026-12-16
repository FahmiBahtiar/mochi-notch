use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use mochi_system::actions::{
    BrightnessSource, PowerPlan, QuickActionsSnapshot, ToggleState, clamp_brightness,
};
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, PHYSICAL_MONITOR, SetMonitorBrightness,
};
use windows::Win32::Foundation::{HANDLE, HLOCAL, LPARAM, LocalFree, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
use windows::Win32::NetworkManagement::WiFi::{
    WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO_LIST, WlanCloseHandle, WlanEnumInterfaces,
    WlanFreeMemory, WlanOpenHandle, WlanQueryInterface, wlan_interface_state_connected,
    wlan_intf_opcode_current_connection,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    CoSetProxyBlanket, EOLE_AUTHENTICATION_CAPABILITIES, RPC_C_AUTHN_LEVEL_CALL,
    RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Power::{
    ACCESS_SCHEME, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, PowerEnumerate,
    PowerGetActiveScheme, PowerSetActiveScheme, SetSuspendState, SetThreadExecutionState,
};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD, RegCloseKey, RegCreateKeyExW, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::Variant::{
    VARIANT, VARIANT_0_0, VARIANT_0_0_0, VT_I4, VT_UI1, VariantClear,
};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE, WbemLocator,
};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SC_MONITORPOWER, SMTO_ABORTIFHUNG, SendMessageTimeoutW, SendNotifyMessageW,
    WM_SETTINGCHANGE, WM_SYSCOMMAND,
};
use windows_core::{BOOL, BSTR, GUID, PCWSTR};

use crate::native::to_wide;

const GUID_POWER_SAVER: GUID = GUID::from_u128(0xa1841308_3541_4fab_bc81_f71556f20b4a);
const GUID_BALANCED: GUID = GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e);
const GUID_HIGH_PERF: GUID = GUID::from_u128(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c);

const PERSONALIZE_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";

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
                            on_event(SystemActionEvent::Error(e));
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
                            on_event(SystemActionEvent::Error(e));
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

fn probe_radios(state: &mut QuickActionsSnapshot) {
    let Ok(op) = Radio::GetRadiosAsync() else {
        state.wifi = ToggleState::Unavailable;
        state.bluetooth = ToggleState::Unavailable;
        return;
    };
    let Ok(radios) = op.join() else {
        state.wifi = ToggleState::Unavailable;
        state.bluetooth = ToggleState::Unavailable;
        return;
    };
    let mut wifi = ToggleState::Unavailable;
    let mut bt = ToggleState::Unavailable;
    let count = radios.Size().unwrap_or(0);
    for i in 0..count {
        let Ok(radio) = radios.GetAt(i) else {
            continue;
        };
        let Ok(kind) = radio.Kind() else {
            continue;
        };
        let st = match radio.State() {
            Ok(RadioState::On) => ToggleState::On,
            Ok(RadioState::Off) => ToggleState::Off,
            _ => ToggleState::Unavailable,
        };
        if kind == RadioKind::WiFi {
            wifi = st;
        } else if kind == RadioKind::Bluetooth {
            bt = st;
        }
    }
    state.wifi = wifi;
    state.bluetooth = bt;
}

fn set_radio_state(kind: RadioKind, enable: bool) -> Result<ToggleState, String> {
    let access = Radio::RequestAccessAsync()
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|e| e.to_string())?;
    if access != RadioAccessStatus::Allowed {
        return Err("Radio access denied by Windows privacy settings".to_string());
    }
    let radios = Radio::GetRadiosAsync()
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|e| e.to_string())?;
    let count = radios.Size().unwrap_or(0);
    let target = if enable {
        RadioState::On
    } else {
        RadioState::Off
    };
    let mut found = false;
    for i in 0..count {
        let Ok(radio) = radios.GetAt(i) else {
            continue;
        };
        if radio.Kind().ok() == Some(kind) {
            found = true;
            let status = radio
                .SetStateAsync(target)
                .map_err(|e| e.to_string())?
                .join()
                .map_err(|e| e.to_string())?;
            if status != RadioAccessStatus::Allowed {
                return Err("Radio state change denied".to_string());
            }
        }
    }
    if !found {
        return Ok(ToggleState::Unavailable);
    }
    Ok(if enable {
        ToggleState::On
    } else {
        ToggleState::Off
    })
}

fn probe_wifi_connection(state: &mut QuickActionsSnapshot) {
    state.wifi_ssid = None;
    state.wifi_signal_pct = None;
    if !state.wifi.is_on() {
        return;
    }
    let mut neg_ver = 0u32;
    let mut handle = HANDLE::default();
    // SAFETY: Opening WLAN client handle; closed before returning.
    if unsafe { WlanOpenHandle(2, None, &raw mut neg_ver, &raw mut handle) } != 0 {
        return;
    }
    let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
    // SAFETY: `handle` is valid and `list_ptr` is freed with `WlanFreeMemory`.
    if unsafe { WlanEnumInterfaces(handle, None, &raw mut list_ptr) } == 0 && !list_ptr.is_null() {
        // SAFETY: `list_ptr` points to a valid `WLAN_INTERFACE_INFO_LIST`.
        let count = unsafe { (*list_ptr).dwNumberOfItems } as usize;
        // SAFETY: `InterfaceInfo` array has `count` contiguous elements.
        let infos =
            unsafe { std::slice::from_raw_parts((*list_ptr).InterfaceInfo.as_ptr(), count) };
        for info in infos {
            if info.isState != wlan_interface_state_connected {
                continue;
            }
            let mut data_size = 0u32;
            let mut data_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
            // SAFETY: Querying current connection attributes for connected WLAN interface.
            let rc = unsafe {
                WlanQueryInterface(
                    handle,
                    &info.InterfaceGuid,
                    wlan_intf_opcode_current_connection,
                    None,
                    &raw mut data_size,
                    &raw mut data_ptr,
                    None,
                )
            };
            if rc == 0
                && !data_ptr.is_null()
                && (data_size as usize) >= std::mem::size_of::<WLAN_CONNECTION_ATTRIBUTES>()
            {
                // SAFETY: `data_ptr` points to a valid `WLAN_CONNECTION_ATTRIBUTES`.
                let attrs = unsafe { &*(data_ptr as *const WLAN_CONNECTION_ATTRIBUTES) };
                let ssid_len = (attrs.wlanAssociationAttributes.dot11Ssid.uSSIDLength as usize)
                    .min(attrs.wlanAssociationAttributes.dot11Ssid.ucSSID.len());
                let ssid = String::from_utf8_lossy(
                    &attrs.wlanAssociationAttributes.dot11Ssid.ucSSID[..ssid_len],
                )
                .trim()
                .to_string();
                if !ssid.is_empty() {
                    state.wifi_ssid = Some(ssid);
                }
                let sig = attrs.wlanAssociationAttributes.wlanSignalQuality.min(100) as u8;
                state.wifi_signal_pct = Some(sig);
                // SAFETY: `data_ptr` was allocated by `WlanQueryInterface`.
                unsafe { WlanFreeMemory(data_ptr) };
                break;
            }
            if !data_ptr.is_null() {
                // SAFETY: `data_ptr` was allocated by `WlanQueryInterface`.
                unsafe { WlanFreeMemory(data_ptr) };
            }
        }
        // SAFETY: `list_ptr` was allocated by `WlanEnumInterfaces`.
        unsafe { WlanFreeMemory(list_ptr.cast()) };
    }
    // SAFETY: `handle` is valid.
    unsafe {
        let _ = WlanCloseHandle(handle, None);
    }
}

fn read_dark_mode() -> bool {
    let sub = to_wide(PERSONALIZE_KEY);
    let val = to_wide("AppsUseLightTheme");
    let mut hkey = Default::default();
    // SAFETY: Opening HKCU Personalize key read-only.
    if unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            Some(0),
            KEY_READ,
            &raw mut hkey,
        )
    }
    .is_err()
    {
        return true;
    }
    let mut dword = 0u32;
    let mut bytes = std::mem::size_of::<u32>() as u32;
    // SAFETY: `hkey` is valid and `dword` is 4 bytes.
    let ok = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(val.as_ptr()),
            None,
            None,
            Some((&raw mut dword).cast()),
            Some(&raw mut bytes),
        )
    };
    // SAFETY: `hkey` is valid.
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if ok.is_ok() { dword == 0 } else { true }
}

fn set_dark_mode(dark: bool) -> bool {
    let sub = to_wide(PERSONALIZE_KEY);
    let mut hkey = Default::default();
    // SAFETY: Opening or creating HKCU Personalize key for writing.
    if unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            Some(0),
            None,
            Default::default(),
            KEY_WRITE,
            None,
            &raw mut hkey,
            None,
        )
    }
    .is_err()
    {
        return false;
    }
    let light_val: u32 = if dark { 0 } else { 1 };
    let bytes = light_val.to_le_bytes();
    let mut ok = true;
    for name in ["AppsUseLightTheme", "SystemUsesLightTheme"] {
        let wname = to_wide(name);
        // SAFETY: `hkey` is valid and `bytes` is a 4-byte REG_DWORD.
        if unsafe {
            RegSetValueExW(
                hkey,
                PCWSTR(wname.as_ptr()),
                Some(0),
                REG_DWORD,
                Some(&bytes),
            )
        }
        .is_err()
        {
            ok = false;
        }
    }
    // SAFETY: `hkey` is valid.
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if ok {
        let param = to_wide("ImmersiveColorSet");
        // SAFETY: Notifying top-level windows of theme change with short timeout.
        unsafe {
            let _ = SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(param.as_ptr() as isize),
                SMTO_ABORTIFHUNG,
                200,
                None,
            );
        }
    }
    ok
}

fn guid_to_power_plan(g: GUID) -> PowerPlan {
    if g == GUID_POWER_SAVER {
        PowerPlan::PowerSaver
    } else if g == GUID_BALANCED {
        PowerPlan::Balanced
    } else if g == GUID_HIGH_PERF {
        PowerPlan::HighPerformance
    } else {
        PowerPlan::Custom(format!("{g:?}"))
    }
}

fn enumerate_power_schemes() -> Vec<GUID> {
    let mut out = Vec::new();
    let mut idx = 0u32;
    loop {
        let mut guid = GUID::zeroed();
        let mut size = std::mem::size_of::<GUID>() as u32;
        // SAFETY: Enumerating power schemes into stack `guid`.
        let err = unsafe {
            PowerEnumerate(
                None,
                None,
                None,
                ACCESS_SCHEME,
                idx,
                Some((&raw mut guid).cast()),
                &raw mut size,
            )
        };
        if err.0 != 0 {
            break;
        }
        out.push(guid);
        idx += 1;
    }
    out
}

fn read_power_plan() -> (PowerPlan, bool) {
    let mut ptr: *mut GUID = std::ptr::null_mut();
    // SAFETY: `PowerGetActiveScheme` allocates a GUID freed with `LocalFree`.
    let err = unsafe { PowerGetActiveScheme(None, &raw mut ptr) };
    if err.0 != 0 || ptr.is_null() {
        return (PowerPlan::Balanced, false);
    }
    // SAFETY: `ptr` is a valid GUID pointer returned by `PowerGetActiveScheme`.
    let active = unsafe { *ptr };
    // SAFETY: `ptr` was allocated by `PowerGetActiveScheme`.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(ptr.cast())));
    }
    let schemes = enumerate_power_schemes();
    (guid_to_power_plan(active), schemes.len() > 1)
}

fn cycle_active_power_plan() -> Option<PowerPlan> {
    let mut ptr: *mut GUID = std::ptr::null_mut();
    // SAFETY: `PowerGetActiveScheme` allocates a GUID freed with `LocalFree`.
    if unsafe { PowerGetActiveScheme(None, &raw mut ptr) }.0 != 0 || ptr.is_null() {
        return None;
    }
    // SAFETY: `ptr` is valid.
    let active = unsafe { *ptr };
    // SAFETY: `ptr` was allocated by `PowerGetActiveScheme`.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(ptr.cast())));
    }
    let schemes = enumerate_power_schemes();
    if schemes.len() <= 1 {
        return None;
    }
    let cur_idx = schemes.iter().position(|&g| g == active).unwrap_or(0);
    let next = schemes[(cur_idx + 1) % schemes.len()];
    // SAFETY: Setting active power scheme to an enumerated scheme GUID.
    if unsafe { PowerSetActiveScheme(None, Some(&next)) }.0 == 0 {
        Some(guid_to_power_plan(next))
    } else {
        None
    }
}

fn connect_wmi_root() -> Option<IWbemServices> {
    // SAFETY: CoCreateInstance creates WbemLocator.
    let locator: IWbemLocator =
        unsafe { CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER) }.ok()?;
    let ns = BSTR::from("root\\wmi");
    // SAFETY: Connecting to local WMI namespace `root\wmi`.
    let svc = unsafe {
        locator.ConnectServer(
            &ns,
            &BSTR::new(),
            &BSTR::new(),
            &BSTR::new(),
            0,
            &BSTR::new(),
            None,
        )
    }
    .ok()?;
    // SAFETY: Setting proxy blanket for WMI calls.
    unsafe {
        let _ = CoSetProxyBlanket(
            &svc,
            10,
            0,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOLE_AUTHENTICATION_CAPABILITIES(0),
        );
    }
    Some(svc)
}

fn read_brightness(wmi_svc: Option<&IWbemServices>) -> (Option<u8>, BrightnessSource) {
    if let Some(svc) = wmi_svc
        && let Some(v) = read_wmi_brightness(svc)
    {
        return (Some(v), BrightnessSource::Wmi);
    }
    if let Some(v) = read_ddcci_brightness() {
        return (Some(v), BrightnessSource::DdcCi);
    }
    (None, BrightnessSource::None)
}

fn set_brightness_value(level: u8, wmi_svc: Option<&IWbemServices>) -> bool {
    let level = clamp_brightness(level);
    if let Some(svc) = wmi_svc
        && set_wmi_brightness(svc, level)
    {
        return true;
    }
    set_ddcci_brightness(level)
}

fn read_wmi_brightness(svc: &IWbemServices) -> Option<u8> {
    let wql = BSTR::from("WQL");
    let query = BSTR::from("SELECT CurrentBrightness FROM WmiMonitorBrightness");
    // SAFETY: Executing WMI query on `root\wmi`.
    let enumerator = unsafe {
        svc.ExecQuery(
            &wql,
            &query,
            WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_FORWARD_ONLY.0 | WBEM_FLAG_RETURN_IMMEDIATELY.0),
            None,
        )
    }
    .ok()?;
    let mut objs: [Option<IWbemClassObject>; 1] = [None];
    let mut returned = 0u32;
    // SAFETY: Reading first WMI brightness object.
    let hr = unsafe { enumerator.Next(500, &mut objs, &raw mut returned) };
    if hr.is_err() || returned == 0 {
        return None;
    }
    let obj = objs[0].take()?;
    let prop = to_wide("CurrentBrightness");
    let mut val = VARIANT::default();
    // SAFETY: Reading `CurrentBrightness` property.
    let got = unsafe { obj.Get(PCWSTR(prop.as_ptr()), 0, &raw mut val, None, None) };
    let parsed = if got.is_ok() {
        val.to_string().trim().parse::<u8>().ok()
    } else {
        None
    };
    // SAFETY: Clearing VARIANT allocated by WMI `Get`.
    unsafe {
        let _ = VariantClear(&raw mut val);
    }
    parsed.map(clamp_brightness)
}

fn set_wmi_brightness(svc: &IWbemServices, level: u8) -> bool {
    let class_name = BSTR::from("WmiMonitorBrightnessMethods");
    let mut class_obj: Option<IWbemClassObject> = None;
    // SAFETY: Retrieving WMI class definition for `WmiMonitorBrightnessMethods`.
    if unsafe {
        svc.GetObject(
            &class_name,
            WBEM_GENERIC_FLAG_TYPE(0),
            None,
            Some(&raw mut class_obj),
            None,
        )
    }
    .is_err()
    {
        return false;
    }
    let Some(class_obj) = class_obj else {
        return false;
    };
    let method_w = to_wide("WmiSetBrightness");
    let mut in_sig: Option<IWbemClassObject> = None;
    // SAFETY: Retrieving input parameter signature for `WmiSetBrightness`.
    if unsafe {
        class_obj.GetMethod(
            PCWSTR(method_w.as_ptr()),
            0,
            &raw mut in_sig,
            std::ptr::null_mut(),
        )
    }
    .is_err()
    {
        return false;
    }
    let Some(in_sig) = in_sig else {
        return false;
    };
    // SAFETY: Spawning input parameter instance.
    let Ok(in_params) = (unsafe { in_sig.SpawnInstance(0) }) else {
        return false;
    };

    let timeout_var = VARIANT {
        Anonymous: windows::Win32::System::Variant::VARIANT_0 {
            Anonymous: core::mem::ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_I4,
                Anonymous: VARIANT_0_0_0 { lVal: 0 },
                ..Default::default()
            }),
        },
    };
    let bright_var = VARIANT {
        Anonymous: windows::Win32::System::Variant::VARIANT_0 {
            Anonymous: core::mem::ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_UI1,
                Anonymous: VARIANT_0_0_0 { bVal: level },
                ..Default::default()
            }),
        },
    };
    let p_timeout = to_wide("Timeout");
    let p_bright = to_wide("Brightness");
    // SAFETY: Setting `Timeout` and `Brightness` parameters on `in_params`.
    let put_ok = unsafe {
        in_params
            .Put(PCWSTR(p_timeout.as_ptr()), 0, &raw const timeout_var, 0)
            .is_ok()
            && in_params
                .Put(PCWSTR(p_bright.as_ptr()), 0, &raw const bright_var, 0)
                .is_ok()
    };
    if !put_ok {
        return false;
    }

    let wql = BSTR::from("WQL");
    let query = BSTR::from("SELECT __PATH FROM WmiMonitorBrightnessMethods");
    // SAFETY: Querying WMI brightness method instances.
    let Ok(enumerator) = (unsafe {
        svc.ExecQuery(
            &wql,
            &query,
            WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_FORWARD_ONLY.0 | WBEM_FLAG_RETURN_IMMEDIATELY.0),
            None,
        )
    }) else {
        return false;
    };
    let path_prop = to_wide("__PATH");
    let method_bstr = BSTR::from("WmiSetBrightness");
    let mut any_ok = false;
    loop {
        let mut objs: [Option<IWbemClassObject>; 1] = [None];
        let mut returned = 0u32;
        // SAFETY: Iterating WMI brightness method instances.
        let hr = unsafe { enumerator.Next(500, &mut objs, &raw mut returned) };
        if hr.is_err() || returned == 0 {
            break;
        }
        let Some(obj) = objs[0].take() else {
            continue;
        };
        let mut path_var = VARIANT::default();
        // SAFETY: Reading `__PATH` property.
        let got = unsafe { obj.Get(PCWSTR(path_prop.as_ptr()), 0, &raw mut path_var, None, None) };
        let inst_path = if got.is_ok() {
            path_var.to_string()
        } else {
            String::new()
        };
        // SAFETY: Clearing VARIANT allocated by WMI `Get`.
        unsafe {
            let _ = VariantClear(&raw mut path_var);
        }
        if inst_path.is_empty() {
            continue;
        }
        let inst_bstr = BSTR::from(inst_path);
        // SAFETY: Invoking `WmiSetBrightness` on the WMI instance.
        if unsafe {
            svc.ExecMethod(
                &inst_bstr,
                &method_bstr,
                WBEM_GENERIC_FLAG_TYPE(0),
                None,
                &in_params,
                None,
                None,
            )
        }
        .is_ok()
        {
            any_ok = true;
        }
    }
    any_ok
}

// SAFETY: Called synchronously by Win32 `EnumDisplayMonitors` with `lparam` pointing to `Vec<HMONITOR>`.
unsafe extern "system" fn enum_hmon_cb(
    hmon: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    // SAFETY: `lparam` points to a live `Vec<HMONITOR>` on the caller's stack.
    let list = unsafe { &mut *(lparam.0 as *mut Vec<HMONITOR>) };
    list.push(hmon);
    BOOL(1)
}

fn collect_hmonitors() -> Vec<HMONITOR> {
    let mut list = Vec::new();
    // SAFETY: `enum_hmon_cb` only pushes to `list` synchronously during `EnumDisplayMonitors`.
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_hmon_cb),
            LPARAM((&raw mut list) as isize),
        );
    }
    list
}

fn read_ddcci_brightness() -> Option<u8> {
    for hmon in collect_hmonitors() {
        let mut count = 0u32;
        // SAFETY: Querying physical monitor count for `hmon`.
        if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &raw mut count) }.is_err()
            || count == 0
        {
            continue;
        }
        let mut mons = vec![PHYSICAL_MONITOR::default(); count as usize];
        // SAFETY: `mons` has `count` slots.
        if unsafe { GetPhysicalMonitorsFromHMONITOR(hmon, &mut mons) }.is_err() {
            continue;
        }
        let mut found = None;
        for m in &mons {
            let mut min_b = 0u32;
            let mut cur_b = 0u32;
            let mut max_b = 0u32;
            // SAFETY: Querying DDC/CI brightness on physical monitor handle.
            if unsafe {
                GetMonitorBrightness(
                    m.hPhysicalMonitor,
                    &raw mut min_b,
                    &raw mut cur_b,
                    &raw mut max_b,
                )
            } != 0
                && max_b > min_b
            {
                let pct = (((cur_b.saturating_sub(min_b)) as f64 / (max_b - min_b) as f64) * 100.0)
                    .round() as u8;
                found = Some(clamp_brightness(pct));
                break;
            }
        }
        // SAFETY: Destroying physical monitor handles returned by `GetPhysicalMonitorsFromHMONITOR`.
        unsafe {
            let _ = DestroyPhysicalMonitors(&mons);
        }
        if found.is_some() {
            return found;
        }
    }
    None
}

fn set_ddcci_brightness(level: u8) -> bool {
    let mut any_ok = false;
    for hmon in collect_hmonitors() {
        let mut count = 0u32;
        // SAFETY: Querying physical monitor count for `hmon`.
        if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &raw mut count) }.is_err()
            || count == 0
        {
            continue;
        }
        let mut mons = vec![PHYSICAL_MONITOR::default(); count as usize];
        // SAFETY: `mons` has `count` slots.
        if unsafe { GetPhysicalMonitorsFromHMONITOR(hmon, &mut mons) }.is_err() {
            continue;
        }
        for m in &mons {
            let mut min_b = 0u32;
            let mut cur_b = 0u32;
            let mut max_b = 0u32;
            // SAFETY: Querying DDC/CI brightness range before setting scaled value.
            if unsafe {
                GetMonitorBrightness(
                    m.hPhysicalMonitor,
                    &raw mut min_b,
                    &raw mut cur_b,
                    &raw mut max_b,
                )
            } != 0
                && max_b > min_b
            {
                let target = min_b
                    + (((f64::from(level) / 100.0) * f64::from(max_b - min_b)).round() as u32);
                // SAFETY: Setting DDC/CI brightness on physical monitor handle.
                if unsafe { SetMonitorBrightness(m.hPhysicalMonitor, target) } != 0 {
                    any_ok = true;
                }
            }
        }
        // SAFETY: Destroying physical monitor handles.
        unsafe {
            let _ = DestroyPhysicalMonitors(&mons);
        }
    }
    any_ok
}
