use std::collections::HashMap;
use std::mem::size_of;

use mochi_system::telemetry::{BatteryTelemetry, CpuTelemetry, MemoryTelemetry, clamp_pct};
use windows::Win32::Foundation::NTSTATUS;
use windows::Win32::System::Power::{
    CallNtPowerInformation, GetSystemPowerStatus, SYSTEM_BATTERY_STATE, SYSTEM_POWER_STATUS,
    SystemBatteryState,
};
use windows::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
};
use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, GetSystemFirmwareTable, GetTickCount64, GlobalMemoryStatusEx,
    MEMORYSTATUSEX, RSMB, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};
use windows::Win32::System::Threading::{ALL_PROCESSOR_GROUPS, GetActiveProcessorCount};
use windows_core::PCWSTR;

use crate::native::to_wide;

#[derive(Debug, Clone)]
pub(super) struct CpuStatic {
    pub name: String,
    pub vendor: String,
    pub physical_cores: u32,
    pub logical_cores: u32,
    pub base_mhz: Option<u32>,
}

#[derive(Debug, Clone)]
pub(super) struct MemoryStatic {
    pub speed_mts: Option<u32>,
    pub form_factor: Option<String>,
}

pub(super) fn probe_cpu_static() -> CpuStatic {
    let key_path = to_wide("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0");
    let mut hkey = Default::default();
    let mut name = String::new();
    let mut vendor = String::new();
    let mut base_mhz = None;

    // SAFETY: Opening HKLM CentralProcessor\0 read-only.
    if unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(key_path.as_ptr()),
            Some(0),
            KEY_READ,
            &raw mut hkey,
        )
    }
    .is_ok()
    {
        name = read_reg_string(hkey, "ProcessorNameString")
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        vendor = read_reg_string(hkey, "VendorIdentifier").unwrap_or_default();
        base_mhz = read_reg_dword(hkey, "~MHz").filter(|&m| m > 0);
        // SAFETY: `hkey` is valid.
        unsafe {
            let _ = RegCloseKey(hkey);
        }
    }
    if name.is_empty() {
        name = "CPU".to_string();
    }

    // SAFETY: GetActiveProcessorCount has no preconditions.
    let logical_cores = unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) }.max(1);
    let physical_cores = count_physical_cores().unwrap_or(logical_cores);

    CpuStatic {
        name,
        vendor,
        physical_cores,
        logical_cores,
        base_mhz,
    }
}

fn count_physical_cores() -> Option<u32> {
    let mut len = 0u32;
    // SAFETY: Querying required buffer size for `RelationProcessorCore`.
    let _ = unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, None, &raw mut len) };
    if len == 0 {
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    // SAFETY: `buf` has `len` bytes capacity.
    if unsafe {
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            Some(buf.as_mut_ptr().cast()),
            &raw mut len,
        )
    }
    .is_err()
    {
        return None;
    }
    let mut count = 0u32;
    let mut offset = 0usize;
    let total = (len as usize).min(buf.len());
    while offset + size_of::<u32>() * 2 <= total {
        // SAFETY: `offset` is within `buf` and aligned via `read_unaligned`.
        let info = unsafe {
            std::ptr::read_unaligned(
                buf.as_ptr()
                    .add(offset)
                    .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>(),
            )
        };
        if info.Size == 0 {
            break;
        }
        if info.Relationship == RelationProcessorCore {
            count += 1;
        }
        offset = offset.saturating_add(info.Size as usize);
    }
    (count > 0).then_some(count)
}

pub(super) fn probe_memory_static() -> MemoryStatic {
    // SAFETY: Querying SMBIOS raw table size.
    let size = unsafe { GetSystemFirmwareTable(RSMB, 0, None) };
    if !(8..=1024 * 1024).contains(&size) {
        return MemoryStatic {
            speed_mts: None,
            form_factor: None,
        };
    }
    let mut buf = vec![0u8; size as usize];
    // SAFETY: `buf` has `size` bytes capacity.
    let written = unsafe { GetSystemFirmwareTable(RSMB, 0, Some(&mut buf)) };
    if (written as usize) < 8 {
        return MemoryStatic {
            speed_mts: None,
            form_factor: None,
        };
    }
    parse_smbios_memory(&buf[8..(written as usize).min(buf.len())])
}

