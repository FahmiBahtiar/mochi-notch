mod cpu_mem;
mod gpu;
mod net_disk;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use mochi_system::telemetry::{SystemSnapshot, clamp_pct};
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
    PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData,
    PdhGetFormattedCounterArrayW, PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows_core::PCWSTR;

use crate::native::to_wide;

use cpu_mem::{probe_cpu_static, probe_memory_static, sample_battery, sample_cpu_and_memory};
use gpu::{GpuAdapterHandle, NvmlProbe, probe_dxgi_adapters, sample_gpus};
use net_disk::{DiskTracker, NetRateTracker};

pub struct SystemMonitorService {
    active: Arc<(Mutex<bool>, Condvar)>,
    local_stop: Arc<AtomicBool>,
    poll_ms: Arc<AtomicU32>,
    snapshot: Arc<Mutex<SystemSnapshot>>,
}

impl SystemMonitorService {
    pub fn start(
        stop: Arc<AtomicBool>,
        on_snapshot: Arc<dyn Fn(SystemSnapshot) + Send + Sync>,
    ) -> Self {
        let active = Arc::new((Mutex::new(false), Condvar::new()));
        let local_stop = Arc::new(AtomicBool::new(false));
        let poll_ms = Arc::new(AtomicU32::new(1000));
        let snapshot = Arc::new(Mutex::new(SystemSnapshot::default()));

        let active_bg = Arc::clone(&active);
        let local_stop_bg = Arc::clone(&local_stop);
        let poll_bg = Arc::clone(&poll_ms);
        let snap_bg = Arc::clone(&snapshot);

        std::thread::Builder::new()
            .name("mochi-sysinfo".to_string())
            .stack_size(512 * 1024)
            .spawn(move || {
                run_sysinfo_loop(
                    stop,
                    local_stop_bg,
                    active_bg,
                    poll_bg,
                    snap_bg,
                    on_snapshot,
                );
            })
            .ok();

        Self {
            active,
            local_stop,
            poll_ms,
            snapshot,
        }
    }

    pub fn set_active(&self, is_active: bool) {
        let (lock, cv) = &*self.active;
        if let Ok(mut guard) = lock.lock()
            && *guard != is_active
        {
            *guard = is_active;
            if is_active {
                cv.notify_one();
            }
        }
    }

    pub fn set_poll_ms(&self, ms: i32) {
        self.poll_ms
            .store(ms.clamp(500, 5000) as u32, Ordering::Relaxed);
    }

    pub fn refresh_now(&self) {
        let (_, cv) = &*self.active;
        cv.notify_one();
    }

