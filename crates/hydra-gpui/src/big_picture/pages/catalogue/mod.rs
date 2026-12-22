//! The catalogue: the search results page. Its state is the URL's search
//! params (`?title=`, `mode=classics`, `sortBy` / `sortOrder`, the filter
//! lists as JSON); every change starts a new search 200ms later, the grid
//! loads the next page when its sentinel comes into view, and Y opens the
//! filters modal.
//!
//! The page is mounted while `/catalogue` is the route: leaving it drops
//! its data.

#[allow(dead_code)]
mod card;
mod data;
mod filters_modal;
#[allow(dead_code)]
mod geometry;
mod header;
#[allow(dead_code)]
mod side_panel; // Dev-OS fork

use std::collections::HashMap;

use gpui::{
    AnyElement, Context, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, WeakEntity,
    Window, div, img, point, prelude::*, px,
};
use hydra_bp_nav::screen_actions::ScreenActionDefinition;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use self::data::{Edge, FilterType, Metadata, Mode, SearchKey, Update, Values};
use self::header::{HeaderEvent, HeaderState};
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::icon;
use crate::big_picture::components::input::{Input, InputState};
use crate::big_picture::components::vertical_game_card::cover_art;
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group, layout as ids};
use crate::big_picture::pages::library::art::Art;
use crate::big_picture::theme;
use crate::theme::{rgba8, white};

/// The page's scroll box (the test script's `scroll page`).
const SCROLL_ID: &str = "page";
const PAGE_REGION_ID: &str = "catalogue-page";
const GRID_REGION_ID: &str = ids::CATALOGUE_GRID_REGION_ID;
const EMPTY_STATE_ID: &str = "catalogue-empty-state";
const ERROR_STATE_ID: &str = "catalogue-error-state";
const SENTINEL_KEY: &str = "catalogue-load-more-sentinel";
/// How long a pointer scroll keeps the focus auto-scroll off.
const POINTER_SUPPRESSION_MS: u64 = 500;
/// The grid's row gap, then its column gap.
const ROW_GAP: f32 = 20.;
const COLUMN_GAP: f32 = 16.;

/// The focus id of a game's card.
fn card_focus_id(id: &str) -> String {
    format!("catalogue-card:{id}")
}

/// The search's results and its flags.
#[derive(Default)]
struct Search {
    key: Option<SearchKey>,
    /// The latest search request's id.
    request_id: u64,
    /// A search request is in flight.
    fetching: bool,
    edges: Vec<Edge>,
    count: usize,
    has_data: bool,
    loading: bool,
    loading_more: bool,
    error: Option<String>,
}

impl Search {
    fn has_next_page(&self) -> bool {
        self.has_data && self.edges.len() < self.count
    }
    fn is_empty(&self) -> bool {
        !self.loading && self.edges.is_empty()
    }
}

pub struct CataloguePage {
    this: WeakEntity<BigPicture>,
    mounted: bool,
    /// Dedicated Emulation Games section (`/emulation-games`, forced to Classics mode).
    emulation_games: bool,
    /// Bumped on every mount: answers for an older mount are dropped.
    generation: u64,
    location_search: String,
    values: Values,
    meta: Metadata,
    page_size: usize,
    search: Search,
    scroll: ScrollHandle,
    header: HeaderState,
    search_open: bool,
    inline_search: Option<std::rc::Rc<InputState>>,
    grid_overrides: HashMap<String, FocusOverrides>,
    filters_open: bool,
    filters: filters_modal::FiltersModal,
    /// A pointer scroll holds off the focus auto-scroll, and its release
    /// timer's generation.
    pointer_suppressed: bool,
    suppression_generation: u64,
    /// The scroll offset and card count the sentinel was last checked at.
    sentinel_seen: Option<(f32, usize)>,
}

