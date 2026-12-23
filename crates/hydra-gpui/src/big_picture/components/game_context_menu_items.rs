//! The items of a library game's context menu and of a store game's, for
//! the shared [`super::context_menu::ContextMenu`].

use hydra_core::library::LibraryGame;

use super::context_menu::ContextMenuItem;
use crate::big_picture::nav::Handler;

/// What a library game's menu items do (the items left out are `None`).
pub struct LibraryMenuHandlers {
    pub launch_or_download: Handler,
    pub toggle_favorite: Handler,
    pub view_achievements: Option<Handler>,
    pub share: Option<Handler>,
    pub options: Option<Handler>,
    pub uninstall: Option<Handler>,
    pub remove_from_library: Option<Handler>,
}

/// A library game's menu items. The options item is labelled
/// `game_options`, which the menu's exact-text translation turns into its
/// label.
pub fn library_game_items(
    game: &LibraryGame,
    handlers: LibraryMenuHandlers,
    favorite_loading: bool,
) -> Vec<ContextMenuItem> {
    // Dev-OS fork: "Status" was picked: its choices stand in for the rows
    if choosing_status(game) {
        return status_items(game);
    }
    let playable = hydra_bp_data::library_page::is_playable(game);
    let favorite = game.flag("favorite");
    let mut items = vec![
        ContextMenuItem::new(
            "launch-or-download",
            if playable {
                "Launch Game"
            } else {
                "Download Game"
            },
        )
        .icon(
            if playable {
                "play-fill"
            } else {
                "download-simple"
            },
            18.,
        )
        .on_select(handlers.launch_or_download),
        ContextMenuItem::new(
            "favorite",
            if favorite {
                "Remove from Favorites"
            } else {
                "Mark as Favorite"
            },
        )
        .icon(if favorite { "heart-fill" } else { "heart" }, 18.)
        .disabled(favorite_loading)
        .on_select(handlers.toggle_favorite),
        status_row(game),
    ];
    // Dev-OS fork: the PCs that can send this game here, and GOG
    for (i, offer) in crate::services::elsewhere::offers(game)
        .into_iter()
        .enumerate()
    {
        items.push(
            ContextMenuItem::new(format!("elsewhere-{i}"), offer.label())
                .icon(offer.icons().1, 18.)
                .on_select(Handler::new(move |_, cx| offer.clone().take(cx))),
        );
    }
    // Dev-OS fork: what the game changes on the machine
    if cfg!(windows) && game.is_installed() {
        let path = format!("/performance/{}/{}", game.shop(), game.object_id());
        items.push(
            ContextMenuItem::new(
                "performance",
                crate::marelle::say("Performance", "Performances"),
            )
            .icon("gauge-duotone", 18.)
            .restore_focus_on_close(false)
            .on_select(Handler::new(move |_, cx| {
                crate::big_picture::navigate(&path, cx);
            })),
        );
    }
    if game.number("achievementCount").unwrap_or(0.) > 0.
        && let Some(view) = handlers.view_achievements
    {
        items.push(
            ContextMenuItem::new("view-achievements", "View Achievements")
                .icon("trophy", 18.)
                .restore_focus_on_close(false)
                .on_select(view),
        );
    }
    if let Some(share) = handlers.share {
        items.push(
            ContextMenuItem::new("share", "Share")
                .icon("export", 18.)
                .on_select(share),
        );
    }
    if let Some(options) = handlers.options {
        items.push(
            ContextMenuItem::new("options", "game_options")
                .icon("gear", 18.)
                .on_select(options),
        );
    }
    let downloaded = game
        .download()
        .and_then(|d| d.get("downloadPath"))
        .and_then(|v| v.as_str())
        .is_some_and(|p| !p.is_empty());
    let local_or_recomp = crate::game::option_actions::installed_recomp_slug(
        &crate::app::db(),
        game.shop(),
        game.object_id(),
    )
    .is_some()
        || game
            .executable_path()
            .and_then(crate::game::option_actions::safe_local_game_folder)
            .is_some();
    if (downloaded || local_or_recomp)
        && let Some(uninstall) = handlers.uninstall
    {
        items.push(
            ContextMenuItem::new("uninstall", "Uninstall")
                .icon("trash", 18.)
                .danger(true)
                .restore_focus_on_close(false)
                .on_select(uninstall),
        );
    }
    if let Some(remove) = handlers.remove_from_library {
        items.push(
            ContextMenuItem::new("remove-from-library", "Remove from Library")
                .icon("x-circle", 18.)
                .danger(true)
                .restore_focus_on_close(false)
                .on_select(remove),
        );
    }
    items
}

