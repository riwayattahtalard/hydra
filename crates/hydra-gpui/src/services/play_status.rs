//! Dev-OS fork: a game's status (to play, playing, finished, given up) and
//! the shelves the library fills by itself, as both modes name and set them
//! (`hydra_core::play_status`, `hydra_core::smart_shelves`).

use gpui::App;
use hydra_core::library::LibraryGame;
use hydra_core::play_status::{self, PlayStatus};
use hydra_core::smart_shelves::Shelf;

use crate::marelle::say;

pub fn label(status: PlayStatus) -> &'static str {
    match status {
        PlayStatus::Todo => say("To play", "À faire"),
        PlayStatus::Playing => say("Playing", "En cours"),
        PlayStatus::Finished => say("Finished", "Terminé"),
        PlayStatus::Abandoned => say("Given up", "Abandonné"),
    }
}

pub fn shelf(shelf: Shelf) -> &'static str {
    match shelf {
        Shelf::Status(PlayStatus::Todo) => say("To play", "À faire"),
        Shelf::Status(PlayStatus::Playing) => say("Playing", "En cours"),
        Shelf::Status(PlayStatus::Finished) => say("Finished", "Terminés"),
        Shelf::Status(PlayStatus::Abandoned) => say("Given up", "Abandonnés"),
        Shelf::Never => say("Never launched", "Jamais lancés"),
        Shelf::Started => say("Under 5 h played", "Moins de 5 h de jeu"),
        Shelf::Pad => say(
            "Installed, controller ready",
            "Installés et compatibles manette",
        ),
        Shelf::Almost => say("Almost 100%", "Presque à 100 %"),
        Shelf::Asleep => say("Asleep for 6 months", "Pas lancés depuis 6 mois"),
    }
}

/// Sets the status of a game's copies, shows it, then tells the server.
pub fn set(members: Vec<(String, String)>, status: Option<PlayStatus>, cx: &mut App) {
    let (db, api) = (crate::app::db(), crate::app::api());
    let _ = cx;
    crate::ui_thread::spawn(
        "play-status",
        move || {
            let mut failed = false;
            for (shop, object_id) in &members {
                if let Err(error) = play_status::choose(&db, shop, object_id, status) {
                    log::error!("Failed to set the status of {shop}:{object_id}: {error}");
                    failed = true;
                }
            }
            if !failed {
                std::thread::spawn(move || {
                    for (shop, object_id) in &members {
                        play_status::tell(&db, &api, shop, object_id);
                    }
                });
            }
            failed
        },
        |failed, cx| {
            if failed {
                crate::components::toast::error(
                    say(
                        "The status could not be saved",
                        "Le statut n’a pas pu être enregistré",
                    ),
                    cx,
                );
            }
            crate::shell::reload_library(cx);
        },
    );
}

/// A game and its copies on other shops, from one of them.
pub fn set_for(game: &LibraryGame, status: Option<PlayStatus>, cx: &mut App) {
    let id = game.id();
    let members = crate::app::library()
        .iter()
        .find(|group| group.game.id() == id || group.members.iter().any(|m| m.id() == id))
        .map(|group| {
            group
                .members
                .iter()
                .map(|m| (m.shop().to_string(), m.object_id().to_string()))
                .collect()
        })
        .unwrap_or_else(|| vec![(game.shop().to_string(), game.object_id().to_string())]);
    set(members, status, cx);
}
