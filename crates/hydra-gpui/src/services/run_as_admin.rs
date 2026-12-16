//! Dev-OS fork: the "run Hydra as administrator" setting. Games that run
//! elevated refuse the overlay (and the FPS counter) unless Hydra is
//! elevated too. The setting is a marker file in the data folder, read at
//! startup before the database opens.

use std::path::PathBuf;

const MARKER: &str = "run-as-admin";

fn marker() -> Option<PathBuf> {
    hydra_db::paths::native_user_data().map(|dir| dir.join(MARKER))
}

pub fn enabled() -> bool {
    marker().is_some_and(|path| path.exists())
}

pub fn set(on: bool) {
    let Some(path) = marker() else { return };
    let result = if on {
        std::fs::write(&path, b"1")
    } else {
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    };
    if let Err(error) = result {
        log::warn!("[run-as-admin] could not save the setting: {error}");
    }
}

#[cfg(windows)]
pub fn is_elevated() -> bool {
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}

#[cfg(not(windows))]
pub fn is_elevated() -> bool {
    true
}

/// With the setting on and Hydra not elevated, starts an elevated copy (the
/// UAC prompt) and returns true: the caller then exits. A refused prompt
/// returns false and this run goes on unelevated.
#[cfg(windows)]
pub fn relaunch_if_needed(args: &[String]) -> bool {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    if !enabled() || is_elevated() || args.iter().any(|a| a == "--no-elevate") {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let params = args
        .iter()
        .map(|a| format!("\"{}\"", a.replace('"', "\\\"")))
        .chain(Some("--no-elevate".to_string()))
        .collect::<Vec<_>>()
        .join(" ");
    let (verb, file, params) = (wide("runas"), wide(&exe.to_string_lossy()), wide(&params));
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    result as isize > 32
}

#[cfg(not(windows))]
pub fn relaunch_if_needed(_: &[String]) -> bool {
    false
}
