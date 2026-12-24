//! Dev-OS fork: the "update installed" notification, on the first start of
//! the version the updater put in. It replaces "restart to install", which
//! is no longer true; a click opens what this version changes.

use crate::app;
use crate::marelle::say;

/// UI thread, once per installed update (`app_update::init`).
pub fn announce(version: &str) {
    match hydra_core::local_notifications::delete_kind(&app::db(), "UPDATE_AVAILABLE") {
        Ok(_) => {}
        Err(e) => log::error!("Could not remove the old update notifications: {e}"),
    }
    let title = format!(
        "Marelle {version} {}",
        say("is installed", "est bien installée")
    );
    let notes = hydra_update::Config::from_env()
        .ok()
        .and_then(|config| config.releases_page())
        .map(|page| release_notes(&page, version));
    let body = if notes.is_some() {
        say(
            "The update went well. Click to see what's new.",
            "La mise à jour s'est bien passée. Cliquez pour voir les nouveautés.",
        )
    } else {
        say("The update went well.", "La mise à jour s'est bien passée.")
    };
    super::notify::show_clickable_async(title.clone(), body.into(), None, move || {
        if let Some(notes) = &notes {
            super::checkout::open_external(notes);
        }
    });
    super::notify::create_local(
        "UPDATE_INSTALLED",
        &title,
        say("The update went well.", "La mise à jour s'est bien passée."),
        None,
        None,
    );
}

/// The page of `version` itself: a newer one may be the latest by the time
/// the notification is clicked.
fn release_notes(page: &str, version: &str) -> String {
    match page.strip_suffix("/releases/latest") {
        Some(repo) => format!("{repo}/releases/tag/neo-v{version}"),
        None => page.to_string(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_notes_are_those_of_the_installed_version() {
        assert_eq!(
            super::release_notes("https://github.com/a/b/releases/latest", "5.0.8-devos"),
            "https://github.com/a/b/releases/tag/neo-v5.0.8-devos"
        );
        assert_eq!(
            super::release_notes("https://a/news", "1"),
            "https://a/news"
        );
    }
}
