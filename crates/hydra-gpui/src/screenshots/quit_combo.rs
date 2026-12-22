//! Dev-OS fork: the 4.x universal shortcut that closes the running games
//! (View+Menu on the pad, or Ctrl+Shift+Q), behind the Big Picture setting
//! `bigPictureQuitComboEnabled` (on by default).

pub const PREF: &str = "bigPictureQuitComboEnabled";

pub fn enabled() -> bool {
    crate::services::prefs::get()
        .get(PREF)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true)
}

pub fn start() {
    hydra_capture::screenshot_input::quit_combo::start(|| {
        crate::ui_thread::invoke(|_cx| {
            if !enabled() {
                return;
            }
            let sessions = crate::services::games::running_sessions();
            if sessions.is_empty() {
                return;
            }
            for (key, _) in sessions {
                if let Some((shop, object_id)) = key.split_once(':') {
                    log::info!("[quit-combo] closing {shop}:{object_id}");
                    crate::services::games::close(shop, object_id);
                }
            }
            let fr = crate::app::i18n().language().starts_with("fr");
            crate::services::notify::show_silent(
                if fr { "Jeu fermé" } else { "Game closed" }.into(),
                if fr {
                    "Retour à Marelle"
                } else {
                    "Back to Marelle"
                }
                .into(),
            );
        });
    });
}
