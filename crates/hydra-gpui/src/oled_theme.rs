//! Dev-OS fork: RecompLauncher's OLED theme. The graphite grounds become true
//! black (cheaper on the ROG Ally's OLED-like panels), behind the
//! `oledThemeEnabled` setting, applied at startup and when it changes.

use std::sync::atomic::{AtomicBool, Ordering};

pub const PREF: &str = "oledThemeEnabled";

static ON: AtomicBool = AtomicBool::new(false);

pub fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

pub fn set(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

/// Reads the setting (call once the database is open).
pub fn sync() {
    set(crate::services::prefs::get()
        .get(PREF)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false));
}

/// The OLED stand-in for a navy ground, if the theme is on.
pub fn map(rgb: u32) -> Option<u32> {
    if !enabled() {
        return None;
    }
    Some(match rgb {
        0x121316 => 0x000000,
        0x0d0e10 => 0x000000,
        0x1b1d22 => 0x0b0b0d,
        0x22252b => 0x131417,
        0x262931 => 0x1c1e22,
        _ => return None,
    })
}
