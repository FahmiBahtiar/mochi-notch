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

struct WmiBrightnessCache {
    svc: IWbemServices,
    in_sig: IWbemClassObject,
    instance_paths: Vec<BSTR>,
    method_bstr: BSTR,
    p_timeout: Vec<u16>,
    p_bright: Vec<u16>,
}

/// Stateful brightness backend that caches WMI metadata and DDC/CI ranges
/// across slider drags so every step avoids redundant WMI/I2C queries.
pub(super) struct BrightnessController {
    source: Option<BrightnessSource>,
    wmi_svc: Option<IWbemServices>,
    wmi_cache: Option<WmiBrightnessCache>,
    ddcci_ranges: Vec<(u32, u32)>,
}

impl BrightnessController {
    pub(super) fn new() -> Self {
        Self {
            source: None,
            wmi_svc: None,
            wmi_cache: None,
            ddcci_ranges: Vec::new(),
        }
    }

    pub(super) fn probe_and_read(&mut self) -> (Option<u8>, BrightnessSource) {
        if self.wmi_svc.is_none() {
            self.wmi_svc = connect_wmi_root();
        }
        if let Some(ref svc) = self.wmi_svc
            && let Some(v) = read_wmi_brightness(svc)
        {
            if self.wmi_cache.is_none() {
                self.wmi_cache = build_wmi_cache(svc);
            }
            self.source = Some(BrightnessSource::Wmi);
            return (Some(v), BrightnessSource::Wmi);
        }
        self.wmi_cache = None;
        let (ddcci_val, ranges) = read_ddcci_brightness();
        if let Some(v) = ddcci_val {
            self.ddcci_ranges = ranges;
            self.source = Some(BrightnessSource::DdcCi);
            return (Some(v), BrightnessSource::DdcCi);
        }
        self.ddcci_ranges.clear();
        self.source = Some(BrightnessSource::None);
        (None, BrightnessSource::None)
    }

    pub(super) fn set(&mut self, level: u8) -> bool {
        let level = clamp_brightness(level);
        if self.source.is_none() {
            let _ = self.probe_and_read();
        }
        match self.source {
            Some(BrightnessSource::Wmi) => {
                if let Some(ref cache) = self.wmi_cache
                    && exec_wmi_brightness(cache, level)
                {
                    return true;
                }
                // Re-probe once in case WMI instance paths changed after monitor wake.
                if let Some(ref svc) = self.wmi_svc {
                    self.wmi_cache = build_wmi_cache(svc);
                    if let Some(ref cache) = self.wmi_cache
                        && exec_wmi_brightness(cache, level)
                    {
                        return true;
                    }
                }
                false
            }
            Some(BrightnessSource::DdcCi) => set_ddcci_brightness(level, &mut self.ddcci_ranges),
            Some(BrightnessSource::None) | None => false,
        }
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

fn build_wmi_cache(svc: &IWbemServices) -> Option<WmiBrightnessCache> {
    let class_name = BSTR::from("WmiMonitorBrightnessMethods");
    let mut class_obj: Option<IWbemClassObject> = None;
    // SAFETY: Retrieving WMI class definition for `WmiMonitorBrightnessMethods`.
    unsafe {
        svc.GetObject(
            &class_name,
            WBEM_GENERIC_FLAG_TYPE(0),
            None,
            Some(&raw mut class_obj),
            None,
        )
    }
    .ok()?;
    let class_obj = class_obj?;
    let method_w = to_wide("WmiSetBrightness");
    let mut in_sig: Option<IWbemClassObject> = None;
    // SAFETY: Retrieving input parameter signature for `WmiSetBrightness`.
    unsafe {
        class_obj.GetMethod(
            PCWSTR(method_w.as_ptr()),
            0,
            &raw mut in_sig,
            std::ptr::null_mut(),
        )
    }
    .ok()?;
    let in_sig = in_sig?;

    let wql = BSTR::from("WQL");
    let query = BSTR::from("SELECT __PATH FROM WmiMonitorBrightnessMethods");
    // SAFETY: Querying WMI brightness method instances.
    let enumerator = unsafe {
        svc.ExecQuery(
            &wql,
            &query,
            WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_FORWARD_ONLY.0 | WBEM_FLAG_RETURN_IMMEDIATELY.0),
            None,
        )
    }
    .ok()?;
    let path_prop = to_wide("__PATH");
    let mut instance_paths = Vec::new();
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
        if !inst_path.is_empty() {
            instance_paths.push(BSTR::from(inst_path));
        }
    }
    if instance_paths.is_empty() {
        return None;
    }