fn parse_smbios_memory(table: &[u8]) -> MemoryStatic {
    let mut i = 0usize;
    let mut best_speed: Option<u32> = None;
    let mut form_factor: Option<String> = None;

    while i + 4 <= table.len() {
        let rec_type = table[i];
        let rec_len = table[i + 1] as usize;
        if rec_len < 4 || i + rec_len > table.len() {
            break;
        }
        if rec_type == 17 && rec_len >= 0x17 {
            let size_field = u16::from_le_bytes([table[i + 0x0C], table[i + 0x0D]]);
            if size_field != 0 && size_field != 0xFFFF {
                let ff = table[i + 0x0E];
                if form_factor.is_none() {
                    form_factor = match ff {
                        0x09 => Some("DIMM".to_string()),
                        0x0C => Some("SODIMM".to_string()),
                        _ => None,
                    };
                }
                let speed = u16::from_le_bytes([table[i + 0x15], table[i + 0x16]]);
                let conf_speed = if rec_len >= 0x22 {
                    u16::from_le_bytes([table[i + 0x20], table[i + 0x21]])
                } else {
                    0
                };
                let chosen = if conf_speed > 0 && conf_speed != 0xFFFF {
                    u32::from(conf_speed)
                } else if speed > 0 && speed != 0xFFFF {
                    u32::from(speed)
                } else {
                    0
                };
                if chosen > 0 {
                    best_speed = Some(best_speed.map_or(chosen, |b| b.max(chosen)));
                }
            }
        }
        // Skip formatted section + double-NUL string terminator.
        let mut j = i + rec_len;
        while j + 1 < table.len() {
            if table[j] == 0 && table[j + 1] == 0 {
                j += 2;
                break;
            }
            j += 1;
        }
        if j <= i {
            break;
        }
        i = j;
    }

    MemoryStatic {
        speed_mts: best_speed,
        form_factor,
    }
}

pub(super) fn sample_cpu_and_memory(
    cpu_static: &CpuStatic,
    mem_static: &MemoryStatic,
    total_cpu_pct: f32,
    perf_pct: Option<f32>,
    per_core_map: &HashMap<String, f32>,
) -> (CpuTelemetry, MemoryTelemetry) {
    let mut perf = PERFORMANCE_INFORMATION {
        cb: size_of::<PERFORMANCE_INFORMATION>() as u32,
        ..Default::default()
    };
    // SAFETY: `perf` has `cb` initialized.
    let perf_ok = unsafe { GetPerformanceInfo(&raw mut perf, perf.cb) }.is_ok();

    let mut mem_st = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `mem_st` has `dwLength` initialized.
    let mem_ok = unsafe { GlobalMemoryStatusEx(&raw mut mem_st) }.is_ok();

    let current_mhz = cpu_static.base_mhz.and_then(|base| {
        perf_pct.map(|p| ((f64::from(base) * f64::from(p)) / 100.0).round() as u32)
    });

    let mut per_core: Vec<(u32, f32)> = per_core_map
        .iter()
        .filter_map(|(inst, &val)| {
            if inst.eq_ignore_ascii_case("_Total") || inst.contains("_Total") {
                return None;
            }
            let (grp, idx) = inst.split_once(',')?;
            let g = grp.trim().parse::<u32>().ok()?;
            let c = idx.trim().parse::<u32>().ok()?;
            Some((g * 1024 + c, clamp_pct(val)))
        })
        .collect();
    per_core.sort_by_key(|&(k, _)| k);
    let per_core_pct: Vec<f32> = per_core.into_iter().map(|(_, v)| v).collect();

    // SAFETY: GetTickCount64 has no preconditions.
    let uptime_secs = unsafe { GetTickCount64() } / 1000;

    let cpu = CpuTelemetry {
        name: cpu_static.name.clone(),
        vendor: cpu_static.vendor.clone(),
        physical_cores: cpu_static.physical_cores,
        logical_cores: cpu_static.logical_cores,
        base_mhz: cpu_static.base_mhz,
        current_mhz,
        usage_pct: clamp_pct(total_cpu_pct),
        per_core_pct,
        processes: if perf_ok { perf.ProcessCount } else { 0 },
        threads: if perf_ok { perf.ThreadCount } else { 0 },
        handles: if perf_ok { perf.HandleCount } else { 0 },
        uptime_secs,
        temp_c: None,
    };

    let page_sz = if perf_ok { perf.PageSize as u64 } else { 4096 };
    let total_bytes = if mem_ok {
        mem_st.ullTotalPhys
    } else if perf_ok {
        (perf.PhysicalTotal as u64).saturating_mul(page_sz)
    } else {
        0
    };
    let available_bytes = if mem_ok {
        mem_st.ullAvailPhys
    } else if perf_ok {
        (perf.PhysicalAvailable as u64).saturating_mul(page_sz)
    } else {
        0
    };
    let used_bytes = total_bytes.saturating_sub(available_bytes);
    let usage_pct = if total_bytes > 0 {
        clamp_pct(((used_bytes as f64 / total_bytes as f64) * 100.0) as f32)
    } else if mem_ok {
        clamp_pct(mem_st.dwMemoryLoad as f32)
    } else {
        0.0
    };

    let memory = MemoryTelemetry {
        used_bytes,
        total_bytes,
        available_bytes,
        usage_pct,
        commit_used_bytes: if perf_ok {
            (perf.CommitTotal as u64).saturating_mul(page_sz)
        } else {
            0
        },
        commit_limit_bytes: if perf_ok {
            (perf.CommitLimit as u64).saturating_mul(page_sz)
        } else {
            0
        },
        cached_bytes: if perf_ok {
            (perf.SystemCache as u64).saturating_mul(page_sz)
        } else {
            0
        },
        paged_pool_bytes: if perf_ok {
            (perf.KernelPaged as u64).saturating_mul(page_sz)
        } else {
            0
        },
        non_paged_pool_bytes: if perf_ok {
            (perf.KernelNonpaged as u64).saturating_mul(page_sz)
        } else {
            0
        },
        speed_mts: mem_static.speed_mts,
        form_factor: mem_static.form_factor.clone(),
    };

    (cpu, memory)
}

