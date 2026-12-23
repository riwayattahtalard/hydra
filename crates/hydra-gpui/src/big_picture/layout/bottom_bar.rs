//! Dev-OS fork: the bar of controller hints at the bottom.

use gpui::{
    AnyElement, FontWeight, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder, px,
};

use crate::big_picture::components::bumper_badge;
use crate::big_picture::router::Route;
use crate::big_picture::theme;

fn fr() -> bool {
    crate::app::i18n().language().starts_with("fr")
}

fn t(en: &'static str, fr_text: &'static str) -> &'static str {
    if fr() { fr_text } else { en }
}

fn keycap(label: &'static str) -> gpui::Div {
    div()
        .min_w(px(26.))
        .h(px(26.))
        .px(px(6.))
        .rounded_full()
        .bg(theme::primary())
        .text_color(theme::background())
        .text_size(px(13.))
        .font_weight(FontWeight::BOLD)
        .flex()
        .items_center()
        .justify_center()
        .child(label)
}

fn words(label: &'static str) -> gpui::Div {
    div()
        .text_size(px(15.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::text())
        .child(label)
}

fn hint(button: &'static str, label: &'static str) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(9.))
        .map(|d| match button {
            // the triggers go by two
            "LT" => d
                .child(bumper_badge::bumper_badge("LT", false))
                .child(bumper_badge::bumper_badge("RT", false)),
            _ => d.child(keycap(button)),
        })
        .child(words(label))
}

/// What each button does on the page (only what it really does there).
fn hints(route: &Route) -> Vec<(&'static str, &'static str)> {
    let options = ("Y", t("Options", "Options"));
    let back = ("B", t("Back", "Retour"));
    let on_path = crate::big_picture::nav::current_focus_id()
        .is_some_and(|id| crate::big_picture::pages::home::court::is_cell(&id));
    // a panel or a dialog is open over the page
    let covered = !crate::big_picture::nav::page_layer_active();
    match route {
        Route::RecompCatalog if covered => vec![
            ("A", t("Choose", "Choisir")),
            ("X", t("Clear all", "Tout effacer")),
            ("B", t("Close", "Fermer")),
        ],
        Route::Library | Route::Catalogue | Route::EmulationGames | Route::Recompilation { .. }
            if covered =>
        {
            vec![("A", t("Choose", "Choisir")), ("B", t("Close", "Fermer"))]
        }
        Route::Home if on_path => vec![
            ("A", t("Play", "Jouer")),
            ("X", t("Game page", "Page du jeu")),
            options,
            ("↓", t("Discover", "À découvrir")),
        ],
        Route::Home => vec![("A", t("Open", "Ouvrir")), options],
        Route::Library => vec![
            ("A", t("Open", "Ouvrir")),
            ("X", t("Play", "Jouer")),
            options,
            ("LT", t("Collections", "Collections")),
        ],
        Route::Catalogue | Route::EmulationGames => vec![
            ("A", t("Open", "Ouvrir")),
            ("Y", t("Sort and filter", "Trier et filtrer")),
        ],
        Route::RecompCatalog => vec![
            ("A", t("Open", "Ouvrir")),
            ("X", t("Install or play", "Installer ou jouer")),
            ("Y", t("Sort and filter", "Trier et filtrer")),
        ],
        // an emulator's own page
        Route::Emulators if crate::big_picture::nav::has_region("emulation-detail-region") => {
            vec![("A", t("Edit", "Modifier")), back]
        }
        Route::Emulators => vec![("A", t("Open", "Ouvrir"))],
        Route::Downloads => vec![
            ("A", t("Select", "Sélectionner")),
            ("X", t("Move or play", "Déplacer ou jouer")),
            options,
        ],
        Route::Recompilation { .. } => vec![
            ("A", t("Select", "Sélectionner")),
            ("X", t("Options", "Options")),
            back,
            ("↓", t("About the game", "À propos du jeu")),
        ],
        Route::Settings => vec![("A", t("Edit", "Modifier")), back],
        Route::Mods { .. } => vec![
            (
                "A",
                t(
                    "Install, turn on or off",
                    "Installer, activer ou désactiver",
                ),
            ),
            ("X", t("Remove", "Retirer")),
            back,
        ],
        Route::Cleanup => vec![
            ("A", t("Uninstall", "Désinstaller")),
            ("X", t("Move or cancel", "Déplacer ou annuler")),
            back,
        ],
        _ => vec![("A", t("Select", "Sélectionner")), back],
    }
}

pub fn render(route: &Route) -> AnyElement {
    let is_top_level = matches!(
        route,
        Route::Home
            | Route::Catalogue
            | Route::EmulationGames
            | Route::RecompCatalog
            | Route::Emulators
            | Route::Library
            | Route::Downloads
            | Route::Settings
    );
    div()
        .w_full()
        .h(px(theme::BOTTOM_BAR_HEIGHT))
        .flex_none()
        .px(px(theme::spacing(16.)))
        .flex()
        .items_center()
        .gap(px(28.))
        .bg(crate::theme::hex(crate::marelle::SINK))
        .children(
            hints(route)
                .into_iter()
                .map(|(button, label)| hint(button, label)),
        )
        // behind a panel LB and RB do nothing
        .when(
            is_top_level && crate::big_picture::nav::page_layer_active(),
            |d| {
                d.child(div().flex_1()).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .child(bumper_badge::bumper_badge("LB", false))
                        .child(bumper_badge::bumper_badge("RB", false))
                        .child(
                            words(if matches!(route, Route::Settings) {
                                t("Tabs", "Onglets")
                            } else {
                                t("Sections", "Sections")
                            })
                            .ml(px(2.)),
                        ),
                )
            },
        )
        .into_any_element()
}
