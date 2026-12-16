use mochi_system::actions::{BrightnessSource, clamp_brightness};
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, PHYSICAL_MONITOR, SetMonitorBrightness,
};
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoSetProxyBlanket, EOLE_AUTHENTICATION_CAPABILITIES,
    RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Variant::{
    VARIANT, VARIANT_0_0, VARIANT_0_0_0, VT_I4, VT_UI1, VariantClear,
};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE, WbemLocator,
};
use windows_core::{BOOL, BSTR, PCWSTR};

use crate::native::to_wide;

pub(super) fn connect_wmi_root() -> Option<IWbemServices> {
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

pub(super) fn read_brightness(wmi_svc: Option<&IWbemServices>) -> (Option<u8>, BrightnessSource) {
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

pub(super) fn set_brightness_value(level: u8, wmi_svc: Option<&IWbemServices>) -> bool {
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
