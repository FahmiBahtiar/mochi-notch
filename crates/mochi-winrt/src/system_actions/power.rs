use mochi_system::actions::PowerPlan;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::System::Power::{
    ACCESS_SCHEME, PowerEnumerate, PowerGetActiveScheme, PowerSetActiveScheme,
};
use windows_core::GUID;

const GUID_POWER_SAVER: GUID = GUID::from_u128(0xa1841308_3541_4fab_bc81_f71556f20b4a);
const GUID_BALANCED: GUID = GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e);
const GUID_HIGH_PERF: GUID = GUID::from_u128(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c);

fn guid_to_power_plan(g: GUID) -> PowerPlan {
    if g == GUID_POWER_SAVER {
        PowerPlan::PowerSaver
    } else if g == GUID_BALANCED {
        PowerPlan::Balanced
    } else if g == GUID_HIGH_PERF {
        PowerPlan::HighPerformance
    } else {
        PowerPlan::Custom(format!("{g:?}"))
    }
}

fn enumerate_power_schemes() -> Vec<GUID> {
    let mut out = Vec::new();
    let mut idx = 0u32;
    loop {
        let mut guid = GUID::zeroed();
        let mut size = std::mem::size_of::<GUID>() as u32;
        // SAFETY: Enumerating power schemes into stack `guid`.
        let err = unsafe {
            PowerEnumerate(
                None,
                None,
                None,
                ACCESS_SCHEME,
                idx,
                Some((&raw mut guid).cast()),
                &raw mut size,
            )
        };
        if err.0 != 0 {
            break;
        }
        out.push(guid);
        idx += 1;
    }
    out
}

pub(super) fn read_power_plan() -> (PowerPlan, bool) {
    let mut ptr: *mut GUID = std::ptr::null_mut();
    // SAFETY: `PowerGetActiveScheme` allocates a GUID freed with `LocalFree`.
    let err = unsafe { PowerGetActiveScheme(None, &raw mut ptr) };
    if err.0 != 0 || ptr.is_null() {
        return (PowerPlan::Balanced, false);
    }
    // SAFETY: `ptr` is a valid GUID pointer returned by `PowerGetActiveScheme`.
    let active = unsafe { *ptr };
    // SAFETY: `ptr` was allocated by `PowerGetActiveScheme`.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(ptr.cast())));
    }
    let schemes = enumerate_power_schemes();
    (guid_to_power_plan(active), schemes.len() > 1)
}

pub(super) fn cycle_active_power_plan() -> Option<PowerPlan> {
    let mut ptr: *mut GUID = std::ptr::null_mut();
    // SAFETY: `PowerGetActiveScheme` allocates a GUID freed with `LocalFree`.
    if unsafe { PowerGetActiveScheme(None, &raw mut ptr) }.0 != 0 || ptr.is_null() {
        return None;
    }
    // SAFETY: `ptr` is valid.
    let active = unsafe { *ptr };
    // SAFETY: `ptr` was allocated by `PowerGetActiveScheme`.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(ptr.cast())));
    }
    let schemes = enumerate_power_schemes();
    if schemes.len() <= 1 {
        return None;
    }
    let cur_idx = schemes.iter().position(|&g| g == active).unwrap_or(0);
    let next = schemes[(cur_idx + 1) % schemes.len()];
    // SAFETY: Setting active power scheme to an enumerated scheme GUID.
    if unsafe { PowerSetActiveScheme(None, Some(&next)) }.0 == 0 {
        Some(guid_to_power_plan(next))
    } else {
        None
    }
}
