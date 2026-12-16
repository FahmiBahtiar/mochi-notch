use std::collections::HashMap;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::time::Instant;

use mochi_system::telemetry::{
    DiskTelemetry, DiskVolumeTelemetry, NetworkAdapterTelemetry, clamp_pct,
};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GAA_FLAG_INCLUDE_PREFIX, GET_ADAPTERS_ADDRESSES_FLAGS, GetAdaptersAddresses,
    GetIfTable2, IP_ADAPTER_ADDRESSES_LH, MIB_IF_TABLE2,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::NetworkManagement::WiFi::{
    WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO_LIST, WlanCloseHandle, WlanEnumInterfaces,
    WlanFreeMemory, WlanOpenHandle, WlanQueryInterface, wlan_interface_state_connected,
    wlan_intf_opcode_current_connection,
};
use windows::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6,
};
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDriveStringsW, GetVolumeInformationW,
};
use windows_core::PCWSTR;

use crate::native::to_wide;

const DRIVE_FIXED: u32 = 3;
const IF_TYPE_SOFTWARE_LOOPBACK: u32 = 24;
const IF_TYPE_IEEE80211: u32 = 71;

#[derive(Default)]
pub(super) struct NetRateTracker {
    prev_at: Option<Instant>,
    prev_octets: HashMap<u64, (u64, u64)>,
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
        let wifi_map = read_wifi_connections();
        let adapters = read_active_adapters();

        let mut out = Vec::new();
        let mut total_rx = 0.0_f64;
        let mut total_tx = 0.0_f64;

        for mut ad in adapters {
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
                wifi_map
                    .get(&ad.guid_bytes)
                    .cloned()
                    .unwrap_or((None, None))
            } else {
                (None, None)
            };

            ad.info.rx_bytes_per_sec = rx_bps;
            ad.info.tx_bytes_per_sec = tx_bps;
            ad.info.ssid = ssid;
            ad.info.signal_pct = signal_pct;
            out.push(ad.info);
        }

        self.prev_octets = octets;
        out.sort_by(|a, b| {
            (b.rx_bytes_per_sec + b.tx_bytes_per_sec)
                .partial_cmp(&(a.rx_bytes_per_sec + a.tx_bytes_per_sec))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        (out, total_rx, total_tx)
    }
}

struct RawAdapter {
    luid_val: u64,
    guid_bytes: [u8; 16],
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
    let flags = GET_ADAPTERS_ADDRESSES_FLAGS(GAA_FLAG_INCLUDE_PREFIX.0);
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
        // SAFETY: `FriendlyName` and `Description` are NUL-terminated PWSTRs when non-null.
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
        let guid_bytes = ad.NetworkGuid.to_u128().to_le_bytes();
        let is_wifi = ad.IfType == IF_TYPE_IEEE80211;
        out.push(RawAdapter {
            luid_val,
            guid_bytes,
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

fn read_wifi_connections() -> HashMap<[u8; 16], (Option<String>, Option<u8>)> {
    let mut map = HashMap::new();
    let mut neg_ver = 0u32;
    let mut handle = HANDLE::default();
    // SAFETY: Opening WLAN client handle; closed before returning.
    if unsafe { WlanOpenHandle(2, None, &raw mut neg_ver, &raw mut handle) } != 0 {
        return map;
    }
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
                    info.InterfaceGuid.to_u128().to_le_bytes(),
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
    // SAFETY: `handle` is valid.
    unsafe {
        let _ = WlanCloseHandle(handle, None);
    }
    map
}

pub(super) fn sample_disk(read_bps: f64, write_bps: f64, active_pct: f32) -> DiskTelemetry {
    let mut buf = vec![0u16; 512];
    // SAFETY: `buf` has 512 UTF-16 slots.
    let len = unsafe { GetLogicalDriveStringsW(Some(&mut buf)) } as usize;
    let mut volumes = Vec::new();
    if len > 0 && len <= buf.len() {
        for slice in buf[..len].split(|&c| c == 0) {
            if slice.is_empty() {
                continue;
            }
            let mount = String::from_utf16_lossy(slice);
            let wmount = to_wide(&mount);
            // SAFETY: `wmount` is NUL-terminated UTF-16.
            if unsafe { GetDriveTypeW(PCWSTR(wmount.as_ptr())) } != DRIVE_FIXED {
                continue;
            }
            let mut free_bytes = 0u64;
            let mut total_bytes = 0u64;
            // SAFETY: `wmount` is NUL-terminated UTF-16.
            if unsafe {
                GetDiskFreeSpaceExW(
                    PCWSTR(wmount.as_ptr()),
                    Some(&raw mut free_bytes),
                    Some(&raw mut total_bytes),
                    None,
                )
            }
            .is_err()
                || total_bytes == 0
            {
                continue;
            }
            let mut vol_name = [0u16; 128];
            let mut fs_name = [0u16; 64];
            // SAFETY: `wmount` is NUL-terminated UTF-16 and buffers are stack arrays.
            let vol_ok = unsafe {
                GetVolumeInformationW(
                    PCWSTR(wmount.as_ptr()),
                    Some(&mut vol_name),
                    None,
                    None,
                    None,
                    Some(&mut fs_name),
                )
            }
            .is_ok();
            let label = if vol_ok {
                let end = vol_name
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(vol_name.len());
                String::from_utf16_lossy(&vol_name[..end])
                    .trim()
                    .to_string()
            } else {
                String::new()
            };
            let fs = if vol_ok {
                let end = fs_name
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(fs_name.len());
                String::from_utf16_lossy(&fs_name[..end]).trim().to_string()
            } else {
                String::new()
            };
            volumes.push(DiskVolumeTelemetry {
                mount: mount.trim_end_matches('\\').to_string(),
                label,
                fs,
                free_bytes,
                total_bytes,
            });
        }
    }
    DiskTelemetry {
        read_bytes_per_sec: read_bps.max(0.0),
        write_bytes_per_sec: write_bps.max(0.0),
        active_pct: clamp_pct(active_pct),
        volumes,
    }
}