impl CataloguePage {
    pub fn new(this: WeakEntity<BigPicture>) -> Self {
        CataloguePage {
            this,
            mounted: false,
            emulation_games: false,
            generation: 0,
            location_search: String::new(),
            values: data::values(""),
            meta: Metadata::default(),
            page_size: 0,
            search: Search::default(),
            scroll: ScrollHandle::new(),
            header: HeaderState::default(),
            search_open: false,
            inline_search: None,
            grid_overrides: HashMap::new(),
            filters_open: false,
            filters: Default::default(),
            pointer_suppressed: false,
            suppression_generation: 0,
            sentinel_seen: None,
        }
    }

    fn base_path(&self) -> &'static str {
        if self.emulation_games {
            "/emulation-games"
        } else {
            "/catalogue"
        }
    }

    /// The location changed: the route is (or isn't) `/catalogue` or `/emulation-games`
    /// and its search params are `search`.
    pub fn location_changed(&mut self, active: bool, emulation_games: bool, search: &str) {
        if !active {
            if self.mounted {
                let this = self.this.clone();
                let generation = self.generation;
                *self = CataloguePage::new(this);
                self.generation = generation;
            }
            return;
        }
        if self.mounted && self.emulation_games != emulation_games {
            self.search = Search::default();
            self.filters = Default::default();
            self.filters_open = false;
            self.search_open = false;
        }
        self.emulation_games = emulation_games;
        self.location_search = search.to_string();
        let mut parsed = data::values(search);
        parsed.mode = if emulation_games {
            Mode::Classics
        } else {
            Mode::Modern
        };
        self.values = parsed;
    }

    /// Loads the filter metadata when the page mounts.
    fn mount(&mut self) {
        self.mounted = true;
        self.generation += 1;
        let this = self.this.clone();
        let generation = self.generation;
        crate::ui_thread::spawn(
            "bp-catalogue-metadata",
            data::load_metadata,
            move |meta, cx| {
                let _ = this.update(cx, |root, cx| {
                    let page = &mut root.pages.catalogue;
                    if page.mounted && page.generation == generation {
                        page.meta = meta;
                        cx.notify();
                    }
                });
            },
        );
    }

    /// A new search key drops the results and searches again 200ms later.
    fn sync_key(&mut self, cx: &mut Context<BigPicture>) {
        let key = SearchKey {
            values: self.values.clone(),
            download_source_ids: self.meta.download_source_ids(),
            page_size: self.page_size,
        };
        if self.search.key.as_ref() == Some(&key) {
            return;
        }
        let request_id = self.search.request_id + 1;
        self.search = Search {
            key: Some(key),
            request_id,
            loading: true,
            ..Default::default()
        };
        // the page back at the top, the suppression released
        self.pointer_suppressed = false;
        nav::scroll::cancel(SCROLL_ID);
        self.scroll.set_offset(point(px(0.), px(0.)));
        let this = self.this.clone();
        cx.spawn(async move |_, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(200))
                .await;
            let _ = this.update(cx, |root, cx| {
                let page = &mut root.pages.catalogue;
                if page.search.request_id == request_id {
                    page.fetch(0, false, cx);
                }
            });
        })
        .detach();
    }

    /// Fetches the page of results from `skip`.
    fn fetch(&mut self, skip: usize, more: bool, cx: &mut Context<BigPicture>) {
        if self.search.fetching {
            return;
        }
        let Some(key) = self.search.key.clone() else {
            return;
        };
        self.search.request_id += 1;
        let request_id = self.search.request_id;
        self.search.fetching = true;
        if more {
            self.search.loading_more = true;
        } else {
            self.search.loading = true;
        }
        cx.notify();
        let this = self.this.clone();
        let request_key = key.clone();
        crate::ui_thread::spawn(
            "bp-catalogue-search",
            move || data::fetch_page(&request_key, skip),
            move |result, cx| {
                let _ = this.update(cx, |root, cx| {
                    let search = &mut root.pages.catalogue.search;
                    if search.request_id != request_id || search.key.as_ref() != Some(&key) {
                        return;
                    }
                    match result {
                        Ok((edges, count)) => {
                            if more {
                                let next: Vec<Edge> = edges
                                    .into_iter()
                                    .filter(|e| !search.edges.iter().any(|c| c.id == e.id))
                                    .collect();
                                search.edges.extend(next);
                            } else {
                                search.edges = edges;
                            }
                            search.count = count;
                            search.has_data = true;
                            search.error = None;
                        }
                        Err(error) => {
                            log::error!("[catalogue] search failed: {error}");
                            search.error = Some(error);
                        }
                    }
                    search.fetching = false;
                    search.loading = false;
                    search.loading_more = false;
                    cx.notify();
                });
            },
        );
    }

    /// Loads the next page (the sentinel is in view).
    fn load_more(&mut self, cx: &mut Context<BigPicture>) {
        let s = &self.search;
        if !s.has_data
            || !s.has_next_page()
            || s.loading
            || s.loading_more
            || s.error.is_some()
            || s.fetching
        {
            return;
        }
        let skip = s.edges.len();
        self.fetch(skip, true, cx);
    }

    /// A pointer scroll keeps the focus auto-scroll off until 500ms after it
    /// (and while a page loads).
    fn pointer_scroll(&mut self, cx: &mut Context<BigPicture>) {
        nav::scroll::cancel(SCROLL_ID);
        self.pointer_suppressed = true;
        self.schedule_suppression_release(cx);
    }

    fn schedule_suppression_release(&mut self, cx: &mut Context<BigPicture>) {
        self.suppression_generation += 1;
        let generation = self.suppression_generation;
        let this = self.this.clone();
        cx.spawn(async move |_, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(POINTER_SUPPRESSION_MS))
                .await;
            let _ = this.update(cx, |root, cx| {
                let page = &mut root.pages.catalogue;
                if page.suppression_generation != generation {
                    return;
                }
                if page.search.loading_more {
                    page.schedule_suppression_release(cx);
                    return;
                }
                page.pointer_suppressed = false;
                cx.notify();
            });
        })
        .detach();
    }

    /// Updates the search params as a new history entry.
    fn update_search_params(&self, updates: &[Update], cx: &mut Context<BigPicture>) {
        let query = data::update_search(&self.location_search, updates);
        let base = self.base_path();
        let path = if query.is_empty() {
            base.to_string()
        } else {
            format!("{base}?{query}")
        };
        let this = self.this.clone();
        cx.defer(move |cx| {
            let _ = this.update(cx, |root, cx| root.navigate(&path, false, cx));
        });
    }

    pub(super) fn set_sort_index(&self, index: usize, cx: &mut Context<BigPicture>) {
        let option = &data::SORT_OPTIONS[index];
        self.update_search_params(
            &[
                Update::Text("sortBy", option.sort_by.into()),
                Update::Text("sortOrder", option.sort_order.into()),
            ],
            cx,
        );
    }

    pub(super) fn toggle_filter_value(
        &self,
        filter: FilterType,
        value: &str,
        cx: &mut Context<BigPicture>,
    ) {
        if filter == FilterType::Tags {
            let mut tags = self.values.tags.clone();
            let numeric = value.parse::<f64>().ok();
            let existing = tags
                .iter()
                .position(|t| data::js_number(*t) == value || numeric == Some(*t));
            if let Some(pos) = existing {
                tags.remove(pos);
            } else if let Some(n) = numeric {
                tags.push(n);
            }
            self.update_search_params(&[Update::Tags(tags)], cx);
            return;
        }
        let mut list = self.values.strings(filter);
        if let Some(pos) = list.iter().position(|v| v == value) {
            list.remove(pos);
        } else {
            list.push(value.to_string());
        }
        self.update_search_params(&[Update::Strings(filter, list)], cx);
    }

    pub(super) fn clear_all_filters(&mut self, cx: &mut Context<BigPicture>) {
        use data::FilterType as F;
        if let Some(input) = &self.inline_search {
            input.set_value("", cx);
        }
        self.update_search_params(
            &[
                Update::Text("title", "".into()),
                Update::Text("sortBy", "".into()),
                Update::Text("sortOrder", "".into()),
                Update::Strings(F::Platforms, vec![]),
                Update::Strings(F::Genres, vec![]),
                Update::Tags(vec![]),
                Update::Strings(F::Publishers, vec![]),
                Update::Strings(F::Developers, vec![]),
                Update::Strings(F::DownloadSourceFingerprints, vec![]),
            ],
            cx,
        );
    }

    fn ensure_inline_search(&mut self, cx: &mut Context<BigPicture>) -> std::rc::Rc<InputState> {
        if let Some(state) = &self.inline_search {
            return state.clone();
        }
        let state = std::rc::Rc::new(InputState::new(cx));
        if !self.values.title.is_empty() {
            state.set_value(&self.values.title, cx);
        }
        let text = state.text.clone();
        cx.subscribe(
            &text,
            |root: &mut BigPicture, st, _: &gpui_elements::editable_text::TextChanged, cx| {
                let value = st.read(cx).as_str().to_string();
                let page = &mut root.pages.catalogue;
                if page.values.title != value {
                    page.update_search_params(&[Update::Text("title", value)], cx);
                }
            },
        )
        .detach();
        self.inline_search = Some(state.clone());
        state
    }

    /// Opens the filters drawer.
    fn open_filters(&mut self) {
        if self.filters_open {
            return;
        }
        nav::audio::play(nav::audio::Cue::Select);
        self.filters_open = true;
        self.show_filters();
    }

    fn header_event(
        &mut self,
        event: HeaderEvent,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) {
        match event {
            HeaderEvent::ToggleSearch => {
                self.search_open = !self.search_open;
                if self.search_open {
                    let input = self.ensure_inline_search(cx);
                    input.set_value(&self.values.title, cx);
                    nav::set_focus("catalogue-inline-search-input", window);
                }
            }
            HeaderEvent::ToggleQuickFilter(filter, value) => {
                self.toggle_filter_value(filter, &value, cx);
            }
            HeaderEvent::Remove(item, index) => self.remove_filter(item, index, window, cx),
            HeaderEvent::RemoveAll => {
                self.clear_all_filters(cx);
                restore_header_focus(header::CLEAR_FILTERS_ID, header::FILTERS_BUTTON_ID, window);
            }
            HeaderEvent::OpenFilters => self.open_filters(),
        }
    }

    /// Removes an active filter: the next chip (or the one before, "+N",
    /// "Clear all", Filters) takes the focus.
    fn remove_filter(
        &mut self,
        item: header::FilterItem,
        index: usize,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) {
        use data::FilterType as F;
        let source = header::chip_focus_id(item.filter, &item.value);
        let filters = header::active_filters(&self.values, &self.meta);
        let next: Vec<header::FilterItem> = filters
            .into_iter()
            .filter(|f| !(f.filter == item.filter && f.value == item.value))
            .collect();
        // the next layout from the same measurements: the chips that were
        // visible stay visible
        let visible_ids: Vec<String> = self
            .header
            .ids
            .iter()
            .filter(|id| id.starts_with("catalogue-filter-chip:") && **id != source)
            .cloned()
            .collect();
        let target = visible_ids
            .get(index)
            .or_else(|| index.checked_sub(1).and_then(|i| visible_ids.get(i)))
            .cloned()
            .unwrap_or_else(|| {
                if next.len() > visible_ids.len() {
                    header::HIDDEN_FILTERS_BUTTON_ID.to_string()
                } else if !next.is_empty() {
                    header::CLEAR_FILTERS_ID.to_string()
                } else {
                    header::FILTERS_BUTTON_ID.to_string()
                }
            });
        let update = match item.filter {
            F::Tags => Update::Tags(
                self.values
                    .tags
                    .iter()
                    .copied()
                    .filter(|t| data::js_number(*t) != item.value)
                    .collect(),
            ),
            filter => Update::Strings(
                filter,
                self.values
                    .strings(filter)
                    .into_iter()
                    .filter(|v| *v != item.value)
                    .collect(),
            ),
        };
        self.update_search_params(&[update], cx);
        restore_header_focus(&source, &target, window);
    }

    /// The page for `/catalogue`.
    pub fn render(&mut self, window: &mut Window, cx: &mut Context<BigPicture>) -> AnyElement {
        crate::big_picture::pages::library::art::begin_frame();
        if !self.mounted {
            self.mount();
        }
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        self.page_size = data::page_size(vw);
        self.sync_key(cx);

        // the sentinel: in view inside the scroll box. Its probe measures during
        // the frame, so a frame whose scroll offset or list moved asks for one
        // more to see where it landed.
        let seen = (f32::from(self.scroll.offset().y), self.search.edges.len());
        if self.sentinel_seen != Some(seen) {
            self.sentinel_seen = Some(seen);
            window.request_animation_frame();
        }
        if self.search.has_data
            && self.search.has_next_page()
            && !self.search.loading
            && !self.search.loading_more
            && self.search.error.is_none()
            && let Some(sentinel) = crate::big_picture::components::fx::bounds(SENTINEL_KEY)
        {
            // 640px beyond the viewport, but the scroll box (the window's height)
            // clips the sentinel first
            let top = f32::from(sentinel.origin.y);
            if top < vh && top + 1. > 0. {
                let this = self.this.clone();
                cx.defer(move |cx| {
                    let _ = this.update(cx, |root, cx| root.pages.catalogue.load_more(cx));
                });
            }
        }

        // Y opens the filters
        let mut actions = nav::ScreenActionSet::default();
        if !self.filters_open {
            let this = self.this.clone();
            actions.press.y = Some(ScreenActionDefinition::Handler(Handler::new(
                move |_, cx| {
                    let this = this.clone();
                    cx.defer(move |cx| {
                        let _ = this.update(cx, |root, cx| {
                            root.pages.catalogue.open_filters();
                            cx.notify();
                        });
                    });
                },
            )));
        }
        nav::screen_actions("catalogue-page", actions);

        // Full-width responsive portrait grid matching Big Picture Recompilations
        let page_w = vw.max(1.);
        let side_pad = 40.;
        let inner_w = (page_w - 2. * side_pad).max(1.);
        let columns: usize = if vw >= 1440. {
            7
        } else if vw >= 1160. {
            6
        } else if vw >= 920. {
            5
        } else if vw >= 680. {
            4
        } else {
            3
        };
        let column_w = ((inner_w - COLUMN_GAP * (columns as f32 - 1.)) / columns as f32)
            .floor()
            .max(120.);

        let grid_ids: Vec<String> = self.grid_item_ids();
        let mut overrides = HashMap::new();
        let top_pill_target = FocusOverrideTarget::item(header::CLEAR_FILTERS_ID);
        let len = grid_ids.len();
        for (i, id) in grid_ids.iter().enumerate() {
            let mut o = FocusOverrides::new();
            if i < columns {
                o = o.with(FocusDirection::Up, top_pill_target.clone());
            } else {
                o = o.with(
                    FocusDirection::Up,
                    FocusOverrideTarget::item(&grid_ids[i - columns]),
                );
            }
            if i + columns < len {
                o = o.with(
                    FocusDirection::Down,
                    FocusOverrideTarget::item(&grid_ids[i + columns]),
                );
            }
            if i > 0 {
                o = o.with(
                    FocusDirection::Left,
                    FocusOverrideTarget::item(&grid_ids[i - 1]),
                );
            }
            if i + 1 < len {
                o = o.with(
                    FocusDirection::Right,
                    FocusOverrideTarget::item(&grid_ids[i + 1]),
                );
            }
            overrides.insert(id.clone(), o);
        }
        self.grid_overrides = overrides;

        let inline_search_state = self.search_open.then(|| self.ensure_inline_search(cx));
        let fr = crate::app::i18n().language().starts_with("fr");
        let this = self.this.clone();
        let suppressed = self.pointer_suppressed;
        let search_open = self.search_open;
        let filters_open = self.filters_open;
        let content = nav::elements::in_scroll(SCROLL_ID, || {
            Group::vertical(PAGE_REGION_ID).scope(|| {
                let on_event: header::OnEvent = {
                    let this = this.clone();
                    std::rc::Rc::new(move |event, window, cx| {
                        let _ = this.update(cx, |root, cx| {
                            root.pages.catalogue.header_event(event, window, cx);
                            cx.notify();
                        });
                    })
                };
                let header = header::render(
                    &mut self.header,
                    header::HeaderProps {
                        values: &self.values,
                        meta: &self.meta,
                        count: self.search.count,
                        search_open,
                        filters_open,
                        grid_ids: &grid_ids,
                        suppress_auto_scroll: suppressed,
                        on_event,
                    },
                    window,
                    cx,
                );
                let search_bar = inline_search_state.as_ref().map(|state| {
                    let placeholder = if self.emulation_games {
                        if fr {
                            "Rechercher un jeu rétro ou console..."
                        } else {
                            "Search retro or console games..."
                        }
                    } else if fr {
                        "Rechercher un jeu PC..."
                    } else {
                        "Search PC games..."
                    };
                    let input_el = Input {
                        state,
                        focus_id: "catalogue-inline-search-input",
                        placeholder: placeholder.into(),
                        icon_left: Some("magnifying-glass"),
                        navigation_overrides: None,
                        collapsed: false,
                    }
                    .render(window);
                    div()
                        .pt(px(2.))
                        .max_w(px(inner_w.min(540.)))
                        .child(input_el)
                });
                let grid = self.render_grid(columns, column_w, window);
                div()
                    .pt(px(theme::HEADER_HEIGHT + 16.))
                    .pb(px(44.))
                    .px(px(side_pad))
                    .w(px(page_w))
                    .child(nav::elements::region_probe(PAGE_REGION_ID))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_col()
                            .gap(px(18.))
                            .w_full()
                            .child(header)
                            .children(search_bar)
                            .child(grid),
                    )
                    .into_any_element()
            })
        });
        let drawer = self.render_filters_modal(window, cx);
        crate::big_picture::pages::library::art::end_frame(window);

        let wheel_this = self.this.clone();
        let down_this = self.this.clone();
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .absolute()
                    .top(px(-theme::HEADER_HEIGHT))
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .child(
                        div()
                            .id("scroll-area-page")
                            .relative()
                            .size_full()
                            .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
                            .child(
                                div()
                                    .id("catalogue-results-page")
                                    .size_full()
                                    .overflow_y_scroll()
                                    .track_scroll(&self.scroll)
                                    .on_scroll_wheel(move |_, _, cx| {
                                        let _ = wheel_this.update(cx, |root, cx| {
                                            root.pages.catalogue.pointer_scroll(cx)
                                        });
                                    })
                                    .capture_any_mouse_down(move |_, _, cx| {
                                        let _ = down_this.update(cx, |root, cx| {
                                            root.pages.catalogue.pointer_scroll(cx)
                                        });
                                    })
                                    .child(content),
                            ),
                    ),
            )
            .children(drawer)
            .into_any_element()
    }

    /// The grid's item ids (cards, or the empty / error state).
    fn grid_item_ids(&self) -> Vec<String> {
        let s = &self.search;
        let has_items = !s.edges.is_empty();
        if s.loading && !has_items {
            Vec::new()
        } else if s.error.is_some() && !has_items {
            vec![ERROR_STATE_ID.into()]
        } else if s.is_empty() {
            vec![EMPTY_STATE_ID.into()]
        } else {
            s.edges.iter().map(|e| card_focus_id(&e.id)).collect()
        }
    }

    /// The results grid.
    fn render_grid(&mut self, columns: usize, column_w: f32, window: &mut Window) -> AnyElement {
        // the cards are declared inside the grid's group
        Group::grid(GRID_REGION_ID).scope(|| self.render_grid_cells(columns, column_w, window))
    }

    fn render_grid_cells(
        &mut self,
        columns: usize,
        column_w: f32,
        window: &mut Window,
    ) -> AnyElement {
        let s = &self.search;
        let has_items = !s.edges.is_empty();
        let mode = self.values.mode;
        let suppressed = self.pointer_suppressed;
        let mut cells: Vec<AnyElement> = Vec::new();
        if s.loading && !has_items {
            for _ in 0..self.page_size {
                cells.push(card::skeleton_card(mode, column_w, window));
            }
        }
        let scale = window.scale_factor();
        let cover_h = (column_w * 1.42).round();
        let fr = crate::app::i18n().language().starts_with("fr");
        for edge in &s.edges {
            let item_id = card_focus_id(&edge.id);
            let focused = nav::is_focus_visible(&item_id);
            let open = {
                let path = hydra_bp_data::helpers::game::game_details_path(
                    &edge.shop,
                    &edge.object_id,
                    Some(&edge.title),
                );
                Handler::new(move |_, cx| {
                    crate::big_picture::navigate(&path, cx);
                })
            };

            let cover_img = edge.library_image_url.as_deref().and_then(|url| {
                match cover_art(url, column_w, cover_h, scale) {
                    Art::Ready { image, .. } => Some(image),
                    _ => None,
                }
            });
            let classics = edge.shop == "launchbox";
            let mut unique_sources = Vec::new();
            for src in &edge.download_sources {
                if !unique_sources.contains(&src) {
                    unique_sources.push(src);
                }
            }
            let sources_count = unique_sources.len();

            let has_cover = cover_img.is_some();

            let card = div()
                .id(SharedString::from(item_id.clone()))
                .w(px(column_w))
                .flex()
                .flex_col()
                .gap(px(8.))
                .cursor_pointer()
                .child(
                    div()
                        .relative()
                        .w(px(column_w))
                        .h(px(cover_h))
                        .rounded(px(16.))
                        .overflow_hidden()
                        .bg(theme::glass())
                        .border(px(if focused { 3. } else { 1. }))
                        .border_color(if focused { theme::ring() } else { white(0.08) })
                        .children(cover_img.map(|img_src| {
                            img(ImageSource::Render(img_src))
                                .absolute()
                                .inset_0()
                                .size_full()
                                .object_fit(ObjectFit::Cover)
                        }))
                        .when(!has_cover, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(icon("game-controller", 30., theme::text_secondary())),
                            )
                        })
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom_0()
                                .h(px(48.))
                                .bg(gpui::linear_gradient(
                                    180.,
                                    gpui::linear_color_stop(rgba8(11, 17, 25, 0.0), 0.),
                                    gpui::linear_color_stop(rgba8(11, 17, 25, 0.85), 1.),
                                )),
                        )
                        .child(
                            div()
                                .absolute()
                                .left(px(8.))
                                .right(px(8.))
                                .bottom(px(8.))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .w(px(22.))
                                        .h(px(22.))
                                        .rounded_full()
                                        .bg(rgba8(15, 23, 34, 0.82))
                                        .border_1()
                                        .border_color(white(0.14))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(div().w(px(8.)).h(px(8.)).rounded_full().bg(
                                            if classics {
                                                theme::primary()
                                            } else {
                                                theme::accent_teal()
                                            },
                                        )),
                                )
                                .when(sources_count > 0, |d| {
                                    d.child(
                                        div()
                                            .px(px(7.))
                                            .py(px(3.))
                                            .rounded(px(8.))
                                            .bg(rgba8(15, 23, 34, 0.82))
                                            .border_1()
                                            .border_color(white(0.12))
                                            .flex()
                                            .items_center()
                                            .gap(px(4.))
                                            .child(icon("squares-four", 11., theme::text()))
                                            .child(
                                                div()
                                                    .text_size(px(11.))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(theme::text())
                                                    .child(sources_count.to_string()),
                                            ),
                                    )
                                }),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .px(px(2.))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if focused {
                                    theme::primary()
                                } else {
                                    theme::text()
                                })
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(edge.title.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(theme::text_secondary())
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(if classics {
                                    if fr { "Classique" } else { "Classic" }
                                } else {
                                    "PC"
                                }),
                        ),
                );

            let mut item = FocusItem::new(item_id.clone())
                .label(edge.title.clone())
                .primary(open.clone())
                .on_click(open)
                .accept_mouse_in_gamepad_mode()
                .suppress_auto_scroll(suppressed);
            if let Some(o) = self.grid_overrides.get(&item_id) {
                item = item.navigation_overrides(o.clone());
            }
            cells.push(item.wrap(card).into_any_element());
        }
        if s.loading_more {
            for _ in 0..self.page_size {
                cells.push(card::skeleton_card(mode, column_w, window));
            }
        }
        let status = |id: &'static str, text: SharedString, overrides: Option<FocusOverrides>| {
            let mut item = FocusItem::new(id);
            // Dev-OS fork: A tries again after an error
            if id == ERROR_STATE_ID {
                let this = self.this.clone();
                let retry = Handler::new(move |_, cx| {
                    let this = this.clone();
                    cx.defer(move |cx| {
                        let _ = this.update(cx, |root, cx| {
                            let page = &mut root.pages.catalogue;
                            page.search.error = None;
                            page.fetch(0, false, cx);
                        });
                    });
                });
                item = item
                    .primary(retry.clone())
                    .on_click(retry)
                    .accept_mouse_in_gamepad_mode();
            }
            if let Some(o) = overrides {
                item = item.navigation_overrides(o);
            }
            item.wrap(
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .min_w(px(column_w))
                    .whitespace_nowrap()
                    .min_h(px(theme::spacing(11.)))
                    .px(px(theme::spacing(4.)))
                    .rounded(px(12.))
                    .bg(theme::glass())
                    .text_size(px(16.))
                    .line_height(theme::normal_line_height(16.))
                    .text_color(theme::text())
                    // a focused status shows the default focus ring
                    .when(nav::is_focus_visible(id), |mut d| {
                        d.style().focus_ring =
                            crate::components::focus::focus_ring(Default::default()).focus_ring;
                        d
                    })
                    .child(text),
            )
            .into_any_element()
        };
        if !s.loading && s.error.is_none() && s.is_empty() {
            cells.push(status(
                EMPTY_STATE_ID,
                crate::marelle::say("No results found", "Aucun jeu trouvé").into(),
                self.grid_overrides.get(EMPTY_STATE_ID).cloned(),
            ));
        }
        if !s.loading && s.error.is_some() && !has_items {
            cells.push(status(
                ERROR_STATE_ID,
                // the reason is in the log
                crate::marelle::say(
                    "The catalogue did not answer. Press A to try again.",
                    "Le catalogue ne répond pas. Appuyez sur A pour réessayer.",
                )
                .into(),
                self.grid_overrides.get(ERROR_STATE_ID).cloned(),
            ));
        }
        // full-width rows after the cells
        let mut wide: Vec<AnyElement> = Vec::new();
        if has_items && s.error.is_some() {
            wide.push(
                div()
                    .flex()
                    .items_center()
                    .w_full()
                    .min_h(px(theme::spacing(8.)))
                    .text_size(px(14.))
                    .line_height(theme::normal_line_height(14.))
                    .text_color(theme::text_secondary())
                    .child(crate::marelle::say(
                        "The next games did not load.",
                        "La suite n'a pas pu se charger.",
                    ))
                    .into_any_element(),
            );
        }
        if has_items && s.has_next_page() {
            wide.push(
                div()
                    .relative()
                    .w_full()
                    .h(px(1.))
                    .child(crate::big_picture::components::fx::probe(SENTINEL_KEY))
                    .into_any_element(),
            );
        }

        // rows of n equal columns; gap 32px 16px
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut iter = cells.into_iter().peekable();
        while iter.peek().is_some() {
            let row: Vec<AnyElement> = iter.by_ref().take(columns).collect();
            rows.push(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(COLUMN_GAP))
                    .children(row)
                    .into_any_element(),
            );
        }
        rows.extend(wide);
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(ROW_GAP))
            .w_full()
            .child(nav::elements::region_probe(GRID_REGION_ID))
            .children(rows)
            .into_any_element()
    }
}

/// Moves the header's focus from `source` to `target` after the next
/// frame, only while the source still has the focus.
fn restore_header_focus(source: &str, target: &str, window: &mut Window) {
    if nav::current_focus_id().as_deref() != Some(source) {
        return;
    }
    nav::request_focus_when_available(target, window);
}
