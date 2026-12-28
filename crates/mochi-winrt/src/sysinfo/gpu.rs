use std::ffi::{c_char, c_int, c_uint, c_void};

use mochi_system::telemetry::GpuAdapterTelemetry;
use windows::Win32::Foundation::{FreeLibrary, HMODULE, LUID};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
    DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3, IDXGIDevice,
    IDXGIFactory1,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_core::{Interface, PCSTR, PCWSTR};

use crate::native::to_wide;
use crate::raii::ModuleGuard;

#[derive(Clone)]
pub(super) struct GpuAdapterHandle {
    pub adapter: IDXGIAdapter3,
    pub luid_tag: String,
    pub alt_tag: String,
    pub name: String,
    pub lower_name: String,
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
    devices: Vec<(String, *mut c_void)>,
    get_temp: Option<NvmlDeviceGetTempFn>,
    get_power: Option<NvmlDeviceGetPowerFn>,
    get_clock: Option<NvmlDeviceGetClockFn>,
    get_fan: Option<NvmlDeviceGetFanFn>,
    shutdown: Option<NvmlShutdownFn>,
}

impl NvmlProbe {
    pub(super) fn try_load() -> Option<Self> {
        let dll = to_wide("nvml.dll");
        // SAFETY: Loading optional NVIDIA NVML library if installed on the system; wrapped in RAII `ModuleGuard`.
        let module = ModuleGuard(unsafe { LoadLibraryW(PCWSTR(dll.as_ptr())) }.ok()?);
        // SAFETY: `nvmlInit_v2` / `nvmlInit` have C ABI `fn() -> c_int`.
        let init: NvmlInitFn =
            unsafe { resolve_fn(module.raw(), c"nvmlInit_v2") }.or_else(|| {
                // SAFETY: `nvmlInit` has C ABI `fn() -> c_int`.
                unsafe { resolve_fn(module.raw(), c"nvmlInit") }
            })?;
        // SAFETY: `nvmlShutdown` has C ABI `fn() -> c_int`.
        let shutdown: Option<NvmlShutdownFn> = unsafe { resolve_fn(module.raw(), c"nvmlShutdown") };
        // SAFETY: `nvmlDeviceGetCount_v2` has C ABI `fn(*mut c_uint) -> c_int`.
        let get_count: NvmlDeviceGetCountFn =
            unsafe { resolve_fn(module.raw(), c"nvmlDeviceGetCount_v2") }?;
        // SAFETY: `nvmlDeviceGetHandleByIndex_v2` has C ABI `fn(c_uint, *mut *mut c_void) -> c_int`.
        let get_handle: NvmlDeviceGetHandleByIndexFn =
            unsafe { resolve_fn(module.raw(), c"nvmlDeviceGetHandleByIndex_v2") }?;
        // SAFETY: `nvmlDeviceGetName` has C ABI `fn(*mut c_void, *mut c_char, c_uint) -> c_int`.
        let get_name: NvmlDeviceGetNameFn =
            unsafe { resolve_fn(module.raw(), c"nvmlDeviceGetName") }?;

        // SAFETY: Calling `nvmlInit_v2` / `nvmlInit` before any other NVML calls.
        if unsafe { init() } != 0 {
            return None;
        }

        // Cache device handles and normalized names once at init time.
        let mut devices = Vec::new();
        let mut count = 0u32;
        // SAFETY: `get_count` writes device count into stack local `count`.
        if unsafe { get_count(&raw mut count) } == 0 {
            for i in 0..count.min(8) {
                let mut dev: *mut c_void = std::ptr::null_mut();
                // SAFETY: Querying NVML device handle `i`.
                if unsafe { get_handle(i, &raw mut dev) } != 0 || dev.is_null() {
                    continue;
                }
                let mut name_buf = [0u8; 96];
                // SAFETY: `name_buf` has 96 bytes capacity.
                if unsafe { get_name(dev, name_buf.as_mut_ptr().cast(), name_buf.len() as c_uint) }
                    != 0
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
                if !name.is_empty() {
                    devices.push((name, dev));
                }
            }
        }

        // SAFETY: Resolving optional NVML metric query functions with matching C ABI signatures.
        let get_temp = unsafe { resolve_fn(module.raw(), c"nvmlDeviceGetTemperature") };
        // SAFETY: `nvmlDeviceGetPowerUsage` matches `NvmlDeviceGetPowerFn`.
        let get_power = unsafe { resolve_fn(module.raw(), c"nvmlDeviceGetPowerUsage") };
        // SAFETY: `nvmlDeviceGetClockInfo` matches `NvmlDeviceGetClockFn`.
        let get_clock = unsafe { resolve_fn(module.raw(), c"nvmlDeviceGetClockInfo") };
        // SAFETY: `nvmlDeviceGetFanSpeed` matches `NvmlDeviceGetFanFn`.
        let get_fan = unsafe { resolve_fn(module.raw(), c"nvmlDeviceGetFanSpeed") };

        Some(Self {
            module: module.into_raw(),
            initialized: true,
            devices,
            get_temp,
            get_power,
            get_clock,
            get_fan,
            shutdown,
        })
    }

    pub(super) fn sample_for_adapter(&self, lower_adapter_name: &str) -> Option<NvmlMetrics> {
        let (_, dev) = self.devices.iter().find(|(k, _)| {
            lower_adapter_name.contains(k.as_str()) || k.contains(lower_adapter_name)
        })?;
        let dev = *dev;
        let temp_c = self.get_temp.and_then(|f| {
            let mut t = 0u32;
            // SAFETY: NVML_TEMPERATURE_GPU = 0; `dev` is valid while NVML is initialized.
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
        Some(NvmlMetrics {
            temp_c,
            power_watts,
            core_clock_mhz,
            mem_clock_mhz,
            fan_pct,
        })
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

fn format_luid_tags(luid: LUID) -> (String, String) {
    (
        format!("luid_0x{:08x}_0x{:08x}", luid.HighPart as u32, luid.LowPart),
        format!("luid_0x{:08x}_0x{:08x}", luid.LowPart, luid.HighPart as u32),
    )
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
        let lower_name = name.to_ascii_lowercase();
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
        let (luid_tag, alt_tag) = format_luid_tags(desc.AdapterLuid);
        out.push(GpuAdapterHandle {
            adapter: adapter3,
            luid_tag,
            alt_tag,
            name,
            lower_name,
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
    gpu_usage: &[Option<f32>],
    nvml: Option<&NvmlProbe>,
) -> Vec<GpuAdapterTelemetry> {
    handles
        .iter()
        .enumerate()
        .map(|(idx, h)| {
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

            let usage_pct = gpu_usage.get(idx).copied().flatten();
            let nv = nvml.and_then(|p| p.sample_for_adapter(&h.lower_name));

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
                temp_c: nv.as_ref().and_then(|m| m.temp_c),
                power_watts: nv.as_ref().and_then(|m| m.power_watts),
                core_clock_mhz: nv.as_ref().and_then(|m| m.core_clock_mhz),
                mem_clock_mhz: nv.as_ref().and_then(|m| m.mem_clock_mhz),
                fan_pct: nv.as_ref().and_then(|m| m.fan_pct),
            }
        })
        .collect()
}
