use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_uint, c_void};

use mochi_system::telemetry::{GpuAdapterTelemetry, clamp_pct};
use windows::Win32::Foundation::{FreeLibrary, HMODULE, LUID};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
    DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3, IDXGIDevice,
    IDXGIFactory1,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_core::{Interface, PCSTR, PCWSTR};

use crate::native::to_wide;

#[derive(Clone)]
pub(super) struct GpuAdapterHandle {
    pub adapter: IDXGIAdapter3,
    pub luid: LUID,
    pub luid_tag: String,
    pub name: String,
    pub vendor: String,
    pub driver_version: String,
    pub is_integrated: bool,
    pub dedicated_total: u64,
    pub shared_total: u64,
}

pub(super) struct NvmlMetrics {
    pub temp_c: Option<f32>,
    pub power_watts: Option<f32>,
    pub core_clock_mhz: Option<u32>,
    pub mem_clock_mhz: Option<u32>,
    pub fan_pct: Option<u32>,
}

type NvmlInitFn = unsafe extern "C" fn() -> c_int;
type NvmlShutdownFn = unsafe extern "C" fn() -> c_int;
type NvmlDeviceGetCountFn = unsafe extern "C" fn(*mut c_uint) -> c_int;
type NvmlDeviceGetHandleByIndexFn = unsafe extern "C" fn(c_uint, *mut *mut c_void) -> c_int;
type NvmlDeviceGetNameFn = unsafe extern "C" fn(*mut c_void, *mut c_char, c_uint) -> c_int;
type NvmlDeviceGetTempFn = unsafe extern "C" fn(*mut c_void, c_uint, *mut c_uint) -> c_int;
type NvmlDeviceGetPowerFn = unsafe extern "C" fn(*mut c_void, *mut c_uint) -> c_int;
type NvmlDeviceGetClockFn = unsafe extern "C" fn(*mut c_void, c_uint, *mut c_uint) -> c_int;
type NvmlDeviceGetFanFn = unsafe extern "C" fn(*mut c_void, *mut c_uint) -> c_int;

pub(super) struct NvmlProbe {
    module: HMODULE,
    initialized: bool,
    get_count: NvmlDeviceGetCountFn,
    get_handle: NvmlDeviceGetHandleByIndexFn,
    get_name: NvmlDeviceGetNameFn,
    get_temp: Option<NvmlDeviceGetTempFn>,
    get_power: Option<NvmlDeviceGetPowerFn>,
    get_clock: Option<NvmlDeviceGetClockFn>,
    get_fan: Option<NvmlDeviceGetFanFn>,
    shutdown: Option<NvmlShutdownFn>,
}

impl NvmlProbe {
    pub(super) fn try_load() -> Option<Self> {
        let dll = to_wide("nvml.dll");
        // SAFETY: Loading optional NVIDIA NVML library if installed on the system.
        let module = unsafe { LoadLibraryW(PCWSTR(dll.as_ptr())) }.ok()?;
        let init: NvmlInitFn = unsafe { resolve_fn(module, c"nvmlInit_v2") }
            .or_else(|| unsafe { resolve_fn(module, c"nvmlInit") })?;
        // SAFETY: Calling `nvmlInit_v2`.
        if unsafe { init() } != 0 {
            // SAFETY: `module` is valid.
            unsafe {
                let _ = FreeLibrary(module);
            }
            return None;
        }
        let Some(get_count) = (unsafe { resolve_fn(module, c"nvmlDeviceGetCount_v2") }) else {
            unsafe {
                let _ = FreeLibrary(module);
            }
            return None;
        };
        let Some(get_handle) = (unsafe { resolve_fn(module, c"nvmlDeviceGetHandleByIndex_v2") })
        else {
            unsafe {
                let _ = FreeLibrary(module);
            }
            return None;
        };
        let Some(get_name) = (unsafe { resolve_fn(module, c"nvmlDeviceGetName") }) else {
            unsafe {
                let _ = FreeLibrary(module);
            }
            return None;
        };
        Some(Self {
            module,
            initialized: true,
            get_count,
            get_handle,
            get_name,
            get_temp: unsafe { resolve_fn(module, c"nvmlDeviceGetTemperature") },
            get_power: unsafe { resolve_fn(module, c"nvmlDeviceGetPowerUsage") },
            get_clock: unsafe { resolve_fn(module, c"nvmlDeviceGetClockInfo") },
            get_fan: unsafe { resolve_fn(module, c"nvmlDeviceGetFanSpeed") },
            shutdown: unsafe { resolve_fn(module, c"nvmlShutdown") },
        })
    }