thread_local! {
    /// Dev-OS fork: the game whose menu shows the statuses.
    static STATUS_OF: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// A menu just opened: it starts with the usual rows.
pub fn menu_opened() {
    STATUS_OF.with(|s| s.borrow_mut().clear());
}

fn choosing_status(game: &LibraryGame) -> bool {
    STATUS_OF.with(|s| *s.borrow() == game.id())
}

fn status_row(game: &LibraryGame) -> ContextMenuItem {
    use crate::marelle::say;
    let label = match hydra_core::play_status::of(game) {
        Some(status) => format!(
            "{}{}",
            say("Status: ", "Statut : "),
            crate::services::play_status::label(status)
        ),
        None => say("Set a status", "Donner un statut").into(),
    };
    let id = game.id().to_string();
    ContextMenuItem::new("status", label)
        .icon("flag", 18.)
        .swap_to("status-todo")
        .on_select(Handler::new(move |_, _| {
            STATUS_OF.with(|s| s.borrow_mut().clone_from(&id))
        }))
}

fn status_items(game: &LibraryGame) -> Vec<ContextMenuItem> {
    use hydra_core::play_status::PlayStatus;
    let now = hydra_core::play_status::of(game);
    let pick = |status: Option<PlayStatus>| {
        let game = game.clone();
        Handler::new(move |_, cx| crate::services::play_status::set_for(&game, status, cx))
    };
    let mut items: Vec<ContextMenuItem> = PlayStatus::ALL
        .into_iter()
        .map(|status| {
            let on = now == Some(status);
            ContextMenuItem::new(
                format!("status-{}", status.as_str()),
                crate::services::play_status::label(status),
            )
            .icon(if on { "check-circle-fill" } else { "circle" }, 18.)
            .on_select(pick(Some(status)))
        })
        .collect();
    if now.is_some() {
        items.push(
            ContextMenuItem::new(
                "status-none",
                crate::marelle::say("No status", "Aucun statut"),
            )
            .icon("x-circle", 18.)
            .on_select(pick(None)),
        );
    }
    items
}

/// What a store game's menu items need.
pub struct CatalogMenuArgs {
    pub can_add_to_library: bool,
    pub adding_to_library: bool,
    /// The store game's achievement count (a catalogue row has none).
    pub achievement_count: f64,
    pub open_download_options: Handler,
    pub add_to_library: Handler,
    pub view_achievements: Handler,
    pub share: Handler,
}

/// A store game's menu items.
pub fn catalog_game_items(args: CatalogMenuArgs) -> Vec<ContextMenuItem> {
    let mut items = Vec::new();
    if args.can_add_to_library {
        items.push(
            ContextMenuItem::new("download-options", "Download Options")
                .icon("download-simple", 18.)
                .restore_focus_on_close(false)
                .on_select(args.open_download_options),
        );
        items.push(
            ContextMenuItem::new("add-to-library", "Add to Library")
                .icon("bookmark-simple", 18.)
                .disabled(args.adding_to_library)
                .restore_focus_on_close(false)
                .on_select(args.add_to_library),
        );
    }
    if args.achievement_count > 0. {
        items.push(
            ContextMenuItem::new("view-achievements", "View Achievements")
                .icon("trophy", 18.)
                .restore_focus_on_close(false)
                .on_select(args.view_achievements),
        );
    }
    items.push(
        ContextMenuItem::new("share", "Share")
            .icon("export", 18.)
            .on_select(args.share),
    );
    items
}
