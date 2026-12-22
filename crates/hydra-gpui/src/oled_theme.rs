//! Dev-OS fork: the OLED theme. The plum grounds become true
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

/// The OLED stand-in for a plum ground, if the theme is on.
pub fn map(rgb: u32) -> Option<u32> {
    if !enabled() {
        return None;
    }
    use crate::marelle::{GROUND, PANEL, RAISED, RAISED_HOVER, SINK};
    Some(match rgb {
        GROUND | SINK => 0x000000,
        PANEL => 0x110a14,
        RAISED => 0x1d1322,
        RAISED_HOVER => 0x2a1d31,
        _ => return None,
    })
}