    pub(super) fn sample_by_name(&self) -> HashMap<String, NvmlMetrics> {
        let mut out = HashMap::new();
        let mut count = 0u32;
        // SAFETY: `get_count` writes device count into `count`.
        if unsafe { (self.get_count)(&raw mut count) } != 0 {
            return out;
        }
        for i in 0..count.min(8) {
            let mut dev: *mut c_void = std::ptr::null_mut();
            // SAFETY: Querying NVML device handle `i`.
            if unsafe { (self.get_handle)(i, &raw mut dev) } != 0 || dev.is_null() {
                continue;
            }
            let mut name_buf = [0u8; 96];
            // SAFETY: `name_buf` has 96 bytes capacity.
            if unsafe {
                (self.get_name)(dev, name_buf.as_mut_ptr().cast(), name_buf.len() as c_uint)
            } != 0
            {
                continue;
            }
            let end = name_buf
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(name_buf.len());
            let name = String::from_utf8_lossy(&name_buf[..end])
                .trim()
                .to_ascii_lowercase();
            if name.is_empty() {
                continue;
            }
            let temp_c = self.get_temp.and_then(|f| {
                let mut t = 0u32;
                // SAFETY: NVML_TEMPERATURE_GPU = 0.
                (unsafe { f(dev, 0, &raw mut t) } == 0).then_some(t as f32)
            });
            let power_watts = self.get_power.and_then(|f| {
                let mut mw = 0u32;
                // SAFETY: Querying power usage in milliwatts.
                (unsafe { f(dev, &raw mut mw) } == 0).then_some(mw as f32 / 1000.0)
            });
            let core_clock_mhz = self.get_clock.and_then(|f| {
                let mut mhz = 0u32;
                // SAFETY: NVML_CLOCK_GRAPHICS = 0.
                (unsafe { f(dev, 0, &raw mut mhz) } == 0).then_some(mhz)
            });
            let mem_clock_mhz = self.get_clock.and_then(|f| {
                let mut mhz = 0u32;
                // SAFETY: NVML_CLOCK_MEM = 2.
                (unsafe { f(dev, 2, &raw mut mhz) } == 0).then_some(mhz)
            });
            let fan_pct = self.get_fan.and_then(|f| {
                let mut pct = 0u32;
                // SAFETY: Querying fan speed percentage.
                (unsafe { f(dev, &raw mut pct) } == 0).then_some(pct.min(100))
            });
            out.insert(
                name,
                NvmlMetrics {
                    temp_c,
                    power_watts,
                    core_clock_mhz,
                    mem_clock_mhz,
                    fan_pct,
                },
            );
        }
        out
    }
}

impl Drop for NvmlProbe {
    fn drop(&mut self) {
        if self.initialized
            && let Some(shutdown) = self.shutdown
        {
            // SAFETY: Shutting down NVML before unloading `nvml.dll`.
            unsafe {
                let _ = shutdown();
            }
        }
        if !self.module.is_invalid() {
            // SAFETY: `self.module` was loaded via `LoadLibraryW`.
            unsafe {
                let _ = FreeLibrary(self.module);
            }
        }
    }
}

/// # Safety
/// `T` must match the exact C ABI signature of `symbol` exported by `module`.
unsafe fn resolve_fn<T: Copy>(module: HMODULE, symbol: &core::ffi::CStr) -> Option<T> {
    // SAFETY: `module` is valid and `symbol` is NUL-terminated ASCII.
    let proc = unsafe { GetProcAddress(module, PCSTR(symbol.as_ptr().cast())) }?;
    // SAFETY: Caller guarantees `T` matches the exported function pointer signature.
    Some(unsafe { std::mem::transmute_copy(&proc) })
}

