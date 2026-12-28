use std::collections::HashMap;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::time::{Duration, Instant};

use mochi_system::telemetry::{
    DiskTelemetry, DiskVolumeTelemetry, NetworkAdapterTelemetry, clamp_pct,
};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
    GET_ADAPTERS_ADDRESSES_FLAGS, GetAdaptersAddresses, GetIfTable2, IP_ADAPTER_ADDRESSES_LH,
    MIB_IF_TABLE2,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::NetworkManagement::WiFi::{
    WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO_LIST, WlanEnumInterfaces, WlanFreeMemory,
    WlanOpenHandle, WlanQueryInterface, wlan_interface_state_connected,
    wlan_intf_opcode_current_connection,
};
use windows::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6,
};
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDriveStringsW, GetVolumeInformationW,
};
use windows_core::{GUID, PCWSTR};

use crate::raii::WlanHandleGuard;

const DRIVE_FIXED: u32 = 3;
const IF_TYPE_SOFTWARE_LOOPBACK: u32 = 24;
const IF_TYPE_IEEE80211: u32 = 71;
const META_REFRESH_INTERVAL: Duration = Duration::from_secs(5);
const DISK_META_REFRESH_INTERVAL: Duration = Duration::from_secs(10);

type GuidKey = (u32, u16, u16, [u8; 8]);

fn guid_key(g: &GUID) -> GuidKey {
    (g.data1, g.data2, g.data3, g.data4)
}

/// Parses an ASCII Windows GUID string such as `{12345678-1234-1234-1234-123456789ABC}`
/// (from `IP_ADAPTER_ADDRESSES_LH::AdapterName`) into the exact `(data1, data2, data3, data4)`
/// tuple matching `WLAN_INTERFACE_INFO::InterfaceGuid`.
pub(crate) fn parse_guid_ascii(raw: &[u8]) -> Option<GuidKey> {
    let s = std::str::from_utf8(raw).ok()?.trim();
    let inner = s
        .strip_prefix('{')
        .and_then(|v| v.strip_suffix('}'))
        .unwrap_or(s);
    if inner.len() != 36 {
        return None;
    }
    let b = inner.as_bytes();
    if b[8] != b'-' || b[13] != b'-' || b[18] != b'-' || b[23] != b'-' {
        return None;
    }
    let data1 = u32::from_str_radix(&inner[0..8], 16).ok()?;
    let data2 = u16::from_str_radix(&inner[9..13], 16).ok()?;
    let data3 = u16::from_str_radix(&inner[14..18], 16).ok()?;
    let mut data4 = [0u8; 8];
    data4[0] = u8::from_str_radix(&inner[19..21], 16).ok()?;
    data4[1] = u8::from_str_radix(&inner[21..23], 16).ok()?;
    for i in 0..6 {
        let start = 24 + i * 2;
        data4[2 + i] = u8::from_str_radix(&inner[start..start + 2], 16).ok()?;
    }
    Some((data1, data2, data3, data4))
}

#[derive(Default)]
pub(super) struct NetRateTracker {
    prev_at: Option<Instant>,
    prev_octets: HashMap<u64, (u64, u64)>,
    last_meta_at: Option<Instant>,
    cached_adapters: Vec<RawAdapter>,
    cached_wifi: HashMap<GuidKey, (Option<String>, Option<u8>)>,
    wlan: Option<WlanHandleGuard>,
    wlan_tried: bool,
}

