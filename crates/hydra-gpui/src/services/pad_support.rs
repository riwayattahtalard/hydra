//! Dev-OS fork: which installed Steam games are made for a controller, for
//! the library's "Installed, controller ready" shelf. Steam is asked once
//! per game, slowly; the other shops don't say.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use hydra_core::library::Presentation;
use hydra_db::keys;
use hydra_store::steam::{self, ControllerSupport};

/// Steam answers about 200 of these in five minutes.
const PAUSE: Duration = Duration::from_millis(1600);
static RUNNING: AtomicBool = AtomicBool::new(false);

/// The library was (re)loaded: looks up the installed games not known yet.
pub fn library_loaded(groups: &[Presentation]) {
    let wanted: Vec<(String, u64)> = groups
        .iter()
        .filter(|g| g.game.is_installed() && g.catalogue_shop == "steam")
        .filter(|g| g.game.get("controllerSupport").is_none())
        .filter_map(|g| {
            Some((
                keys::game("steam", &g.catalogue_object_id),
                g.catalogue_object_id.parse().ok()?,
            ))
        })
        .collect();
    if wanted.is_empty() || RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let db = crate::app::db();
    crate::ui_thread::spawn(
        "pad-support",
        move || {
            let client = hydra_store::http_client();
            let mut found = 0;
            for (i, (key, id)) in wanted.iter().enumerate() {
                if i > 0 {
                    std::thread::sleep(PAUSE);
                }
                let support = match steam::app_details(&client, *id, "en") {
                    Ok(details) => details.map_or("none", |d| match d.controller_support {
                        ControllerSupport::Full => "full",
                        ControllerSupport::Partial => "partial",
                        ControllerSupport::None => "none",
                    }),
                    // busy or offline: the next start asks again
                    Err(error) => {
                        log::info!("[pad-support] stops: {error}");
                        break;
                    }
                };
                if db.put_in(keys::PAD_SUPPORT, key, &support).is_ok() {
                    found += 1;
                }
            }
            found
        },
        |found: usize, cx| {
            if found > 0 {
                RUNNING.store(false, Ordering::SeqCst);
                crate::shell::reload_library(cx);
            }
            // nothing learnt: not again before the next start
        },
    );
}
