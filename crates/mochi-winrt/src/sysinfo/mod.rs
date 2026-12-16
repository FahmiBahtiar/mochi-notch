mod cpu_mem;
mod gpu;
mod net_disk;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use mochi_system::telemetry::SystemSnapshot;
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
    PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData,
    PdhGetFormattedCounterArrayW, PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows_core::PCWSTR;

use crate::native::to_wide;

use cpu_mem::{probe_cpu_static, probe_memory_static, sample_battery, sample_cpu_and_memory};
use gpu::{NvmlProbe, probe_dxgi_adapters, sample_gpus};
use net_disk::{NetRateTracker, sample_disk};

pub struct SystemMonitorService {
    active: Arc<(Mutex<bool>, Condvar)>,
    poll_ms: Arc<AtomicU32>,
    snapshot: Arc<Mutex<SystemSnapshot>>,
}

impl SystemMonitorService {
    pub fn start(
        stop: Arc<AtomicBool>,
        on_snapshot: Arc<dyn Fn(SystemSnapshot) + Send + Sync>,
    ) -> Self {
        let active = Arc::new((Mutex::new(false), Condvar::new()));
        let poll_ms = Arc::new(AtomicU32::new(1000));
        let snapshot = Arc::new(Mutex::new(SystemSnapshot::default()));

        let active_bg = Arc::clone(&active);
        let poll_bg = Arc::clone(&poll_ms);
        let snap_bg = Arc::clone(&snapshot);

        std::thread::Builder::new()
            .name("mochi-sysinfo".to_string())
            .stack_size(512 * 1024)
            .spawn(move || {
                run_sysinfo_loop(stop, active_bg, poll_bg, snap_bg, on_snapshot);
            })
            .ok();

        Self {
            active,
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
    let _ = net.sample();
    std::thread::sleep(Duration::from_millis(80));
    sample_once(
        &cpu_static,
        &mem_static,
        &gpu_handles,
        nvml.as_ref(),
        pdh.as_mut(),
        &mut net,
    )
}

fn run_sysinfo_loop(
    stop: Arc<AtomicBool>,
    active: Arc<(Mutex<bool>, Condvar)>,
    poll_ms: Arc<AtomicU32>,
    shared_snap: Arc<Mutex<SystemSnapshot>>,
    on_snapshot: Arc<dyn Fn(SystemSnapshot) + Send + Sync>,
) {
    let mut initialized = false;
    let mut cpu_static = None;
    let mut mem_static = None;
    let mut gpu_handles = Vec::new();
    let mut nvml = None;
    let mut pdh: Option<PdhSampler> = None;
    let mut net = NetRateTracker::default();

    while !stop.load(Ordering::Relaxed) {
        {
            let (lock, cv) = &*active;
            let Ok(guard) = lock.lock() else {
                break;
            };
            let _guard = cv
                .wait_while(guard, |is_on| !*is_on && !stop.load(Ordering::Relaxed))
                .unwrap_or_else(|e| e.into_inner());
        }
        if stop.load(Ordering::Relaxed) {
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
            let snap = sample_once(cs, ms, &gpu_handles, nvml.as_ref(), pdh.as_mut(), &mut net);
            if let Ok(mut guard) = shared_snap.lock() {
                *guard = snap.clone();
            }
            on_snapshot(snap);
        }

        let wait_dur = Duration::from_millis(u64::from(poll_ms.load(Ordering::Relaxed)));
        let (lock, cv) = &*active;
        if let Ok(guard) = lock.lock() {
            let _ = cv.wait_timeout_while(guard, wait_dur, |is_on| {
                *is_on && !stop.load(Ordering::Relaxed)
            });
        }
    }
}

fn sample_once(
    cpu_static: &cpu_mem::CpuStatic,
    mem_static: &cpu_mem::MemoryStatic,
    gpu_handles: &[gpu::GpuAdapterHandle],
    nvml: Option<&NvmlProbe>,
    pdh: Option<&mut PdhSampler>,
    net: &mut NetRateTracker,
) -> SystemSnapshot {
    let (cpu_pct, perf_pct, per_core, gpu_items, disk_read, disk_write, disk_active) =
        if let Some(p) = pdh {
            p.read_all()
        } else {
            (0.0, None, HashMap::new(), Vec::new(), 0.0, 0.0, 0.0)
        };

    let (cpu, memory) = sample_cpu_and_memory(cpu_static, mem_static, cpu_pct, perf_pct, &per_core);
    let gpus = sample_gpus(gpu_handles, &gpu_items, nvml);
    let disk = sample_disk(disk_read, disk_write, disk_active);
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
        &self,
    ) -> (
        f32,
        Option<f32>,
        HashMap<String, f32>,
        Vec<(String, f32)>,
        f64,
        f64,
        f32,
    ) {
        let cpu_total = self.cpu_total.and_then(read_scalar).unwrap_or(0.0) as f32;
        let cpu_perf = self.cpu_perf.and_then(read_scalar).map(|v| v as f32);
        let per_core = self
            .cpu_cores
            .map(|c| read_array(c).into_iter().collect())
            .unwrap_or_default();
        let gpu_items = self.gpu_engines.map(read_array).unwrap_or_default();
        let disk_read = self.disk_read.and_then(read_scalar).unwrap_or(0.0);
        let disk_write = self.disk_write.and_then(read_scalar).unwrap_or(0.0);
        let disk_time = self.disk_time.and_then(read_scalar).unwrap_or(0.0) as f32;
        (
            cpu_total, cpu_perf, per_core, gpu_items, disk_read, disk_write, disk_time,
        )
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

fn read_array(counter: PDH_HCOUNTER) -> Vec<(String, f32)> {
    let mut buf_size = 0u32;
    let mut item_count = 0u32;
    // SAFETY: Querying required buffer size for PDH counter array.
    let rc = unsafe {
        PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &raw mut buf_size,
            &raw mut item_count,
            None,
        )
    };
    if rc != PDH_MORE_DATA || buf_size == 0 || buf_size > 4 * 1024 * 1024 {
        return Vec::new();
    }
    let mut buf = vec![0u8; buf_size as usize];
    // SAFETY: `buf` has `buf_size` bytes capacity.
    let rc2 = unsafe {
        PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &raw mut buf_size,
            &raw mut item_count,
            Some(buf.as_mut_ptr().cast()),
        )
    };
    if rc2 != 0 || item_count == 0 {
        return Vec::new();
    }
    let max_items =
        (buf.len() / std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>()).min(item_count as usize);
    // SAFETY: `buf` holds `max_items` `PDH_FMT_COUNTERVALUE_ITEM_W` structs.
    let items = unsafe {
        std::slice::from_raw_parts(
            buf.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(),
            max_items,
        )
    };
    let mut out = Vec::with_capacity(max_items);
    for item in items {
        if item.FmtValue.CStatus > 1 || item.szName.is_null() {
            continue;
        }
        // SAFETY: `szName` points to a NUL-terminated UTF-16 string inside `buf`.
        let name = unsafe { item.szName.to_string() }
            .unwrap_or_default()
            .to_ascii_lowercase();
        // SAFETY: `PDH_FMT_DOUBLE` populates `doubleValue`.
        let val = unsafe { item.FmtValue.Anonymous.doubleValue };
        if val.is_finite() {
            out.push((name, val as f32));
        }
    }
    out
}
