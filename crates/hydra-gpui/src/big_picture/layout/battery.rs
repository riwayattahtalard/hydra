//! Dev-OS fork: the header's battery, on a machine that has one.

use std::cell::Cell;
use std::time::{Duration, Instant};

/// How long a reading stands.
const FRESH: Duration = Duration::from_secs(20);

/// The charge in percent and whether it is plugged in; None without a
/// battery.
pub fn charge() -> Option<(u8, bool)> {
    thread_local! {
        static LAST: Cell<Option<(Instant, Option<(u8, bool)>)>> = const { Cell::new(None) };
    }
    LAST.with(|last| match last.get() {
        Some((at, charge)) if at.elapsed() < FRESH => charge,
        _ => {
            let charge = read();
            last.set(Some((Instant::now(), charge)));
            charge
        }
    })
}

#[cfg(windows)]
fn read() -> Option<(u8, bool)> {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    /// BatteryFlag: no system battery.
    const NO_BATTERY: u8 = 128;
    // SAFETY: a plain struct the call fills
    let status = unsafe {
        let mut status: SYSTEM_POWER_STATUS = std::mem::zeroed();
        (GetSystemPowerStatus(&mut status) != 0).then_some(status)?
    };
    // 255: unknown
    if status.BatteryFlag == 255
        || status.BatteryFlag & NO_BATTERY != 0
        || status.BatteryLifePercent > 100
    {
        return None;
    }
    Some((status.BatteryLifePercent, status.ACLineStatus == 1))
}

#[cfg(target_os = "linux")]
fn read() -> Option<(u8, bool)> {
    std::fs::read_dir("/sys/class/power_supply")
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("BAT"))
        })
        .find_map(|path| {
            let text = |name: &str| std::fs::read_to_string(path.join(name)).ok();
            Some((
                text("capacity")?.trim().parse().ok()?,
                text("status").is_some_and(|s| s.trim() != "Discharging"),
            ))
        })
}

#[cfg(not(any(windows, target_os = "linux")))]
fn read() -> Option<(u8, bool)> {
    None
}
