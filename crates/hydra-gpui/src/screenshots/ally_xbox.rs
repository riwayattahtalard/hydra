//! Dev-OS fork: ASUS ROG Ally / ROG Xbox Ally dedicated Xbox button.
//!
//! When enabled on an Ally, Hydra disables Windows' Game Bar controller
//! shortcut (`HKCU\Software\Microsoft\GameBar\UseNexusForGameBarEnabled = 0`)
//! while running, listens for the XInput Guide bit (`0x0400` via
//! `XInputGetStateEx`), and brings Hydra (or Big Picture) to the front instead
//! of Xbox Game Bar.

use serde_json::{Map, Value, json};

pub const PREF_ENABLED: &str = "allyXboxButtonEnabled";
pub const PREF_ACTION: &str = "allyXboxButtonAction";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XboxAction {
    OpenHydra,
    OpenBigPicture,
}

impl XboxAction {
    pub const ALL: [XboxAction; 2] = [XboxAction::OpenHydra, XboxAction::OpenBigPicture];

    pub fn id(self) -> &'static str {
        match self {
            XboxAction::OpenHydra => "openHydra",
            XboxAction::OpenBigPicture => "openBigPicture",
        }
    }

    pub fn parse(value: Option<&Value>) -> XboxAction {
        let id = value.and_then(Value::as_str).unwrap_or("");
        Self::ALL
            .into_iter()
            .find(|a| a.id() == id)
            .unwrap_or(XboxAction::OpenHydra)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XboxButtonConfig {
    pub enabled: bool,
    pub action: XboxAction,
}

impl XboxButtonConfig {
    pub fn from_prefs(prefs: &Map<String, Value>) -> Self {
        Self {
            enabled: prefs
                .get(PREF_ENABLED)
                .and_then(Value::as_bool)
                .unwrap_or(false),
            action: XboxAction::parse(prefs.get(PREF_ACTION)),
        }
    }

    pub fn to_json(self) -> Map<String, Value> {
        Map::from_iter([
            (PREF_ENABLED.to_string(), json!(self.enabled)),
            (PREF_ACTION.to_string(), json!(self.action.id())),
        ])
    }
}

/// True when running on an ASUS ROG Ally / ROG Xbox Ally.
pub fn is_rog_ally() -> bool {
    hydra_capture::screenshot_input::is_rog_ally()
}

/// Runs the configured action when the Xbox button is clicked.
pub fn run(action: XboxAction, cx: &mut gpui::App) {
    log::info!("[ally-xbox] Xbox button -> {action:?}");
    match action {
        XboxAction::OpenHydra => crate::services::deeplink::show_main_window(cx),
        XboxAction::OpenBigPicture => crate::big_picture::open(cx),
    }
}

#[cfg(windows)]
mod game_bar {
    use std::sync::Mutex;
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    const GAME_BAR_KEY: &str = "Software\\Microsoft\\GameBar";
    const VALUE_NAME: &str = "UseNexusForGameBarEnabled";

    /// The `UseNexusForGameBarEnabled` value we found before overriding it
    /// (`Some(None)` = did not exist, `Some(Some(v))` = existed with `v`).
    static SAVED: Mutex<Option<Option<u32>>> = Mutex::new(None);

    pub fn sync(active: bool) {
        let mut saved = SAVED.lock().unwrap_or_else(|e| e.into_inner());
        if active {
            if let Err(error) = apply(&mut saved) {
                log::warn!("[ally-xbox] failed to disable Game Bar Xbox button: {error}");
            }
        } else if let Some(prev) = saved.take()
            && let Err(error) = restore(prev)
        {
            log::warn!("[ally-xbox] failed to restore Game Bar Xbox button: {error}");
        }
    }

    fn apply(saved: &mut Option<Option<u32>>) -> std::io::Result<()> {
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(GAME_BAR_KEY)?;
        let current = key.get_value::<u32, _>(VALUE_NAME).ok();
        if saved.is_none() {
            *saved = Some(current);
        }
        if current != Some(0) {
            key.set_value(VALUE_NAME, &0u32)?;
            log::info!("[ally-xbox] Game Bar Xbox button disabled (was {current:?})");
        }
        Ok(())
    }

    fn restore(previous: Option<u32>) -> std::io::Result<()> {
        let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(
            GAME_BAR_KEY,
            winreg::enums::KEY_READ | winreg::enums::KEY_WRITE,
        )?;
        let current = key.get_value::<u32, _>(VALUE_NAME).ok();
        if current != Some(0) {
            return Ok(());
        }
        match previous {
            Some(0) => {}
            Some(value) => {
                key.set_value(VALUE_NAME, &value)?;
                log::info!("[ally-xbox] Game Bar Xbox button restored to {value}");
            }
            None => {
                let _ = key.delete_value(VALUE_NAME);
                log::info!("[ally-xbox] Game Bar Xbox button override removed");
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod game_bar {
    pub fn sync(_active: bool) {}
}

/// Applies or restores Windows' Game Bar controller shortcut according to the
/// preference (only on ROG Ally devices).
pub fn sync_os_setting(enabled: bool) {
    game_bar::sync(enabled && is_rog_ally());
}

/// Restores Windows' Game Bar controller shortcut when Hydra shuts down.
pub fn on_shutdown() {
    game_bar::sync(false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_defaults_and_parsing() {
        let empty = XboxButtonConfig::from_prefs(&Map::new());
        assert!(!empty.enabled);
        assert_eq!(empty.action, XboxAction::OpenHydra);

        let prefs: Map<String, Value> = serde_json::from_value(json!({
            "allyXboxButtonEnabled": true,
            "allyXboxButtonAction": "openBigPicture"
        }))
        .unwrap();
        let cfg = XboxButtonConfig::from_prefs(&prefs);
        assert!(cfg.enabled);
        assert_eq!(cfg.action, XboxAction::OpenBigPicture);

        let round_trip = XboxButtonConfig::from_prefs(&cfg.to_json());
        assert_eq!(round_trip, cfg);

        let bogus: Map<String, Value> = serde_json::from_value(json!({
            "allyXboxButtonEnabled": true,
            "allyXboxButtonAction": "unknown"
        }))
        .unwrap();
        assert_eq!(
            XboxButtonConfig::from_prefs(&bogus).action,
            XboxAction::OpenHydra
        );
    }
}