impl NetRateTracker {
    pub(super) fn sample(&mut self) -> (Vec<NetworkAdapterTelemetry>, f64, f64) {
        let now = Instant::now();
        let dt = self
            .prev_at
            .map(|t| now.duration_since(t).as_secs_f64())
            .filter(|&d| d > 0.05);
        self.prev_at = Some(now);

        let octets = read_if_octets();
        let meta_due = self
            .last_meta_at
            .is_none_or(|t| now.duration_since(t) >= META_REFRESH_INTERVAL)
            || octets.len() != self.prev_octets.len();

        if meta_due {
            self.cached_adapters = read_active_adapters();
            if self.cached_adapters.iter().any(|a| a.is_wifi) {
                self.ensure_wlan_handle();
                if let Some(ref wlan) = self.wlan {
                    self.cached_wifi = read_wifi_connections(wlan.raw());
                } else {
                    self.cached_wifi.clear();
                }
            } else {
                self.cached_wifi.clear();
            }
            self.last_meta_at = Some(now);
        }

        let mut out = Vec::with_capacity(self.cached_adapters.len());
        let mut total_rx = 0.0_f64;
        let mut total_tx = 0.0_f64;

        for ad in &self.cached_adapters {
            let (rx_bps, tx_bps) = if let Some(&(cur_in, cur_out)) = octets.get(&ad.luid_val) {
                if let (Some(dt_s), Some(&(prev_in, prev_out))) =
                    (dt, self.prev_octets.get(&ad.luid_val))
                {
                    let d_in = cur_in.saturating_sub(prev_in) as f64;
                    let d_out = cur_out.saturating_sub(prev_out) as f64;
                    (d_in / dt_s, d_out / dt_s)
                } else {
                    (0.0, 0.0)
                }
            } else {
                (0.0, 0.0)
            };
            total_rx += rx_bps;
            total_tx += tx_bps;

            let (ssid, signal_pct) = if ad.is_wifi {
                ad.interface_guid
                    .and_then(|g| self.cached_wifi.get(&g).cloned())
                    .unwrap_or((None, None))
            } else {
                (None, None)
            };

            let mut info = ad.info.clone();
            info.rx_bytes_per_sec = rx_bps;
            info.tx_bytes_per_sec = tx_bps;
            info.ssid = ssid;
            info.signal_pct = signal_pct;
            out.push(info);
        }

        self.prev_octets = octets;
        out.sort_by(|a, b| {
            (b.rx_bytes_per_sec + b.tx_bytes_per_sec)
                .total_cmp(&(a.rx_bytes_per_sec + a.tx_bytes_per_sec))
        });
        (out, total_rx, total_tx)
    }

    fn ensure_wlan_handle(&mut self) {
        if self.wlan.is_some() || self.wlan_tried {
            return;
        }
        self.wlan_tried = true;
        let mut neg_ver = 0u32;
        let mut handle = HANDLE::default();
        // SAFETY: Opening persistent WLAN client handle; closed in `WlanHandleGuard::drop`.
        if unsafe { WlanOpenHandle(2, None, &raw mut neg_ver, &raw mut handle) } == 0
            && !handle.is_invalid()
        {
            self.wlan = Some(WlanHandleGuard(handle));
        }
    }
}

struct RawAdapter {
    luid_val: u64,
    interface_guid: Option<GuidKey>,
    is_wifi: bool,
    info: NetworkAdapterTelemetry,
}

fn read_if_octets() -> HashMap<u64, (u64, u64)> {
    let mut map = HashMap::new();
    let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    // SAFETY: `GetIfTable2` allocates `table_ptr` freed with `FreeMibTable`.
    if unsafe { GetIfTable2(&raw mut table_ptr) }.0 != 0 || table_ptr.is_null() {
        return map;
    }
    // SAFETY: `table_ptr` points to a valid `MIB_IF_TABLE2`.
    let count = unsafe { (*table_ptr).NumEntries } as usize;
    // SAFETY: `Table` has `count` contiguous `MIB_IF_ROW2` entries.
    let rows = unsafe { std::slice::from_raw_parts((*table_ptr).Table.as_ptr(), count) };
    map.reserve(count);
    for row in rows {
        if row.Type == IF_TYPE_SOFTWARE_LOOPBACK {
            continue;
        }
        // SAFETY: Reading `Value` field of `NET_LUID_LH` union.
        let luid_val = unsafe { row.InterfaceLuid.Value };
        map.insert(luid_val, (row.InOctets, row.OutOctets));
    }
    // SAFETY: `table_ptr` was allocated by `GetIfTable2`.
    unsafe { FreeMibTable(table_ptr.cast()) };
    map
}