    pub fn snapshot(&self) -> SystemSnapshot {
        self.snapshot.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

impl Drop for SystemMonitorService {
    fn drop(&mut self) {
        self.local_stop.store(true, Ordering::Relaxed);
        let (lock, cv) = &*self.active;
        if let Ok(_g) = lock.lock() {
            cv.notify_all();
        }
    }
}

pub fn probe_snapshot_once() -> SystemSnapshot {
    let cpu_static = probe_cpu_static();
    let mem_static = probe_memory_static();
    let gpu_handles = probe_dxgi_adapters();
    let nvml = NvmlProbe::try_load();
    let mut pdh = PdhSampler::open();
    if let Some(ref mut p) = pdh {
        p.collect();
        std::thread::sleep(Duration::from_millis(120));
        p.collect();
    }
    let mut net = NetRateTracker::default();
    let mut disk = DiskTracker::default();
    let _ = net.sample();
    std::thread::sleep(Duration::from_millis(80));
    sample_once(
        &cpu_static,
        &mem_static,
        &gpu_handles,
        nvml.as_ref(),
        pdh.as_mut(),
        &mut net,
        &mut disk,
    )
}

fn run_sysinfo_loop(
    stop: Arc<AtomicBool>,
    local_stop: Arc<AtomicBool>,
    active: Arc<(Mutex<bool>, Condvar)>,
    poll_ms: Arc<AtomicU32>,
    shared_snap: Arc<Mutex<SystemSnapshot>>,
    on_snapshot: Arc<dyn Fn(SystemSnapshot) + Send + Sync>,
) {
    let is_stopped = || stop.load(Ordering::Relaxed) || local_stop.load(Ordering::Relaxed);

    let mut initialized = false;
    let mut cpu_static = None;
    let mut mem_static = None;
    let mut gpu_handles = Vec::new();
    let mut nvml = None;
    let mut pdh: Option<PdhSampler> = None;
    let mut net = NetRateTracker::default();
    let mut disk = DiskTracker::default();

    while !is_stopped() {
        {
            let (lock, cv) = &*active;
            let Ok(guard) = lock.lock() else {
                break;
            };
            let _guard = cv
                .wait_while(guard, |is_on| !*is_on && !is_stopped())
                .unwrap_or_else(|e| e.into_inner());
        }
        if is_stopped() {
            break;
        }

        if !initialized {
            initialized = true;
            cpu_static = Some(probe_cpu_static());
            mem_static = Some(probe_memory_static());
            gpu_handles = probe_dxgi_adapters();
            nvml = NvmlProbe::try_load();
            pdh = PdhSampler::open();
            if let Some(ref mut p) = pdh {
                p.collect();
            }
            let _ = net.sample();
            std::thread::sleep(Duration::from_millis(150));
        }

        if let (Some(cs), Some(ms)) = (cpu_static.as_ref(), mem_static.as_ref()) {
            if let Some(ref mut p) = pdh {
                p.collect();
            }
            let snap = sample_once(
                cs,
                ms,
                &gpu_handles,
                nvml.as_ref(),
                pdh.as_mut(),
                &mut net,
                &mut disk,
            );
            if let Ok(mut guard) = shared_snap.lock() {
                *guard = snap.clone();
            }
            on_snapshot(snap);
        }

        let wait_dur = Duration::from_millis(u64::from(poll_ms.load(Ordering::Relaxed)));
        let (lock, cv) = &*active;
        if let Ok(guard) = lock.lock() {
            let _ = cv.wait_timeout_while(guard, wait_dur, |is_on| *is_on && !is_stopped());
        }
    }
}

fn sample_once(
    cpu_static: &cpu_mem::CpuStatic,
    mem_static: &cpu_mem::MemoryStatic,
    gpu_handles: &[GpuAdapterHandle],
    nvml: Option<&NvmlProbe>,
    pdh: Option<&mut PdhSampler>,
    net: &mut NetRateTracker,
    disk_tracker: &mut DiskTracker,
) -> SystemSnapshot {
    let (cpu_pct, perf_pct, per_core, gpu_usage, disk_read, disk_write, disk_active) =
        if let Some(p) = pdh {
            p.read_all(gpu_handles)
        } else {
            (
                0.0,
                None,
                Vec::new(),
                vec![None; gpu_handles.len()],
                0.0,
                0.0,
                0.0,
            )
        };

    let (cpu, memory) = sample_cpu_and_memory(cpu_static, mem_static, cpu_pct, perf_pct, per_core);
    let gpus = sample_gpus(gpu_handles, &gpu_usage, nvml);
    let disk = disk_tracker.sample(disk_read, disk_write, disk_active);
    let (network, total_rx_bytes_per_sec, total_tx_bytes_per_sec) = net.sample();
    let battery = sample_battery();

    SystemSnapshot {
        cpu,
        gpus,
        memory,
        disk,
        network,
        total_rx_bytes_per_sec,
        total_tx_bytes_per_sec,
        battery,
    }
}

struct PdhSampler {
    query: PDH_HQUERY,
    cpu_total: Option<PDH_HCOUNTER>,
    cpu_perf: Option<PDH_HCOUNTER>,
    cpu_cores: Option<PDH_HCOUNTER>,
    gpu_engines: Option<PDH_HCOUNTER>,
    disk_read: Option<PDH_HCOUNTER>,
    disk_write: Option<PDH_HCOUNTER>,
    disk_time: Option<PDH_HCOUNTER>,
    scratch: Vec<u8>,
}

impl PdhSampler {
    fn open() -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        // SAFETY: Opening local PDH query; closed in `Drop`.
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &raw mut query) } != 0 || query.is_invalid() {
            return None;
        }
        let cpu_total = add_counter(
            query,
            "\\Processor Information(_Total)\\% Processor Utility",
        )
        .or_else(|| add_counter(query, "\\Processor(_Total)\\% Processor Time"));
        let cpu_perf = add_counter(
            query,
            "\\Processor Information(_Total)\\% Processor Performance",
        );
        let cpu_cores = add_counter(query, "\\Processor Information(*)\\% Processor Utility");
        let gpu_engines = add_counter(query, "\\GPU Engine(*)\\Utilization Percentage");
        let disk_read = add_counter(query, "\\PhysicalDisk(_Total)\\Disk Read Bytes/sec");
        let disk_write = add_counter(query, "\\PhysicalDisk(_Total)\\Disk Write Bytes/sec");
        let disk_time = add_counter(query, "\\PhysicalDisk(_Total)\\% Disk Time");

