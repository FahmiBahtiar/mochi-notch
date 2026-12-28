use std::collections::VecDeque;

pub const HISTORY_CAP: usize = 45;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SystemSubTab {
    #[default]
    Overview = 0,
    Cpu = 1,
    Gpu = 2,
    MemoryDisk = 3,
    Network = 4,
}

impl SystemSubTab {
    pub const ALL: [Self; 5] = [
        Self::Overview,
        Self::Cpu,
        Self::Gpu,
        Self::MemoryDisk,
        Self::Network,
    ];

    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::Cpu,
            2 => Self::Gpu,
            3 => Self::MemoryDisk,
            4 => Self::Network,
            _ => Self::Overview,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CpuTelemetry {
    pub name: String,
    pub vendor: String,
    pub physical_cores: u32,
    pub logical_cores: u32,
    pub base_mhz: Option<u32>,
    pub current_mhz: Option<u32>,
    pub usage_pct: f32,
    pub per_core_pct: Vec<f32>,
    pub processes: u32,
    pub threads: u32,
    pub handles: u32,
    pub uptime_secs: u64,
    pub temp_c: Option<f32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct GpuAdapterTelemetry {
    pub name: String,
    pub vendor: String,
    pub driver_version: String,
    pub is_integrated: bool,
    pub usage_pct: Option<f32>,
    pub vram_used_bytes: u64,
    pub vram_total_bytes: u64,
    pub shared_used_bytes: u64,
    pub shared_total_bytes: u64,
    pub temp_c: Option<f32>,
    pub power_watts: Option<f32>,
    pub core_clock_mhz: Option<u32>,
    pub mem_clock_mhz: Option<u32>,
    pub fan_pct: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MemoryTelemetry {
    pub used_bytes: u64,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub usage_pct: f32,
    pub commit_used_bytes: u64,
    pub commit_limit_bytes: u64,
    pub cached_bytes: u64,
    pub paged_pool_bytes: u64,
    pub non_paged_pool_bytes: u64,
    pub speed_mts: Option<u32>,
    pub form_factor: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DiskVolumeTelemetry {
    pub mount: String,
    pub label: String,
    pub fs: String,
    pub free_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DiskTelemetry {
    pub read_bytes_per_sec: f64,
    pub write_bytes_per_sec: f64,
    pub active_pct: f32,
    pub volumes: Vec<DiskVolumeTelemetry>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct NetworkAdapterTelemetry {
    pub name: String,
    pub description: String,
    pub is_wifi: bool,
    pub ssid: Option<String>,
    pub signal_pct: Option<u8>,
    pub ipv4: Option<String>,
    pub ipv6: Option<String>,
    pub link_speed_mbps: Option<u64>,
    pub rx_bytes_per_sec: f64,
    pub tx_bytes_per_sec: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct BatteryTelemetry {
    pub present: bool,
    pub ac_online: bool,
    pub charging: bool,
    pub percent: u8,
    pub remaining_secs: Option<u32>,
    pub rate_mw: Option<i32>,
    pub capacity_mwh: Option<u32>,
    pub max_capacity_mwh: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SystemSnapshot {
    pub cpu: CpuTelemetry,
    pub gpus: Vec<GpuAdapterTelemetry>,
    pub memory: MemoryTelemetry,
    pub disk: DiskTelemetry,
    pub network: Vec<NetworkAdapterTelemetry>,
    pub total_rx_bytes_per_sec: f64,
    pub total_tx_bytes_per_sec: f64,
    pub battery: Option<BatteryTelemetry>,
}

impl SystemSnapshot {
    pub fn primary_gpu(&self) -> Option<&GpuAdapterTelemetry> {
        self.gpus
            .iter()
            .find(|g| !g.is_integrated)
            .or_else(|| self.gpus.first())
    }

    pub fn primary_gpu_usage_pct(&self) -> f32 {
        self.primary_gpu()
            .and_then(|g| g.usage_pct)
            .unwrap_or(0.0)
            .clamp(0.0, 100.0)
    }
}

#[derive(Debug, Clone)]
pub struct TelemetryHistory {
    pub cpu_pct: VecDeque<f32>,
    pub gpu_pct: VecDeque<f32>,
    pub ram_pct: VecDeque<f32>,
    pub net_rx_mbps: VecDeque<f32>,
    pub net_tx_mbps: VecDeque<f32>,
    pub disk_mbps: VecDeque<f32>,
}

impl Default for TelemetryHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl TelemetryHistory {
    pub fn new() -> Self {
        Self {
            cpu_pct: VecDeque::with_capacity(HISTORY_CAP),
            gpu_pct: VecDeque::with_capacity(HISTORY_CAP),
            ram_pct: VecDeque::with_capacity(HISTORY_CAP),
            net_rx_mbps: VecDeque::with_capacity(HISTORY_CAP),
            net_tx_mbps: VecDeque::with_capacity(HISTORY_CAP),
            disk_mbps: VecDeque::with_capacity(HISTORY_CAP),
        }
    }

    pub fn push(&mut self, snap: &SystemSnapshot) {
        push_ring(&mut self.cpu_pct, clamp_pct(snap.cpu.usage_pct));
        push_ring(&mut self.gpu_pct, clamp_pct(snap.primary_gpu_usage_pct()));
        push_ring(&mut self.ram_pct, clamp_pct(snap.memory.usage_pct));
        let rx_mbps = ((snap.total_rx_bytes_per_sec * 8.0) / 1_000_000.0).max(0.0) as f32;
        let tx_mbps = ((snap.total_tx_bytes_per_sec * 8.0) / 1_000_000.0).max(0.0) as f32;
        let disk_mbps = ((snap.disk.read_bytes_per_sec + snap.disk.write_bytes_per_sec)
            / (1024.0 * 1024.0))
            .max(0.0) as f32;
        push_ring(&mut self.net_rx_mbps, rx_mbps);
        push_ring(&mut self.net_tx_mbps, tx_mbps);
        push_ring(&mut self.disk_mbps, disk_mbps);
    }
}

fn push_ring(buf: &mut VecDeque<f32>, val: f32) {
    if buf.len() >= HISTORY_CAP {
        buf.pop_front();
    }
    buf.push_back(if val.is_finite() { val } else { 0.0 });
}

pub fn clamp_pct(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 100.0)
    } else {
        0.0
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;
    let b = bytes as f64;
    if b >= TB {
        format!("{:.1} TB", b / TB)
    } else if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.0} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_gb_pair(used: u64, total: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    format!("{:.1} / {:.1} GB", used as f64 / GB, total as f64 / GB)
}

pub fn format_rate_bytes(bytes_per_sec: f64) -> String {
    let bps = if bytes_per_sec.is_finite() {
        bytes_per_sec.max(0.0)
    } else {
        0.0
    };
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    if bps >= GB {
        format!("{:.1} GB/s", bps / GB)
    } else if bps >= MB {
        format!("{:.1} MB/s", bps / MB)
    } else if bps >= KB {
        format!("{:.0} KB/s", bps / KB)
    } else {
        format!("{:.0} B/s", bps)
    }
}

pub fn format_mbps(bytes_per_sec: f64) -> String {
    let bps = if bytes_per_sec.is_finite() {
        bytes_per_sec.max(0.0)
    } else {
        0.0
    };
    let bits = bps * 8.0;
    if bits >= 1_000_000_000.0 {
        format!("{:.2} Gbps", bits / 1_000_000_000.0)
    } else if bits >= 1_000_000.0 {
        format!("{:.1} Mbps", bits / 1_000_000.0)
    } else if bits >= 1_000.0 {
        format!("{:.0} Kbps", bits / 1_000.0)
    } else {
        "0 Kbps".to_string()
    }
}

pub fn format_mhz_as_ghz(mhz: u32) -> String {
    format!("{:.2} GHz", f64::from(mhz) / 1000.0)
}

pub fn format_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3600;
    let mins = (secs % 3600) / 60;
    if days > 0 {
        format!("{days}d {hours}h {mins}m")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{mins}m")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_buffer_caps_at_history_cap() {
        let mut hist = TelemetryHistory::default();
        let mut snap = SystemSnapshot::default();
        for i in 0..(HISTORY_CAP + 15) {
            snap.cpu.usage_pct = i as f32;
            hist.push(&snap);
        }
        assert_eq!(hist.cpu_pct.len(), HISTORY_CAP);
        assert_eq!(hist.cpu_pct.front().copied(), Some(15.0));
        assert_eq!(
            hist.cpu_pct.back().copied(),
            Some((HISTORY_CAP + 14) as f32)
        );
    }

    #[test]
    fn primary_gpu_prefers_discrete_adapter() {
        let snap = SystemSnapshot {
            gpus: vec![
                GpuAdapterTelemetry {
                    name: "Intel UHD".to_string(),
                    is_integrated: true,
                    usage_pct: Some(12.0),
                    ..Default::default()
                },
                GpuAdapterTelemetry {
                    name: "NVIDIA RTX".to_string(),
                    is_integrated: false,
                    usage_pct: Some(64.0),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert_eq!(
            snap.primary_gpu().map(|g| g.name.as_str()),
            Some("NVIDIA RTX")
        );
        assert_eq!(snap.primary_gpu_usage_pct(), 64.0);
    }

    #[test]
    fn formatters_handle_units_and_edge_cases() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2 * 1024 * 1024), "2 MB");
        assert_eq!(format_bytes(3 * 1024 * 1024 * 1024), "3.0 GB");
        assert_eq!(format_rate_bytes(f64::NAN), "0 B/s");
        assert_eq!(format_mbps(125_000.0), "1.0 Mbps");
        assert_eq!(format_mhz_as_ghz(3650), "3.65 GHz");
        assert_eq!(format_uptime(90_061), "1d 1h 1m");
    }
}
