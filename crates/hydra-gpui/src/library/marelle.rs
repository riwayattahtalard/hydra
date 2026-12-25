//! Dev-OS fork: the library as Marelle draws it: a title with how many
//! games there are, the choices in a row (categories, favorites, installed,
//! collections), and covers with their name underneath. A custom CSS theme
//! gets upstream's toolbar and cards.

use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px, svg,
};
use hydra_core::library::{Category, Presentation};

use super::{Grid, LibraryPage, menu_keys};
use crate::assets::icon;
use crate::data::{self, ViewMode};
use crate::marelle::{self, say};
use crate::pages::home::marelle_view::chip;
use crate::services::library_stores::{self, Store};
use crate::theme::hex;

/// The title's row, the gap and the choices.
const HEADER: f32 = 124.;
/// The name and the line under a cover, with the gap above them.
const CAPTION: f32 = 50.;

pub(super) fn on() -> bool {
    crate::custom_theme::current().is_none()
}

pub(super) fn header_height() -> f32 {
    if on() { HEADER } else { 40. }
}

/// The space for the names under the covers (the large cards have theirs
/// inside).
pub(super) fn caption(view: ViewMode) -> f32 {
    if on() && view != ViewMode::Large {
        CAPTION
    } else {
        0.
    }
}

/// How many covers fit in `width`.
pub(super) fn columns(view: ViewMode, width: f32, gap: f32) -> Option<usize> {
    let least = match view {
        ViewMode::Large => return None,
        ViewMode::Grid => 148.,
        ViewMode::Compact => 108.,
    };
    on().then(|| marelle::tiles(width - gap, least, gap).0)
}

/// "42 h · PC": how long it was played, and what it runs on.
fn line(group: &Presentation) -> String {
    let game = &group.game;
    let runs_on = marelle::runs_on(game);
    let played = game.displayed_play_time();
    if played < 60_000. {
        runs_on.to_string()
    } else {
        format!("{} · {runs_on}", marelle::hours(played))
    }
}