        Some(Self {
            query,
            cpu_total,
            cpu_perf,
            cpu_cores,
            gpu_engines,
            disk_read,
            disk_write,
            disk_time,
            scratch: Vec::new(),
        })
    }

    fn collect(&mut self) {
        // SAFETY: `self.query` is a valid open PDH query.
        unsafe {
            let _ = PdhCollectQueryData(self.query);
        }
    }

    #[allow(clippy::type_complexity)]
    fn read_all(
        &mut self,
        gpu_handles: &[GpuAdapterHandle],
    ) -> (f32, Option<f32>, Vec<f32>, Vec<Option<f32>>, f64, f64, f32) {
        let cpu_total = self.cpu_total.and_then(read_scalar).unwrap_or(0.0) as f32;
        let cpu_perf = self.cpu_perf.and_then(read_scalar).map(|v| v as f32);
        let per_core = self
            .cpu_cores
            .map(|c| self.read_per_core(c))
            .unwrap_or_default();
        let gpu_usage = self
            .gpu_engines
            .map(|c| self.read_gpu_usage(c, gpu_handles))
            .unwrap_or_else(|| vec![None; gpu_handles.len()]);
        let disk_read = self.disk_read.and_then(read_scalar).unwrap_or(0.0);
        let disk_write = self.disk_write.and_then(read_scalar).unwrap_or(0.0);
        let disk_time = self.disk_time.and_then(read_scalar).unwrap_or(0.0) as f32;
        (
            cpu_total, cpu_perf, per_core, gpu_usage, disk_read, disk_write, disk_time,
        )
    }

    /// Fills `self.scratch` with `PDH_FMT_COUNTERVALUE_ITEM_W` records and returns
    /// the number of valid items stored at the start of `self.scratch`.
    fn fill_counter_array(&mut self, counter: PDH_HCOUNTER) -> usize {
        let mut buf_size = self.scratch.len() as u32;
        let mut item_count = 0u32;
        let rc = if buf_size > 0 {
            // SAFETY: `self.scratch` has `buf_size` bytes capacity.
            unsafe {
                PdhGetFormattedCounterArrayW(
                    counter,
                    PDH_FMT_DOUBLE,
                    &raw mut buf_size,
                    &raw mut item_count,
                    Some(self.scratch.as_mut_ptr().cast()),
                )
            }
        } else {
            // SAFETY: Querying required buffer size for PDH counter array.
            unsafe {
                PdhGetFormattedCounterArrayW(
                    counter,
                    PDH_FMT_DOUBLE,
                    &raw mut buf_size,
                    &raw mut item_count,
                    None,
                )
            }
        };
        let final_rc = if rc == PDH_MORE_DATA && buf_size > 0 && buf_size <= 4 * 1024 * 1024 {
            self.scratch.resize(buf_size as usize, 0);
            // SAFETY: `self.scratch` was resized to `buf_size` bytes.
            unsafe {
                PdhGetFormattedCounterArrayW(
                    counter,
                    PDH_FMT_DOUBLE,
                    &raw mut buf_size,
                    &raw mut item_count,
                    Some(self.scratch.as_mut_ptr().cast()),
                )
            }
        } else {
            rc
        };
        if final_rc != 0 || item_count == 0 {
            return 0;
        }
        (self.scratch.len() / std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>())
            .min(item_count as usize)
    }

    fn read_per_core(&mut self, counter: PDH_HCOUNTER) -> Vec<f32> {
        let count = self.fill_counter_array(counter);
        if count == 0 {
            return Vec::new();
        }
        // SAFETY: `self.scratch` holds `count` `PDH_FMT_COUNTERVALUE_ITEM_W` items.
        let items = unsafe {
            std::slice::from_raw_parts(
                self.scratch.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(),
                count,
            )
        };
        let mut cores: Vec<(u32, f32)> = Vec::with_capacity(count);
        for item in items {
            if item.FmtValue.CStatus > 1 || item.szName.is_null() {
                continue;
            }
            // SAFETY: `szName` is a NUL-terminated UTF-16 string inside `self.scratch`.
            let wide = unsafe { item.szName.as_wide() };
            let Some(key) = parse_core_instance_utf16(wide) else {
                continue;
            };
            // SAFETY: `PDH_FMT_DOUBLE` populates `doubleValue`.
            let val = unsafe { item.FmtValue.Anonymous.doubleValue };
            if val.is_finite() {
                cores.push((key, clamp_pct(val as f32)));
            }
        }
        cores.sort_by_key(|&(k, _)| k);
        cores.into_iter().map(|(_, v)| v).collect()
    }

    fn read_gpu_usage(
        &mut self,
        counter: PDH_HCOUNTER,
        gpu_handles: &[GpuAdapterHandle],
    ) -> Vec<Option<f32>> {
        if gpu_handles.is_empty() {
            return Vec::new();
        }
        let count = self.fill_counter_array(counter);
        if count == 0 {
            return vec![None; gpu_handles.len()];
        }
        // SAFETY: `self.scratch` holds `count` `PDH_FMT_COUNTERVALUE_ITEM_W` items.
        let items = unsafe {
            std::slice::from_raw_parts(
                self.scratch.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(),
                count,
            )
        };
        // Per-GPU accumulator of `(engine_hash, utilization_sum)` — tiny Vec avoids HashMap & String allocs.
        let mut per_gpu: Vec<(bool, Vec<(u64, f32)>)> =
            vec![(false, Vec::with_capacity(8)); gpu_handles.len()];

        for item in items {
            if item.FmtValue.CStatus > 1 || item.szName.is_null() {
                continue;
            }
            // SAFETY: `PDH_FMT_DOUBLE` populates `doubleValue`.
            let val = unsafe { item.FmtValue.Anonymous.doubleValue };
            if !val.is_finite() {
                continue;
            }
            let val_f32 = (val as f32).max(0.0);
            // SAFETY: `szName` is a NUL-terminated UTF-16 string inside `self.scratch`.
            let wide = unsafe { item.szName.as_wide() };
            for (g_idx, h) in gpu_handles.iter().enumerate() {
                if contains_ascii_ci_utf16(wide, h.luid_tag.as_bytes())
                    || contains_ascii_ci_utf16(wide, h.alt_tag.as_bytes())
                {
                    let eng_hash = extract_engtype_hash_utf16(wide);
                    let entry = &mut per_gpu[g_idx];
                    entry.0 = true;
                    if let Some((_, sum)) = entry.1.iter_mut().find(|(k, _)| *k == eng_hash) {
                        *sum += val_f32;
                    } else {
                        entry.1.push((eng_hash, val_f32));
                    }
                    break;
                }
            }
        }

        per_gpu
            .into_iter()
            .map(|(matched, engines)| {
                if !matched {
                    Some(0.0)
                } else {
                    let peak = engines.into_iter().map(|(_, v)| v).fold(0.0_f32, f32::max);
                    Some(clamp_pct(peak))
                }
            })
            .collect()
    }
}