pub(super) fn probe_dxgi_adapters() -> Vec<GpuAdapterHandle> {
    let mut out = Vec::new();
    // SAFETY: Creating DXGI 1.1 factory.
    let Ok(factory): windows_core::Result<IDXGIFactory1> = (unsafe { CreateDXGIFactory1() }) else {
        return out;
    };
    let mut idx = 0u32;
    loop {
        // SAFETY: Enumerating DXGI adapters.
        let Ok(adapter1) = (unsafe { factory.EnumAdapters1(idx) }) else {
            break;
        };
        idx += 1;
        // SAFETY: Reading adapter descriptor.
        let Ok(desc) = (unsafe { adapter1.GetDesc1() }) else {
            continue;
        };
        if (desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32)) != 0 {
            continue;
        }
        let Ok(adapter3) = adapter1.cast::<IDXGIAdapter3>() else {
            continue;
        };
        let end = desc
            .Description
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(desc.Description.len());
        let name = String::from_utf16_lossy(&desc.Description[..end])
            .trim()
            .to_string();
        let vendor = match desc.VendorId {
            0x10DE => "NVIDIA",
            0x1002 | 0x1022 => "AMD",
            0x8086 => "Intel",
            0x1414 => "Microsoft",
            _ => "GPU",
        }
        .to_string();
        // SAFETY: Querying UMD driver version via `CheckInterfaceSupport`.
        let driver_version = unsafe { adapter1.CheckInterfaceSupport(&IDXGIDevice::IID) }
            .map(|v| {
                let u = v as u64;
                format!(
                    "{}.{}.{}.{}",
                    (u >> 48) & 0xFFFF,
                    (u >> 32) & 0xFFFF,
                    (u >> 16) & 0xFFFF,
                    u & 0xFFFF
                )
            })
            .unwrap_or_default();
        let dedicated_total = desc.DedicatedVideoMemory as u64;
        let shared_total = desc.SharedSystemMemory as u64;
        let is_integrated = dedicated_total < 1024 * 1024 * 1024
            || (desc.VendorId == 0x8086 && dedicated_total < 2 * 1024 * 1024 * 1024);
        let luid_tag = format!(
            "luid_0x{:08x}_0x{:08x}",
            desc.AdapterLuid.HighPart as u32, desc.AdapterLuid.LowPart
        );
        out.push(GpuAdapterHandle {
            adapter: adapter3,
            luid: desc.AdapterLuid,
            luid_tag,
            name,
            vendor,
            driver_version,
            is_integrated,
            dedicated_total,
            shared_total,
        });
    }
    // Sort discrete GPUs first, then by dedicated VRAM descending.
    out.sort_by(|a, b| {
        a.is_integrated
            .cmp(&b.is_integrated)
            .then_with(|| b.dedicated_total.cmp(&a.dedicated_total))
    });
    out
}

pub(super) fn sample_gpus(
    handles: &[GpuAdapterHandle],
    gpu_engine_items: &[(String, f32)],
    nvml: Option<&NvmlProbe>,
) -> Vec<GpuAdapterTelemetry> {
    let nvml_map = nvml.map(NvmlProbe::sample_by_name).unwrap_or_default();
    handles
        .iter()
        .map(|h| {
            let mut local_info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            // SAFETY: Querying local VRAM usage on `IDXGIAdapter3`.
            let local_ok = unsafe {
                h.adapter.QueryVideoMemoryInfo(
                    0,
                    DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
                    &raw mut local_info,
                )
            }
            .is_ok();
            let mut non_local_info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
            // SAFETY: Querying shared system memory usage on `IDXGIAdapter3`.
            let non_local_ok = unsafe {
                h.adapter.QueryVideoMemoryInfo(
                    0,
                    DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL,
                    &raw mut non_local_info,
                )
            }
            .is_ok();

            let usage_pct = compute_gpu_usage_for_luid(&h.luid_tag, h.luid, gpu_engine_items);
            let lower_name = h.name.to_ascii_lowercase();
            let nv = nvml_map
                .iter()
                .find(|(k, _)| lower_name.contains(k.as_str()) || k.contains(lower_name.as_str()))
                .map(|(_, v)| v);

            GpuAdapterTelemetry {
                name: h.name.clone(),
                vendor: h.vendor.clone(),
                driver_version: h.driver_version.clone(),
                is_integrated: h.is_integrated,
                usage_pct,
                vram_used_bytes: if local_ok { local_info.CurrentUsage } else { 0 },
                vram_total_bytes: h.dedicated_total,
                shared_used_bytes: if non_local_ok {
                    non_local_info.CurrentUsage
                } else {
                    0
                },
                shared_total_bytes: h.shared_total,
                temp_c: nv.and_then(|m| m.temp_c),
                power_watts: nv.and_then(|m| m.power_watts),
                core_clock_mhz: nv.and_then(|m| m.core_clock_mhz),
                mem_clock_mhz: nv.and_then(|m| m.mem_clock_mhz),
                fan_pct: nv.and_then(|m| m.fan_pct),
            }
        })
        .collect()
}

fn compute_gpu_usage_for_luid(luid_tag: &str, luid: LUID, items: &[(String, f32)]) -> Option<f32> {
    if items.is_empty() {
        return None;
    }
    let alt_tag = format!("luid_0x{:08x}_0x{:08x}", luid.LowPart, luid.HighPart as u32);
    let mut by_engine: HashMap<&str, f32> = HashMap::new();
    let mut matched = false;
    for (inst, val) in items {
        let lower = inst.as_str();
        if !lower.contains(luid_tag) && !lower.contains(&alt_tag) {
            continue;
        }
        matched = true;
        let eng = lower.split("engtype_").nth(1).unwrap_or("3d");
        *by_engine.entry(eng).or_insert(0.0) += val.max(0.0);
    }
    if !matched {
        return Some(0.0);
    }
    let peak = by_engine.values().copied().fold(0.0_f32, f32::max);
    Some(clamp_pct(peak))
}