fn read_active_adapters() -> Vec<RawAdapter> {
    let mut out = Vec::new();
    let mut size = 16 * 1024u32;
    let mut buf = vec![0u8; size as usize];
    let flags = GET_ADAPTERS_ADDRESSES_FLAGS(
        GAA_FLAG_SKIP_ANYCAST.0 | GAA_FLAG_SKIP_MULTICAST.0 | GAA_FLAG_SKIP_DNS_SERVER.0,
    );
    // SAFETY: Querying adapter addresses into `buf`.
    let mut rc = unsafe {
        GetAdaptersAddresses(
            AF_UNSPEC.0 as u32,
            flags,
            None,
            Some(buf.as_mut_ptr().cast()),
            &raw mut size,
        )
    };
    if rc == 111 && size > 0 && size <= 4 * 1024 * 1024 {
        buf.resize(size as usize, 0);
        // SAFETY: Retrying with resized `buf`.
        rc = unsafe {
            GetAdaptersAddresses(
                AF_UNSPEC.0 as u32,
                flags,
                None,
                Some(buf.as_mut_ptr().cast()),
                &raw mut size,
            )
        };
    }
    if rc != 0 {
        return out;
    }

    let mut cur = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    while !cur.is_null() {
        // SAFETY: `cur` points to a valid `IP_ADAPTER_ADDRESSES_LH` inside `buf`.
        let ad = unsafe { &*cur };
        cur = ad.Next;
        if ad.OperStatus != IfOperStatusUp || ad.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
            continue;
        }
        // SAFETY: `FriendlyName` is a NUL-terminated PWSTR when non-null.
        let name = unsafe { ad.FriendlyName.to_string() }.unwrap_or_default();
        // SAFETY: `Description` is a NUL-terminated PWSTR when non-null.
        let description = unsafe { ad.Description.to_string() }.unwrap_or_default();
        let mut ipv4 = None;
        let mut ipv6 = None;
        let mut ua = ad.FirstUnicastAddress;
        while !ua.is_null() {
            // SAFETY: `ua` points to a valid `IP_ADAPTER_UNICAST_ADDRESS_LH`.
            let u = unsafe { &*ua };
            ua = u.Next;
            let sa = u.Address.lpSockaddr;
            if sa.is_null() {
                continue;
            }
            // SAFETY: `sa` points to a valid `SOCKADDR`.
            let family = unsafe { (*sa).sa_family };
            if family == AF_INET && ipv4.is_none() {
                // SAFETY: `sa` is `SOCKADDR_IN` when `sa_family == AF_INET`.
                let sin = unsafe { &*(sa as *const SOCKADDR_IN) };
                // SAFETY: Reading `S_addr` from `IN_ADDR_0`.
                let addr = Ipv4Addr::from(u32::from_be(unsafe { sin.sin_addr.S_un.S_addr }));
                ipv4 = Some(addr.to_string());
            } else if family == AF_INET6 && ipv6.is_none() {
                // SAFETY: `sa` is `SOCKADDR_IN6` when `sa_family == AF_INET6`.
                let sin6 = unsafe { &*(sa as *const SOCKADDR_IN6) };
                // SAFETY: Reading `Byte` from `IN6_ADDR_0`.
                let addr = Ipv6Addr::from(unsafe { sin6.sin6_addr.u.Byte });
                if !addr.is_unicast_link_local() {
                    ipv6 = Some(addr.to_string());
                }
            }
        }
        if ipv4.is_none() && ipv6.is_none() {
            continue;
        }
        let speed_bps = ad.TransmitLinkSpeed.max(ad.ReceiveLinkSpeed);
        let link_speed_mbps = (speed_bps > 0 && speed_bps != u64::MAX)
            .then_some(speed_bps / 1_000_000)
            .filter(|&m| m > 0);
        // SAFETY: Reading `Value` from `NET_LUID_LH`.
        let luid_val = unsafe { ad.Luid.Value };
        // `ad.AdapterName` holds the interface GUID string (`{xxxxxxxx-...}`) matching
        // `WLAN_INTERFACE_INFO::InterfaceGuid` (whereas `ad.NetworkGuid` is the network profile GUID).
        let interface_guid = if !ad.AdapterName.is_null() {
            // SAFETY: `AdapterName` is a NUL-terminated ASCII string inside `buf`.
            let bytes = unsafe { ad.AdapterName.as_bytes() };
            parse_guid_ascii(bytes)
        } else {
            None
        };
        let is_wifi = ad.IfType == IF_TYPE_IEEE80211;
        out.push(RawAdapter {
            luid_val,
            interface_guid,
            is_wifi,
            info: NetworkAdapterTelemetry {
                name,
                description,
                is_wifi,
                ssid: None,
                signal_pct: None,
                ipv4,
                ipv6,
                link_speed_mbps,
                rx_bytes_per_sec: 0.0,
                tx_bytes_per_sec: 0.0,
            },
        });
    }
    out
}