pub(super) fn sample_battery() -> Option<BatteryTelemetry> {
    let mut st = SYSTEM_POWER_STATUS::default();
    // SAFETY: `st` is a valid stack local.
    if unsafe { GetSystemPowerStatus(&raw mut st) }.is_err() {
        return None;
    }
    if (st.BatteryFlag & 128) != 0 || st.BatteryFlag == 255 {
        return None;
    }
    let mut bat = SYSTEM_BATTERY_STATE::default();
    // SAFETY: Querying `SystemBatteryState` into stack `bat`.
    let nt: NTSTATUS = unsafe {
        CallNtPowerInformation(
            SystemBatteryState,
            None,
            0,
            Some((&raw mut bat).cast()),
            size_of::<SYSTEM_BATTERY_STATE>() as u32,
        )
    };
    let has_nt = nt.0 >= 0 && bat.BatteryPresent;
    let percent = st.BatteryLifePercent.min(100);
    let remaining_secs = if has_nt && bat.EstimatedTime != u32::MAX && bat.EstimatedTime > 0 {
        Some(bat.EstimatedTime)
    } else if st.BatteryLifeTime != u32::MAX && st.BatteryLifeTime > 0 {
        Some(st.BatteryLifeTime)
    } else {
        None
    };
    let rate_mw = if has_nt && bat.Rate != 0 && bat.Rate != u32::MAX {
        Some(bat.Rate as i32)
    } else {
        None
    };
    Some(BatteryTelemetry {
        present: true,
        ac_online: st.ACLineStatus == 1,
        charging: if has_nt {
            bat.Charging
        } else {
            (st.BatteryFlag & 8) != 0
        },
        percent,
        remaining_secs,
        rate_mw,
        capacity_mwh: has_nt.then_some(bat.RemainingCapacity).filter(|&v| v > 0),
        max_capacity_mwh: has_nt.then_some(bat.MaxCapacity).filter(|&v| v > 0),
    })
}

fn read_reg_string(hkey: windows::Win32::System::Registry::HKEY, name: &str) -> Option<String> {
    let wname = to_wide(name);
    let mut buf = vec![0u16; 256];
    let mut bytes = (buf.len() * 2) as u32;
    // SAFETY: `hkey` is valid and `buf` has `bytes` capacity.
    let ok = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(wname.as_ptr()),
            None,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&raw mut bytes),
        )
    };
    if ok.is_err() {
        return None;
    }
    let len = (bytes as usize / 2).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..len])
        .trim_end_matches('\0')
        .trim()
        .to_string();
    (!s.is_empty()).then_some(s)
}

fn read_reg_dword(hkey: windows::Win32::System::Registry::HKEY, name: &str) -> Option<u32> {
    let wname = to_wide(name);
    let mut val = 0u32;
    let mut bytes = size_of::<u32>() as u32;
    // SAFETY: `hkey` is valid and `val` is 4 bytes.
    let ok = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(wname.as_ptr()),
            None,
            None,
            Some((&raw mut val).cast()),
            Some(&raw mut bytes),
        )
    };
    ok.is_ok().then_some(val)
}
