//! Dev-OS fork: Marelle's library in Big Picture: the title and the choices
//! on one line, seven covers a row, and the "Sort and filter" panel the
//! catalogues have. A opens a game, X plays it, Y opens its menu, LT and RT
//! step the choices. Upstream's page (mod.rs) stands in with a CSS theme.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, ScrollHandle,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use hydra_bp_data::library_page::{SecondaryFilter, SortOption};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::library::Presentation;

use super::cards::vertical_sources;
use super::ids_local as ids;
use super::{LibraryPage, SCROLL_ID, launch_or_download, page_handler};
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::catalogue_tile::{self, Face};
use crate::big_picture::components::filter_panel;
use crate::big_picture::components::input::Input;
use crate::big_picture::components::vertical_game_card::cover_art;
use crate::big_picture::nav::{
    self, Handler, ItemActions,
    elements::{FocusItem, Group, Layer},
    input::{Listen, PadButton},
    layout as nav_ids,
};
use crate::big_picture::theme;
use crate::marelle::{self, Kind, say};
use crate::services::library_stores::{self, Store};

const SEARCH_ID: &str = "library-choice-search";
const PANEL_ID: &str = "library-choice-panel";
const INSTALLED_ID: &str = "library-choice-installed";
const PANEL_REGION_ID: &str = "library-panel-region";
const PANEL_SCROLL_ID: &str = "library-panel-scroll";
const SORT_ROW_ID: &str = "library-panel-sort";
const SHOW_ROW_ID: &str = "library-panel-show";
const COLLECTION_ROW_ID: &str = "library-panel-collection";
const STORES_ROW_ID: &str = "library-panel-stores";
const FIRST_PICK_ID: &str = "library-pick-0";
/// The choices of the top line that are tabs, in the order LT and RT step
/// them. The linked accounts come after them (`LibraryPage::tabs`).
const TABS: [&str; 5] = ["all", "favorites", "moderns", "emulation", "recomps"];
const ROW_GAP: f32 = 20.;

fn tab_name(tab: &str) -> &'static str {
    match tab {
        "favorites" => say("Favorites", "Favoris"),
        "moderns" => "PC",
        "emulation" => say("Emulation", "Émulation"),
        "recomps" => "Recomps",
        store if Store::parse(store).is_some() => Store::parse(store).map_or("", Store::name),
        _ => say("All", "Tout"),
    }
}

fn sort_name(sort: SortOption) -> &'static str {
    match sort {
        SortOption::LastPlayed => say("Last played", "Joués récemment"),
        SortOption::Playtime => say("Most played", "Les plus joués"),
        SortOption::TitleAsc => say("Name, A to Z", "Nom, de A à Z"),
        SortOption::TitleDesc => say("Name, Z to A", "Nom, de Z à A"),
        SortOption::AddedDesc => say("Newest added", "Ajoutés récemment"),
        SortOption::AddedAsc => say("Oldest added", "Ajoutés en premier"),
    }
}

fn filter_name(filter: SecondaryFilter) -> &'static str {
    match filter {
        SecondaryFilter::AllGames => say("All games", "Tous les jeux"),
        SecondaryFilter::Installed => say("Installed", "Installés"),
        SecondaryFilter::NotInstalled => say("Not installed", "Non installés"),
        SecondaryFilter::NeverPlayed => say("Never played", "Jamais joués"),
    }
}

/// A list of the panel.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Picker {
    Sort,
    Show,
    Collection,
    /// The linked accounts whose games are shown
    Stores,
}

impl Picker {
    fn row_id(self) -> &'static str {
        match self {
            Picker::Sort => SORT_ROW_ID,
            Picker::Show => SHOW_ROW_ID,
            Picker::Collection => COLLECTION_ROW_ID,
            Picker::Stores => STORES_ROW_ID,
        }
    }
}