fn read_wifi_connections(handle: HANDLE) -> HashMap<GuidKey, (Option<String>, Option<u8>)> {
    let mut map = HashMap::new();
    let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
    // SAFETY: `handle` is valid and `list_ptr` is freed with `WlanFreeMemory`.
    if unsafe { WlanEnumInterfaces(handle, None, &raw mut list_ptr) } == 0 && !list_ptr.is_null() {
        // SAFETY: `list_ptr` points to a valid `WLAN_INTERFACE_INFO_LIST`.
        let count = unsafe { (*list_ptr).dwNumberOfItems } as usize;
        // SAFETY: `InterfaceInfo` has `count` contiguous elements.
        let infos =
            unsafe { std::slice::from_raw_parts((*list_ptr).InterfaceInfo.as_ptr(), count) };
        for info in infos {
            if info.isState != wlan_interface_state_connected {
                continue;
            }
            let mut data_size = 0u32;
            let mut data_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
            // SAFETY: Querying current connection attributes.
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
                let sig = attrs.wlanAssociationAttributes.wlanSignalQuality.min(100) as u8;
                map.insert(
                    guid_key(&info.InterfaceGuid),
                    ((!ssid.is_empty()).then_some(ssid), Some(sig)),
                );
            }
            if !data_ptr.is_null() {
                // SAFETY: `data_ptr` was allocated by `WlanQueryInterface`.
                unsafe { WlanFreeMemory(data_ptr) };
            }
        }
        // SAFETY: `list_ptr` was allocated by `WlanEnumInterfaces`.
        unsafe { WlanFreeMemory(list_ptr.cast()) };
    }
    map
}

struct CachedDiskVolume {
    mount_wide: Vec<u16>,
    mount: String,
    label: String,
    fs: String,
    free_bytes: u64,
    total_bytes: u64,
}

#[derive(Default)]
pub(super) struct DiskTracker {
    last_meta_at: Option<Instant>,
    last_space_at: Option<Instant>,
    volumes: Vec<CachedDiskVolume>,
}