    Some(WmiBrightnessCache {
        svc: svc.clone(),
        in_sig,
        instance_paths,
        method_bstr: BSTR::from("WmiSetBrightness"),
        p_timeout: to_wide("Timeout"),
        p_bright: to_wide("Brightness"),
    })
}

fn exec_wmi_brightness(cache: &WmiBrightnessCache, level: u8) -> bool {
    // SAFETY: Spawning input parameter instance from cached method signature.
    let Ok(in_params) = (unsafe { cache.in_sig.SpawnInstance(0) }) else {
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
    // SAFETY: Setting `Timeout` and `Brightness` parameters on `in_params`.
    let put_ok = unsafe {
        in_params
            .Put(
                PCWSTR(cache.p_timeout.as_ptr()),
                0,
                &raw const timeout_var,
                0,
            )
            .is_ok()
            && in_params
                .Put(PCWSTR(cache.p_bright.as_ptr()), 0, &raw const bright_var, 0)
                .is_ok()
    };
    if !put_ok {
        return false;
    }

    let mut any_ok = false;
    for inst_bstr in &cache.instance_paths {
        // SAFETY: Invoking `WmiSetBrightness` on cached WMI instance path.
        if unsafe {
            cache.svc.ExecMethod(
                inst_bstr,
                &cache.method_bstr,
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

fn read_ddcci_brightness() -> (Option<u8>, Vec<(u32, u32)>) {
    let mut found = None;
    let mut ranges = Vec::new();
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
                ranges.push((min_b, max_b));
                if found.is_none() {
                    let pct = (((cur_b.saturating_sub(min_b)) as f64 / (max_b - min_b) as f64)
                        * 100.0)
                        .round() as u8;
                    found = Some(clamp_brightness(pct));
                }
            } else {
                ranges.push((0, 0));
            }
        }
        // SAFETY: Destroying physical monitor handles returned by `GetPhysicalMonitorsFromHMONITOR`.
        unsafe {
            let _ = DestroyPhysicalMonitors(&mons);
        }
    }
    (found, ranges)
}

fn set_ddcci_brightness(level: u8, cached_ranges: &mut Vec<(u32, u32)>) -> bool {
    let mut any_ok = false;
    let mut mon_idx = 0usize;
    let mut probed_new = Vec::new();
    let use_cache = !cached_ranges.is_empty();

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
            let range = if use_cache && mon_idx < cached_ranges.len() {
                cached_ranges[mon_idx]
            } else {
                let mut min_b = 0u32;
                let mut cur_b = 0u32;
                let mut max_b = 0u32;
                // SAFETY: Querying DDC/CI brightness range when not yet cached.
                let r = if unsafe {
                    GetMonitorBrightness(
                        m.hPhysicalMonitor,
                        &raw mut min_b,
                        &raw mut cur_b,
                        &raw mut max_b,
                    )
                } != 0
                    && max_b > min_b
                {
                    (min_b, max_b)
                } else {
                    (0, 0)
                };
                probed_new.push(r);
                r
            };
            mon_idx += 1;
            let (min_b, max_b) = range;
            if max_b > min_b {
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
    if !use_cache && !probed_new.is_empty() {
        *cached_ranges = probed_new;
    }
    any_ok
}