impl Drop for PdhSampler {
    fn drop(&mut self) {
        if !self.query.is_invalid() {
            // SAFETY: `self.query` was opened by `PdhOpenQueryW`.
            unsafe {
                let _ = PdhCloseQuery(self.query);
            }
        }
    }
}

/// Parses `"<group>,<core>"` directly from UTF-16 digits without heap allocation.
/// Automatically skips `"_Total"` and `"0,_Total"` regardless of casing.
fn parse_core_instance_utf16(wide: &[u16]) -> Option<u32> {
    let comma = wide.iter().position(|&c| c == u16::from(b','))?;
    let g = parse_u32_utf16(&wide[..comma])?;
    let c = parse_u32_utf16(&wide[comma + 1..])?;
    g.checked_mul(1024)?.checked_add(c)
}

fn parse_u32_utf16(slice: &[u16]) -> Option<u32> {
    let mut start = 0;
    let mut end = slice.len();
    while start < end && slice[start] == u16::from(b' ') {
        start += 1;
    }
    while end > start && slice[end - 1] == u16::from(b' ') {
        end -= 1;
    }
    if start == end {
        return None;
    }
    let mut n = 0u32;
    for &ch in &slice[start..end] {
        if !(u16::from(b'0')..=u16::from(b'9')).contains(&ch) {
            return None;
        }
        n = n
            .checked_mul(10)?
            .checked_add(u32::from(ch - u16::from(b'0')))?;
    }
    Some(n)
}