/// What this page adds to the library page's state.
#[derive(Default)]
pub struct Shelf {
    panel_open: bool,
    picker: Option<Picker>,
    panel_scroll: ScrollHandle,
    search_open: bool,
}

/// The line under a cover: the time played and what the game runs on.
pub fn under_cover(row: &Presentation) -> String {
    let game = &row.game;
    let ms = game.displayed_play_time();
    let time = if ms >= 60_000. {
        marelle::hours(ms)
    } else {
        say("Never played", "Jamais joué").to_string()
    };
    let kind = if row
        .members
        .iter()
        .any(hydra_core::library::is_recompilation)
    {
        Kind::Recomp.label().to_string()
    } else if game.shop() == "launchbox" {
        game.str("platform")
            .filter(|p| !p.is_empty())
            .map_or_else(|| Kind::Emulation.label().to_string(), str::to_string)
    } else {
        "PC".to_string()
    };
    format!("{time}, {kind}")
}

impl LibraryPage {
    /// The linked accounts that have games here.
    fn stores(&self) -> Vec<Store> {
        library_stores::filled(self.data.grouped.iter())
            .into_iter()
            .map(|(store, _)| store)
            .collect()
    }

    /// The tabs of the top line, the open account's even when it is empty.
    fn tabs(&self) -> Vec<&'static str> {
        let open = Store::parse(&self.tab);
        let stores = self.stores();
        let accounts = Store::ALL
            .into_iter()
            .filter(|s| stores.contains(s) || open == Some(*s))
            .map(Store::id);
        TABS.into_iter().chain(accounts).collect()
    }

    fn is_choice(&self, tab: &str) -> bool {
        TABS.contains(&tab) || Store::parse(tab).is_some()
    }

    fn show_picker(&mut self, next: Option<Picker>) {
        let before = std::mem::replace(&mut self.shelf.picker, next);
        self.shelf
            .panel_scroll
            .set_offset(gpui::point(px(0.), px(0.)));
        filter_panel::focus_when_drawn(match next {
            Some(_) => FIRST_PICK_ID,
            None => before.map_or(SORT_ROW_ID, Picker::row_id),
        });
    }

    fn close_panel(&mut self) {
        self.shelf.panel_open = false;
        self.shelf.picker = None;
    }

    fn back_to_top(&self) {
        self.scroll.set_offset(gpui::point(px(0.), px(0.)));
    }

    /// The collections, by name: (id, name).
    fn collection_names(&self) -> Vec<(String, String)> {
        let mut names: Vec<(String, String)> = self
            .collections
            .collections
            .iter()
            .filter_map(|c| {
                Some((
                    c.get("id")?.as_str()?.to_string(),
                    c.get("name")?.as_str()?.to_string(),
                ))
            })
            .collect();
        names.sort_by(|a, b| hydra_core::library::compare_titles(&a.1, &b.1));
        names
    }

    /// The page for `/library`.
    pub(super) fn render_shelf(
        &mut self,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> AnyElement {
        super::art::begin_frame();
        self.request_collections();
        if self.tab == "classics" {
            // upstream's tab for both the ROMs and the ports
            self.tab = "all".into();
        }
        self.refresh_data(cx);
        let rows: Vec<Presentation> = self.data.filtered_rows().cloned().collect();
        let page = Group::vertical(ids::PAGE_REGION_ID)
            .scope(|| nav::elements::in_scroll(SCROLL_ID, || self.shelf_page(&rows, window, cx)));
        let panel = self
            .shelf
            .panel_open
            .then(|| self.shelf_panel(rows.len(), window));

        let menu = self.render_context_menu(window);
        self.render_pending(window);
        let download_modal = self.download_modal.render(window, cx);
        let settings_game = self.settings_modal.visible().then(|| {
            crate::big_picture::library::with_store(|s| {
                s.download_library()
                    .iter()
                    .find(|g| self.settings_modal.is_for(g))
                    .cloned()
            })
        });
        let settings_modal =
            self.settings_modal
                .render(settings_game.flatten().as_ref(), window, cx);
        super::art::end_frame(window);
        div()
            .relative()
            .size_full()
            .bg(theme::background())
            .child(page)
            .children(panel)
            .children(menu)
            .children(download_modal)
            .children(settings_modal)
            .into_any_element()
    }

    fn shelf_page(
        &mut self,
        rows: &[Presentation],
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> AnyElement {
        let this = self.this.clone();
        let width = f32::from(window.viewport_size().width).max(1.);
        let side = theme::spacing(16.);
        let grid_w = (width - 2. * side).max(1.);
        let columns = catalogue_tile::columns(width);
        let size = catalogue_tile::cover_size(grid_w, columns, window.scale_factor());

        let first = rows
            .first()
            .map(|row| FocusOverrideTarget::item(ids::grid_item_id(row.game.id())));
        let choices = self.shelf_choices(first);
        self.step_with_triggers();

        let search = self.shelf.search_open.then(|| {
            div().max_w(px(grid_w.min(540.))).child(
                Input {
                    state: &self.search,
                    focus_id: ids::FILTERS_SEARCH_INPUT_ID,
                    placeholder: say("Search your library", "Rechercher dans la bibliothèque")
                        .into(),
                    icon_left: Some("magnifying-glass"),
                    navigation_overrides: None,
                    collapsed: false,
                }
                .render(window),
            )
        });

        let body = if rows.is_empty() {
            let filtered = self.tab != "all"
                || self.filter_by != SecondaryFilter::AllGames
                || !library_stores::hidden().is_empty()
                || !self.search.value(cx).is_empty();
            let (title, line, button, handler) = if filtered {
                (
                    say("Nothing here", "Rien ici"),
                    say(
                        "No game of your library matches.",
                        "Aucun jeu de la bibliothèque ne correspond.",
                    ),
                    say("Show all", "Tout afficher"),
                    page_handler(&this, |page, _, cx| page.show_all(cx)),
                )
            } else {
                (
                    say("Your library is empty", "Votre bibliothèque est vide"),
                    say(
                        "Add a game from the catalogue.",
                        "Ajoutez un jeu depuis le catalogue.",
                    ),
                    say("See PC games", "Voir les jeux PC"),
                    Handler::new(|_, cx| {
                        crate::big_picture::navigate("/catalogue", cx);
                    }),
                )
            };
            div()
                .w_full()
                .py(px(72.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.))
                .child(marelle::mark(64., crate::theme::hex(marelle::RAISED)))
                .child(marelle::title(title, 26.))
                .child(
                    div()
                        .text_size(px(16.))
                        .text_color(theme::text_secondary())
                        .child(line),
                )
                .child(div().pt(px(6.)).child(filter_panel::button(
                    "library-empty-action",
                    button,
                    None,
                    filter_panel::Tone::Main,
                    false,
                    FocusOverrides::new(),
                    handler,
                )))
                .into_any_element()
        } else {
            self.shelf_grid(rows, columns, size, window)
        };

        div()
            .relative()
            .size_full()
            .child(nav::elements::region_probe(ids::PAGE_REGION_ID))
            .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
            .child(
                div()
                    .id("library-shelf")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .px(px(side))
                    .pt(px(16.))
                    .pb(px(44.))
                    .flex()
                    .flex_col()
                    .gap(px(18.))
                    .child(catalogue_tile::heading(
                        say("Library", "Bibliothèque"),
                        choices,
                    ))
                    .children(search)
                    .child(body),
            )
            .into_any_element()
    }

    /// Every choice off, the search too.
    fn show_all(&mut self, cx: &mut Context<BigPicture>) {
        self.search.set_value("", cx);
        self.set_tab("all");
        library_stores::show_all();
        self.choose_filter(SecondaryFilter::AllGames.as_str());
        self.back_to_top();
    }

    fn shelf_choices(&self, first: Option<FocusOverrideTarget>) -> Vec<AnyElement> {
        let this = &self.this;
        let up = FocusOverrideTarget::Region {
            region_id: nav_ids::BIG_PICTURE_HEADER_REGION_ID.into(),
            entry_direction: Some(FocusDirection::Down),
            initial_focus_id: crate::big_picture::layout::header::entry_focus_id(),
            prefer_remembered_focus: None,
        };
        let mut line: Vec<(String, Face, bool, Handler)> = vec![
            (
                SEARCH_ID.into(),
                Face::Icon("magnifying-glass", say("Search", "Rechercher").into()),
                self.shelf.search_open,
                page_handler(this, |page, _, cx| {
                    page.shelf.search_open = !page.shelf.search_open;
                    if page.shelf.search_open {
                        filter_panel::focus_when_drawn(ids::FILTERS_SEARCH_INPUT_ID);
                    } else {
                        page.search.set_value("", cx);
                    }
                }),
            ),
            (
                PANEL_ID.into(),
                Face::Icon("funnel", say("Sort and filter", "Trier et filtrer").into()),
                self.shelf.panel_open
                    || !self.is_choice(&self.tab)
                    || matches!(
                        self.filter_by,
                        SecondaryFilter::NotInstalled | SecondaryFilter::NeverPlayed
                    ),
                page_handler(this, |page, _, _| page.shelf.panel_open = true),
            ),
        ];
        for tab in self.tabs() {
            line.push((
                ids::tab_focus_id(tab),
                Face::Words(tab_name(tab).into()),
                self.tab == tab,
                page_handler(this, move |page, _, _| {
                    page.set_tab(tab);
                    page.back_to_top();
                }),
            ));
        }
        line.push((
            INSTALLED_ID.into(),
            Face::Words(say("Installed", "Installés").into()),
            self.filter_by == SecondaryFilter::Installed,
            page_handler(this, |page, _, _| {
                let next = if page.filter_by == SecondaryFilter::Installed {
                    SecondaryFilter::AllGames
                } else {
                    SecondaryFilter::Installed
                };
                page.choose_filter(next.as_str());
                page.back_to_top();
            }),
        ));
        line.push((
            "library-cleanup".into(),
            Face::Icon(
                "hard-drive-18",
                say("Disk cleanup", "Ménage du disque").into(),
            ),
            false,
            Handler::new(|_, cx| {
                crate::big_picture::navigate("/cleanup", cx);
            }),
        ));
        let order: Vec<String> = line.iter().map(|(id, ..)| id.clone()).collect();
        line.into_iter()
            .enumerate()
            .map(|(i, (id, face, active, handler))| {
                let mut overrides = FocusOverrides::new().with(FocusDirection::Up, up.clone());
                if let Some(first) = first.clone().filter(|_| !self.shelf.search_open) {
                    overrides = overrides.with(FocusDirection::Down, first);
                }
                if i > 0 {
                    overrides = overrides.with(
                        FocusDirection::Left,
                        FocusOverrideTarget::item(order[i - 1].clone()),
                    );
                }
                overrides = overrides.with(
                    FocusDirection::Right,
                    order.get(i + 1).map_or(FocusOverrideTarget::Block, |id| {
                        FocusOverrideTarget::item(id.clone())
                    }),
                );
                catalogue_tile::choice(&id, face, active, overrides, false, handler)
            })
            .collect()
    }

    /// LT and RT step the tabs while nothing covers the page.
    fn step_with_triggers(&self) {
        if !nav::page_layer_active() || self.settings_modal.visible() {
            return;
        }
        let tabs = self.tabs();
        let at = tabs.iter().position(|tab| *tab == self.tab);
        let steps = [
            (
                PadButton::LeftTrigger,
                at.map_or(Some(0), |i| i.checked_sub(1)),
            ),
            (PadButton::RightTrigger, Some(at.map_or(0, |i| i + 1))),
        ];
        for (button, to) in steps {
            let Some(tab) = to.and_then(|i| tabs.get(i)).copied() else {
                continue;
            };
            nav::input::listen(
                format!("library-shelf-{button:?}"),
                Listen::Button(button),
                page_handler(&self.this, move |page, window, _| {
                    page.set_tab(tab);
                    page.back_to_top();
                    nav::set_focus(&ids::tab_focus_id(tab), window);
                    nav::audio::play(nav::audio::Cue::Scroll);
                }),
            );
        }
    }

    fn shelf_grid(
        &mut self,
        rows: &[Presentation],
        columns: usize,
        size: (f32, f32),
        window: &mut Window,
    ) -> AnyElement {
        let scale = window.scale_factor();
        let id_at = |i: usize| ids::grid_item_id(rows[i].game.id());
        let up = ids::tab_focus_id(if self.is_choice(&self.tab) {
            &self.tab
        } else {
            "all"
        });
        // the cards belong to the grid's region: the page opens on the first
        Group::grid(ids::FOCUS_GRID_REGION_ID).scope(|| {
            let mut cards = Vec::with_capacity(rows.len());
            for (i, row) in rows.iter().enumerate() {
                let game = &row.game;
                let id = id_at(i);
                let last_row = (rows.len() - 1) / columns == i / columns;
                let overrides = FocusOverrides::new()
                    .with(
                        FocusDirection::Up,
                        FocusOverrideTarget::item(if i < columns {
                            up.clone()
                        } else {
                            id_at(i - columns)
                        }),
                    )
                    .with(
                        FocusDirection::Down,
                        if last_row {
                            FocusOverrideTarget::Block
                        } else {
                            FocusOverrideTarget::item(id_at((i + columns).min(rows.len() - 1)))
                        },
                    )
                    .with(
                        FocusDirection::Left,
                        if i == 0 {
                            FocusOverrideTarget::Block
                        } else {
                            FocusOverrideTarget::item(id_at(i - 1))
                        },
                    )
                    .with(
                        FocusDirection::Right,
                        if i + 1 == rows.len() {
                            FocusOverrideTarget::Block
                        } else {
                            FocusOverrideTarget::item(id_at(i + 1))
                        },
                    );
                // the first picture that loads
                let mut image = None;
                for source in vertical_sources(game) {
                    let art = cover_art(&source, size.0, size.1, scale);
                    if !art.is_failed() {
                        image = art.image();
                        break;
                    }
                }
                let path = hydra_bp_data::helpers::game::game_details_path(
                    &row.catalogue_shop,
                    &row.catalogue_object_id,
                    Some(game.title()),
                );
                let open = Handler::new(move |_, cx| {
                    crate::big_picture::navigate(&path, cx);
                });
                let menu = |at: Option<(f32, f32)>| {
                    let (game_id, id) = (game.id().to_string(), id.clone());
                    page_handler(&self.this, move |page, _, _| {
                        page.open_context_menu(&game_id, at, &id)
                    })
                };
                let mut actions = ItemActions::default();
                actions.press.x = Some(launch_or_download(game, Some(&id)));
                actions.press.y = Some(menu(None));
                let (this, game_id, focus_id) =
                    (self.this.clone(), game.id().to_string(), id.clone());
                let card = catalogue_tile::cover(
                    &id,
                    size,
                    image,
                    None,
                    game.title().to_string(),
                    under_cover(row),
                )
                .on_mouse_down(MouseButton::Right, move |event, _, cx| {
                    cx.stop_propagation();
                    let at = (f32::from(event.position.x), f32::from(event.position.y));
                    let _ = this.update(cx, |root, cx| {
                        root.pages
                            .library
                            .open_context_menu(&game_id, Some(at), &focus_id);
                        cx.notify();
                    });
                });
                cards.push(
                    FocusItem::new(id)
                        .label(game.title().to_string())
                        .actions(actions)
                        .on_click(open)
                        .accept_mouse_in_gamepad_mode()
                        .navigation_overrides(overrides)
                        .wrap(card)
                        .into_any_element(),
                );
            }
            div()
                .relative()
                .w_full()
                .flex()
                .flex_wrap()
                .gap_x(px(catalogue_tile::GAP))
                .gap_y(px(ROW_GAP))
                .child(nav::elements::region_probe(ids::FOCUS_GRID_REGION_ID))
                .children(cards)
                .into_any_element()
        })
    }

    fn shelf_panel(&mut self, count: usize, window: &mut Window) -> AnyElement {
        let this = self.this.clone();
        let in_list = self.shelf.picker.is_some();
        let mut actions = nav::ScreenActionSet::default();
        actions.press.b = Some(
            hydra_bp_nav::screen_actions::ScreenActionDefinition::Handler(page_handler(
                &this,
                move |page, _, _| {
                    if in_list {
                        page.show_picker(None);
                    } else {
                        page.close_panel();
                    }
                },
            )),
        );
        nav::screen_actions("library-panel-actions", actions);
        let scroll = self.shelf.panel_scroll.clone();
        Layer::new("library-panel-layer")
            .root_region(PANEL_REGION_ID)
            .initial_focus(SORT_ROW_ID)
            .scope(|| {
                nav::elements::without_region(|| {
                    Group::vertical(PANEL_REGION_ID).scope(|| {
                        nav::elements::in_scroll(PANEL_SCROLL_ID, || {
                            let rows = self.shelf_panel_rows(count);
                            filter_panel::panel(
                                "library-panel-veil",
                                PANEL_REGION_ID,
                                PANEL_SCROLL_ID,
                                &scroll,
                                page_handler(&this, |page, _, _| page.close_panel()),
                                rows,
                                window,
                            )
                        })
                    })
                })
            })
    }

    fn shelf_panel_rows(&self, count: usize) -> Vec<AnyElement> {
        let this = &self.this;
        let pick = |i: usize, label: String, on: bool, choose: Handler| {
            filter_panel::row(
                &format!("library-pick-{i}"),
                if on { "check-circle-fill" } else { "circle" },
                label,
                "",
                on,
                false,
                FocusOverrides::new(),
                choose,
            )
        };
        let mut collections = vec![
            ("all".to_string(), say("None", "Aucune").to_string()),
            (
                "completed".to_string(),
                say("All achievements", "Tous les succès").to_string(),
            ),
        ];
        // the ones the library fills by itself
        let hidden = library_stores::hidden();
        let kept = self
            .data
            .grouped
            .iter()
            .filter(|row| library_stores::shown(row, &hidden, None));
        collections.extend(hydra_core::smart_shelves::filled(kept).into_iter().map(
            |(shelf, count)| {
                let name = crate::services::play_status::shelf(shelf);
                (shelf.id().to_string(), format!("{name} · {count}"))
            },
        ));
        collections.extend(self.collection_names());
        match self.shelf.picker {
            Some(Picker::Sort) => {
                let mut rows =
                    vec![filter_panel::title(say("Sort by", "Trier")).into_any_element()];
                for (i, sort) in SortOption::ALL.into_iter().enumerate() {
                    rows.push(pick(
                        i,
                        sort_name(sort).into(),
                        self.sort_by == sort,
                        page_handler(this, move |page, _, _| {
                            page.choose_sort(sort.as_str());
                            page.back_to_top();
                            page.show_picker(None);
                        }),
                    ));
                }
                rows
            }
            Some(Picker::Show) => {
                let mut rows =
                    vec![filter_panel::title(say("Show", "Afficher")).into_any_element()];
                for (i, filter) in SecondaryFilter::ALL.into_iter().enumerate() {
                    rows.push(pick(
                        i,
                        filter_name(filter).into(),
                        self.filter_by == filter,
                        page_handler(this, move |page, _, _| {
                            page.choose_filter(filter.as_str());
                            page.back_to_top();
                            page.show_picker(None);
                        }),
                    ));
                }
                rows
            }
            Some(Picker::Collection) => {
                let mut rows = vec![filter_panel::title("Collection").into_any_element()];
                for (i, (id, name)) in collections.into_iter().enumerate() {
                    let on = if i == 0 {
                        self.is_choice(&self.tab)
                    } else {
                        self.tab == id
                    };
                    rows.push(pick(
                        i,
                        name,
                        on,
                        page_handler(this, move |page, _, _| {
                            page.set_tab(&id);
                            page.back_to_top();
                            page.show_picker(None);
                        }),
                    ));
                }
                rows
            }
            Some(Picker::Stores) => {
                let hidden = library_stores::hidden();
                let mut rows = vec![
                    filter_panel::title(say("Show the games from", "Afficher les jeux de"))
                        .into_any_element(),
                ];
                for (i, store) in self.stores().into_iter().enumerate() {
                    rows.push(pick(
                        i,
                        store.name().into(),
                        !hidden.contains(&store),
                        // several can change: the list stays
                        page_handler(this, move |page, _, _| {
                            library_stores::toggle(store);
                            page.back_to_top();
                        }),
                    ));
                }
                rows
            }
            None => {
                let opens = |id, glyph, title: &'static str, value: String, on, picker| {
                    filter_panel::row(
                        id,
                        glyph,
                        title,
                        value,
                        on,
                        true,
                        FocusOverrides::new(),
                        page_handler(this, move |page, _, _| page.show_picker(Some(picker))),
                    )
                };
                let collection = collections
                    .iter()
                    .skip(1)
                    .find(|(id, _)| *id == self.tab)
                    .map(|(_, name)| name.clone());
                let stores = self.stores();
                let left_out: Vec<&str> = library_stores::hidden()
                    .into_iter()
                    .filter(|s| stores.contains(s))
                    .map(Store::name)
                    .collect();
                let accounts = (!stores.is_empty()).then(|| {
                    opens(
                        STORES_ROW_ID,
                        "eye",
                        say("Accounts", "Comptes"),
                        if left_out.is_empty() {
                            say("All shown", "Tous affichés").to_string()
                        } else {
                            format!("{} {}", say("Without", "Sans"), left_out.join(", "))
                        },
                        !left_out.is_empty(),
                        Picker::Stores,
                    )
                });
                let mut rows = vec![
                    filter_panel::title(say("Sort and filter", "Trier et filtrer"))
                        .into_any_element(),
                    opens(
                        SORT_ROW_ID,
                        "sort-ascending",
                        say("Sort by", "Trier"),
                        sort_name(self.sort_by).into(),
                        self.sort_by != SortOption::LastPlayed,
                        Picker::Sort,
                    ),
                    opens(
                        SHOW_ROW_ID,
                        "funnel",
                        say("Show", "Afficher"),
                        filter_name(self.filter_by).into(),
                        self.filter_by != SecondaryFilter::AllGames,
                        Picker::Show,
                    ),
                    opens(
                        COLLECTION_ROW_ID,
                        "squares-four",
                        "Collection",
                        collection
                            .clone()
                            .unwrap_or_else(|| say("None", "Aucune").into()),
                        collection.is_some(),
                        Picker::Collection,
                    ),
                ];
                rows.extend(accounts);
                rows.push(
                    div()
                        .pt(px(8.))
                        .child(filter_panel::button(
                            "library-panel-close",
                            match count {
                                0 => say("No game matches", "Aucun jeu ne correspond").to_string(),
                                1 => say("See 1 game", "Voir 1 jeu").to_string(),
                                n => format!("{} {n} {}", say("See", "Voir"), say("games", "jeux")),
                            },
                            None,
                            filter_panel::Tone::Main,
                            true,
                            FocusOverrides::new(),
                            page_handler(this, |page, _, _| page.close_panel()),
                        ))
                        .into_any_element(),
                );
                rows
            }
        }
    }
}