impl LibraryPage {
    /// The words under card `index`, drawn at (`x`, `y`).
    pub(super) fn caption(&self, index: usize, x: f32, y: f32, grid: &Grid) -> Option<AnyElement> {
        if caption(self.filters.view) == 0. {
            return None;
        }
        let group = self.shown.get(index)?;
        let text = |size: f32, height: f32| {
            div()
                .w_full()
                .truncate()
                .text_size(px(size))
                .line_height(px(height))
        };
        Some(
            div()
                .absolute()
                .left(px(x))
                .top(px(y + grid.card_h + 9.))
                .w(px(grid.card_w))
                .flex()
                .flex_col()
                .child(
                    text(15., 20.)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(marelle::INK))
                        .child(group.game.title().to_string()),
                )
                .child(
                    text(13., 18.)
                        .text_color(hex(marelle::MUTE))
                        .child(line(group)),
                )
                .into_any_element(),
        )
    }

    /// The linked accounts that have games here, with how many.
    pub(super) fn stores(&self) -> Vec<(Store, usize)> {
        library_stores::filled(self.groups.iter().map(|g| &**g))
    }

    /// The library without the accounts left out.
    pub(super) fn kept(&self) -> Vec<&Presentation> {
        let hidden = library_stores::hidden();
        self.groups
            .iter()
            .map(|g| &**g)
            .filter(|g| library_stores::shown(g, &hidden, None))
            .collect()
    }

    fn heading(&self) -> Div {
        let kept = self.kept();
        let games = kept.len();
        let installed = kept.iter().filter(|g| g.game.is_installed()).count();
        let line = match (marelle::french(), games) {
            (true, 0) => "Aucun jeu pour l’instant".to_string(),
            (true, 1) => format!("1 jeu, {installed} installé"),
            (true, _) => format!(
                "{games} jeux, {installed} installé{}",
                if installed > 1 { "s" } else { "" }
            ),
            (false, 0) => "No games yet".to_string(),
            (false, 1) => format!("1 game, {installed} installed"),
            (false, _) => format!("{games} games, {installed} installed"),
        };
        div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(marelle::title(say("Library", "Bibliothèque"), 36.))
            .child(
                div()
                    .text_size(px(15.))
                    .line_height(px(20.))
                    .text_color(hex(marelle::MUTE))
                    .child(line),
            )
    }

    /// The covers, or the list with a game's sheet.
    fn view_buttons(&self, cx: &mut Context<Self>) -> Div {
        let one = |id: &'static str, glyph: &'static str, tip: &'static str, detail: bool| {
            let on = self.detail_on == detail;
            crate::components::tooltip::attach(
                div()
                    .id(id)
                    .size(px(40.))
                    .rounded(px(12.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .map(crate::components::focus::keyboard_button)
                    .map(|d| {
                        if on {
                            d.bg(hex(marelle::CITRON))
                        } else {
                            d.bg(hex(marelle::PANEL))
                                .hover(|s| s.bg(hex(marelle::RAISED)))
                        }
                    })
                    .on_click(cx.listener(move |page, _, _, cx| {
                        if page.detail_on != detail {
                            page.detail_on = detail;
                            crate::library_detail::set(detail, cx);
                            cx.notify();
                        }
                    }))
                    .child(svg().path(icon(glyph)).size(px(16.)).text_color(hex(if on {
                        marelle::ON_ACCENT
                    } else {
                        marelle::INK
                    }))),
                id,
                tip,
                crate::components::tooltip::Place::Bottom,
            )
        };
        let cleanup = crate::components::tooltip::attach(
            div()
                .id("library-cleanup")
                .size(px(40.))
                .rounded(px(12.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .map(crate::components::focus::keyboard_button)
                .bg(hex(marelle::PANEL))
                .hover(|s| s.bg(hex(marelle::RAISED)))
                .on_click(|_, _, cx| crate::shell::navigate("/cleanup", cx))
                .child(
                    svg()
                        .path(icon("hard-drive-18"))
                        .size(px(18.))
                        .text_color(hex(marelle::INK)),
                ),
            "library-cleanup",
            say("Disk cleanup", "Ménage du disque"),
            crate::components::tooltip::Place::Bottom,
        );
        div()
            .flex()
            .gap(px(8.))
            .child(cleanup)
            .child(one(
                "library-view-grid",
                "apps",
                say("Covers", "Jaquettes"),
                false,
            ))
            .child(one(
                "library-view-list",
                "rows",
                say("List and details", "Liste et fiche"),
                true,
            ))
    }

    /// The choices: a category, the favorites, the installed ones, a
    /// collection.
    fn choices(&self, cx: &mut Context<Self>) -> Div {
        let f = &self.filters;
        let all = f.category == Category::All && f.collection.is_none() && !f.installed_only;
        let collections = crate::services::collections::entity(cx)
            .map(|c| c.read(cx).items.clone())
            .unwrap_or_default();
        let category =
            |id: &'static str, label: &'static str, c: Category, cx: &mut Context<Self>| {
                let on = f.category == c;
                chip(id, label.into(), on).on_click(cx.listener(move |page, _, _, cx| {
                    let next = if on { Category::All } else { c };
                    page.set_category(next, std::time::Instant::now());
                    cx.notify();
                }))
            };
        let collection = |id: String, label: SharedString, cx: &mut Context<Self>| {
            let on = f.collection.as_deref() == Some(id.as_str());
            chip(SharedString::from(format!("choice-{id}")), label, on).on_click(cx.listener(
                move |page, _, _, cx| page.select_collection((!on).then(|| id.clone()), cx),
            ))
        };
        // the ones the library fills by itself, while they hold something
        let kept = self.kept();
        let mut shelves = hydra_core::smart_shelves::filled(kept.iter().copied());
        // the linked accounts, the open one even when it has nothing left
        let mut stores = self.stores();
        if let Some(open) = f.collection.as_deref().and_then(Store::parse)
            && !stores.iter().any(|(store, _)| *store == open)
        {
            stores.push((open, 0));
        }
        if let Some(open) = f
            .collection
            .as_deref()
            .and_then(hydra_core::smart_shelves::Shelf::parse)
            && !shelves.iter().any(|(shelf, _)| *shelf == open)
        {
            shelves.push((open, 0));
        }
        div()
            .flex()
            .gap(px(8.))
            .child(
                chip("cat-all", say("All", "Tout").into(), all).on_click(cx.listener(
                    |page, _, _, cx| {
                        page.filters.installed_only = false;
                        page.filters.collection = None;
                        page.set_category(Category::All, std::time::Instant::now());
                        cx.notify();
                    },
                )),
            )
            .child(collection(
                data::FAVORITES_COLLECTION_ID.to_string(),
                say("Favorites", "Favoris").into(),
                cx,
            ))
            .child(category("cat-pc", "PC", Category::Pc, cx))
            .child(category(
                "cat-classics",
                say("Emulation", "Émulation"),
                Category::Classics,
                cx,
            ))
            .child(category(
                "cat-recomp",
                "Recomps",
                Category::Recompilations,
                cx,
            ))
            .children(stores.into_iter().map(|(store, count)| {
                collection(
                    store.id().to_string(),
                    format!("{} · {count}", store.name()).into(),
                    cx,
                )
            }))
            .child(
                chip(
                    "installed",
                    say("Installed", "Installés").into(),
                    f.installed_only,
                )
                .on_click(cx.listener(|page, _, _, cx| {
                    page.filters.installed_only = !page.filters.installed_only;
                    page.filters_changed(true, true);
                    cx.notify();
                })),
            )
            .children(
                collections
                    .into_iter()
                    .map(|(id, name)| collection(id, name.into(), cx)),
            )
            .children(shelves.into_iter().map(|(shelf, count)| {
                collection(
                    shelf.id().to_string(),
                    format!("{} · {count}", crate::services::play_status::shelf(shelf)).into(),
                    cx,
                )
            }))
            .child(
                chip(
                    "choice-new-collection",
                    say("+ Collection", "+ Collection").into(),
                    false,
                )
                .on_click(cx.listener(|page, _, window: &mut Window, cx| {
                    page.run_menu_action(menu_keys::MenuAction::CreateCollection, window, cx)
                })),
            )
    }

    /// The whole header. `sort`, `filters` and `actions` are the toolbar's.
    pub(super) fn marelle_toolbar(
        &self,
        show_controls: bool,
        sort: AnyElement,
        filters: AnyElement,
        actions: Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .w_full()
            .h(px(HEADER))
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .h(px(72.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .child(self.heading())
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .when(show_controls, |d| d.child(sort))
                            .children(actions)
                            .child(self.view_buttons(cx)),
                    ),
            )
            .when(show_controls, |d| {
                d.child(
                    div()
                        .h(px(40.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            // more collections than fit: the row scrolls
                            div()
                                .id("library-choices")
                                .min_w_0()
                                .overflow_x_scroll()
                                .map(crate::touch_rows::row)
                                // its own width, or nothing is left to scroll
                                .flex()
                                .child(self.choices(cx).flex_none()),
                        )
                        .child(div().flex_none().child(filters)),
                )
            })
            .into_any_element()
    }
}