impl DiskTracker {
    pub(super) fn sample(
        &mut self,
        read_bps: f64,
        write_bps: f64,
        active_pct: f32,
    ) -> DiskTelemetry {
        let now = Instant::now();
        let meta_due = self
            .last_meta_at
            .is_none_or(|t| now.duration_since(t) >= DISK_META_REFRESH_INTERVAL);
        if meta_due {
            self.volumes = enumerate_fixed_volumes();
            self.last_meta_at = Some(now);
            self.last_space_at = Some(now);
        } else if self
            .last_space_at
            .is_none_or(|t| now.duration_since(t) >= META_REFRESH_INTERVAL)
        {
            for vol in &mut self.volumes {
                let mut free_bytes = 0u64;
                let mut total_bytes = 0u64;
                // SAFETY: `vol.mount_wide` is NUL-terminated UTF-16.
                if unsafe {
                    GetDiskFreeSpaceExW(
                        PCWSTR(vol.mount_wide.as_ptr()),
                        Some(&raw mut free_bytes),
                        Some(&raw mut total_bytes),
                        None,
                    )
                }
                .is_ok()
                    && total_bytes > 0
                {
                    vol.free_bytes = free_bytes;
                    vol.total_bytes = total_bytes;
                }
            }
            self.last_space_at = Some(now);
        }

        let volumes = self
            .volumes
            .iter()
            .map(|v| DiskVolumeTelemetry {
                mount: v.mount.clone(),
                label: v.label.clone(),
                fs: v.fs.clone(),
                free_bytes: v.free_bytes,
                total_bytes: v.total_bytes,
            })
            .collect();

        DiskTelemetry {
            read_bytes_per_sec: read_bps.max(0.0),
            write_bytes_per_sec: write_bps.max(0.0),
            active_pct: clamp_pct(active_pct),
            volumes,
        }
    }
}

fn enumerate_fixed_volumes() -> Vec<CachedDiskVolume> {
    let mut buf = [0u16; 512];
    // SAFETY: `buf` has 512 UTF-16 slots.
    let len = unsafe { GetLogicalDriveStringsW(Some(&mut buf)) } as usize;
    let mut volumes = Vec::new();
    if len == 0 || len > buf.len() {
        return volumes;
    }
    let mut start = 0usize;
    while start < len {
        let Some(rel_end) = buf[start..len].iter().position(|&c| c == 0) else {
            break;
        };
        let end = start + rel_end;
        if end == start {
            break;
        }
        // `buf[start..=end]` is already NUL-terminated UTF-16 directly from `GetLogicalDriveStringsW`.
        let wptr = PCWSTR(buf[start..].as_ptr());
        // SAFETY: `wptr` points to a NUL-terminated UTF-16 drive root inside `buf`.
        if unsafe { GetDriveTypeW(wptr) } == DRIVE_FIXED {
            let mut free_bytes = 0u64;
            let mut total_bytes = 0u64;
            // SAFETY: `wptr` is NUL-terminated UTF-16.
            if unsafe {
                GetDiskFreeSpaceExW(
                    wptr,
                    Some(&raw mut free_bytes),
                    Some(&raw mut total_bytes),
                    None,
                )
            }
            .is_ok()
                && total_bytes > 0
            {
                let mut vol_name = [0u16; 128];
                let mut fs_name = [0u16; 64];
                // SAFETY: `wptr` is NUL-terminated UTF-16 and buffers are stack arrays.
                let vol_ok = unsafe {
                    GetVolumeInformationW(
                        wptr,
                        Some(&mut vol_name),
                        None,
                        None,
                        None,
                        Some(&mut fs_name),
                    )
                }
                .is_ok();
                let label = if vol_ok {
                    let n = vol_name
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(vol_name.len());
                    String::from_utf16_lossy(&vol_name[..n]).trim().to_string()
                } else {
                    String::new()
                };
                let fs = if vol_ok {
                    let n = fs_name
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(fs_name.len());
                    String::from_utf16_lossy(&fs_name[..n]).trim().to_string()
                } else {
                    String::new()
                };
                let mount = String::from_utf16_lossy(&buf[start..end])
                    .trim_end_matches('\\')
                    .to_string();
                let mount_wide = buf[start..=end].to_vec();
                volumes.push(CachedDiskVolume {
                    mount_wide,
                    mount,
                    label,
                    fs,
                    free_bytes,
                    total_bytes,
                });
            }
        }
        start = end + 1;
    }
    volumes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_guid_ascii_matches_windows_guid_fields() {
        let g = GUID::from_values(
            0x1234_5678,
            0x9ABC,
            0xDEF0,
            [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88],
        );
        let parsed = parse_guid_ascii(b"{12345678-9abc-def0-1122-334455667788}");
        assert_eq!(parsed, Some(guid_key(&g)));
        assert_eq!(parse_guid_ascii(b"not-a-guid"), None);
    }
}
