//! Dev-OS fork: the version Windows shows in its installed apps. Only the
//! installer (`packaging/windows/hydra-neo.iss`) writes it, and an update
//! replaces the files without running it, so the app sets it right itself.

/// At startup, once per run. Does nothing for a portable copy or a build
/// that isn't in the installed folder.
#[cfg(windows)]
pub fn refresh() {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE};
    /// The installer's AppId, as Inno Setup names its key.
    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{6B2E3C1A-9F4D-4E8B-A5C7-D3F0E1B2A4C9}_is1";

    if hydra_core::test_mode::skip("the version in Windows' installed apps") {
        return;
    }
    let Some(folder) = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.to_path_buf()))
    else {
        return;
    };
    let version = hydra_core::config::app_version();
    crate::ui_thread::spawn(
        "installed version",
        move || {
            let key = RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey_with_flags(KEY, KEY_QUERY_VALUE | KEY_SET_VALUE)
                .ok()?;
            Some(set(&key, &folder, version))
        },
        move |result, _| match result {
            Some(Ok(true)) => log::info!("Windows now shows version {version}"),
            Some(Err(e)) => log::warn!("The version Windows shows could not be updated: {e}"),
            Some(Ok(false)) | None => {}
        },
    );
}

#[cfg(not(windows))]
pub fn refresh() {}

/// True when the entry was behind. It must be the one of `folder`.
#[cfg(windows)]
fn set(key: &winreg::RegKey, folder: &std::path::Path, version: &str) -> std::io::Result<bool> {
    let installed: String = key.get_value("InstallLocation")?;
    let plain = |path: &str| path.trim_end_matches(['\\', '/']).to_lowercase();
    if plain(&installed) != plain(&folder.to_string_lossy()) {
        return Ok(false);
    }
    let name = format!("Marelle {version}");
    let is =
        |value: &str, wanted: &str| key.get_value::<String, _>(value).is_ok_and(|v| v == wanted);
    if is("DisplayVersion", version) && is("DisplayName", &name) {
        return Ok(false);
    }
    key.set_value("DisplayName", &name)?;
    key.set_value("DisplayVersion", &version)?;
    Ok(true)
}

#[cfg(all(test, windows))]
mod tests {
    use std::path::Path;

    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    #[test]
    fn only_the_installed_copy_changes_its_own_entry() {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let path = format!(r"Software\marelle-test-{}", std::process::id());
        let (key, _) = hkcu.create_subkey(&path).unwrap();
        let put = |name: &str, value: &str| key.set_value(name, &value).unwrap();
        put("InstallLocation", r"C:\Apps\Hydra Neo\");
        put("DisplayName", "Marelle 5.0.6-devos");
        put("DisplayVersion", "5.0.6-devos");
        let read = |name: &str| key.get_value::<String, _>(name).unwrap();

        assert!(!super::set(&key, Path::new(r"C:\portable"), "5.0.9-devos").unwrap());
        assert_eq!(read("DisplayVersion"), "5.0.6-devos");

        let folder = Path::new(r"c:\apps\Hydra Neo");
        assert!(super::set(&key, folder, "5.0.9-devos").unwrap());
        assert_eq!(read("DisplayVersion"), "5.0.9-devos");
        assert_eq!(read("DisplayName"), "Marelle 5.0.9-devos");
        assert!(!super::set(&key, folder, "5.0.9-devos").unwrap());
        hkcu.delete_subkey_all(&path).unwrap();
    }
}
