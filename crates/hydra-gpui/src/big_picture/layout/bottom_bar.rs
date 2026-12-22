//! Dev-OS fork: bottom controller button-hints bar (RecompLauncher style).

use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Styled, div, px};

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
        .min_w(px(22.))
        .h(px(22.))
        .px(px(6.))
        .rounded_full()
        .bg(theme::primary())
        .text_color(theme::background())
        .text_size(px(12.))
        .font_weight(FontWeight::BOLD)
        .flex()
        .items_center()
        .justify_center()
        .child(label)
}

fn hint(button: &'static str, label: &'static str) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(keycap(button))
        .child(
            div()
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::text())
                .child(label),
        )
}

pub fn render(route: &Route) -> AnyElement {
    let mut items: Vec<gpui::Div> = Vec::new();
    match route {
        Route::Home => {
            items.push(hint("A", t("Select", "Sélectionner")));
            items.push(hint("X", t("Options", "Options")));
            items.push(hint("Y", t("Game page", "Page du jeu")));
        }
        Route::Catalogue | Route::EmulationGames | Route::RecompCatalog | Route::Emulators => {
            items.push(hint("A", t("Open", "Ouvrir")));
            items.push(hint("X", t("Options", "Options")));
            items.push(hint("Y", t("Game page", "Page du jeu")));
        }
        Route::Library => {
            items.push(hint("A", t("Open", "Ouvrir")));
            items.push(hint("X", t("Options", "Options")));
        }
        Route::Game { .. }
        | Route::Recompilation { .. }
        | Route::GameAchievements { .. }
        | Route::Profile { .. } => {
            items.push(hint("A", t("Select", "Sélectionner")));
            items.push(hint("X", t("Options", "Options")));
            items.push(hint("B", t("Back", "Retour")));
        }
        Route::Settings => {
            items.push(hint("A", t("Edit", "Modifier")));
            items.push(hint("B", t("Back", "Retour")));
        }
        Route::Downloads => {
            items.push(hint("A", t("Select", "Sélectionner")));
        }
        _ => {
            items.push(hint("A", t("Select", "Sélectionner")));
            items.push(hint("B", t("Back", "Retour")));
        }
    }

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
    if is_top_level {
        items.push(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(bumper_badge::bumper_badge("LB", false))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::text_secondary())
                        .child("+"),
                )
                .child(bumper_badge::bumper_badge("RB", false))
                .child(
                    div()
                        .ml(px(2.))
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::text())
                        .child(t("Sections", "Sections")),
                ),
        );
    }

    div()
        .w_full()
        .h(px(theme::BOTTOM_BAR_HEIGHT))
        .flex_none()
        .px(px(32.))
        .flex()
        .items_center()
        .gap(px(24.))
        .bg(if crate::oled_theme::enabled() {
            theme::rgba8(0, 0, 0, 0.92)
        } else {
            theme::rgba8(9, 14, 21, 0.90)
        })
        .border_t_1()
        .border_color(theme::white(0.07))
        .children(items)
        .into_any_element()
}