fn contains_ascii_ci_utf16(haystack: &[u16], needle_lower: &[u8]) -> bool {
    let n = needle_lower.len();
    if n == 0 || haystack.len() < n {
        return false;
    }
    haystack.windows(n).any(|win| {
        win.iter()
            .zip(needle_lower.iter())
            .all(|(&w, &b)| w <= 0x7F && (w as u8).to_ascii_lowercase() == b)
    })
}

/// Computes a deterministic 64-bit FNV-1a hash of the ASCII-lowercased substring
/// following `engtype_` in a PDH GPU Engine instance name (defaulting to `"3d"`).
fn extract_engtype_hash_utf16(wide: &[u16]) -> u64 {
    const NEEDLE: &[u8] = b"engtype_";
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    if let Some(pos) = wide.windows(NEEDLE.len()).position(|win| {
        win.iter()
            .zip(NEEDLE.iter())
            .all(|(&w, &b)| w <= 0x7F && (w as u8).to_ascii_lowercase() == b)
    }) {
        for &w in &wide[pos + NEEDLE.len()..] {
            let b = if w <= 0x7F {
                (w as u8).to_ascii_lowercase()
            } else {
                (w & 0xFF) as u8
            };
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        return hash;
    }
    for &b in b"3d" {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn add_counter(query: PDH_HQUERY, path: &str) -> Option<PDH_HCOUNTER> {
    let wide = to_wide(path);
    let mut counter = PDH_HCOUNTER::default();
    // SAFETY: `query` is valid and `wide` is NUL-terminated UTF-16.
    let rc = unsafe { PdhAddEnglishCounterW(query, PCWSTR(wide.as_ptr()), 0, &raw mut counter) };
    (rc == 0 && !counter.is_invalid()).then_some(counter)
}

fn read_scalar(counter: PDH_HCOUNTER) -> Option<f64> {
    let mut val = PDH_FMT_COUNTERVALUE::default();
    // SAFETY: `counter` is valid and `val` is a stack local.
    let rc = unsafe { PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, None, &raw mut val) };
    if rc != 0 || val.CStatus > 1 {
        return None;
    }
    // SAFETY: `PDH_FMT_DOUBLE` populates `doubleValue`.
    let d = unsafe { val.Anonymous.doubleValue };
    d.is_finite().then_some(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdh_utf16_parsers_handle_cores_totals_and_gpu_engines() {
        let to_u16 = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        assert_eq!(parse_core_instance_utf16(&to_u16("0,3")), Some(3));
        assert_eq!(parse_core_instance_utf16(&to_u16("1, 2")), Some(1026));
        assert_eq!(parse_core_instance_utf16(&to_u16("_Total")), None);
        assert_eq!(parse_core_instance_utf16(&to_u16("0,_Total")), None);
        assert_eq!(parse_core_instance_utf16(&to_u16("0,_total")), None);

        let gpu_inst = to_u16("pid_1234_luid_0x00000000_0x00012ABC_phys_0_eng_0_engtype_3D");
        assert!(contains_ascii_ci_utf16(
            &gpu_inst,
            b"luid_0x00000000_0x00012abc"
        ));
        let eng_3d = extract_engtype_hash_utf16(&gpu_inst);
        let eng_default = extract_engtype_hash_utf16(&to_u16("pid_1234_luid_0x0_0x1"));
        assert_eq!(eng_3d, eng_default);
        let eng_copy = extract_engtype_hash_utf16(&to_u16("pid_1234_engtype_Copy"));
        assert_ne!(eng_3d, eng_copy);
    }
}
