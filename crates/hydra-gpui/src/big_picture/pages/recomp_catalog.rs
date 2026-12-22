//! Dev-OS fork: Big Picture RecompLauncher catalog page (`/recompilations`).
//!
//! Marelle's look: the title and the choices on one line, seven covers a
//! row, their line under them, and the "Sort and filter" panel on the right,
//! a layer of its own. A opens a port, X installs or plays it, Y opens the
//! panel.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderImage,
    ScrollHandle, StatefulInteractiveElement, Styled, Window, div, px,
};
use hydra_bp_data::toast::{FallbackVisual, ToastOptions, ToastType};
use hydra_bp_nav::layout::RECOMP_CATALOG_REGION_ID;
use hydra_bp_nav::screen_actions::ScreenActionDefinition;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_emulators::recompilation as recomp;
use hydra_recomp::model::Catalog;
use hydra_recomp::query::{InstallInfo, Query, QueryResult, ResultItem, SortBy};

use crate::big_picture::components::input::{Input, InputState};
use crate::big_picture::components::{
    catalogue_tile::{self, Face},
    filter_panel,
};
use crate::big_picture::nav::{
    self, Handler, ItemActions,
    elements::{FocusItem, Group, Layer},
};
use crate::big_picture::theme;
use crate::marelle;
use crate::pages::recomp_words as words;

const PAGE_SIZE: usize = 70;
const SCROLL_ID: &str = "recomp-catalog-scroll";
const SEARCH_PILL_ID: &str = "recomp-pill-search";
const FILTER_PILL_ID: &str = "recomp-pill-filters";
const ALL_PILL_ID: &str = "recomp-pill-all";
const EASY_PILL_ID: &str = "recomp-pill-easy";
const MP_PILL_ID: &str = "recomp-pill-mp";
const HANDHELD_PILL_ID: &str = "recomp-pill-handheld";
const INSTALLED_PILL_ID: &str = "recomp-pill-installed";
const DRAWER_SORT_ID: &str = "recomp-drawer-sort";
const DRAWER_ORIGIN_ID: &str = "recomp-drawer-origin";
const DRAWER_GENRE_ID: &str = "recomp-drawer-genre";
const DRAWER_HANDHELD_ID: &str = "recomp-drawer-handheld";
const DRAWER_UPDATES_ID: &str = "recomp-drawer-updates";
const DRAWER_CLOSE_ID: &str = "recomp-drawer-close";
const DRAWER_REGION_ID: &str = "recomp-filter-drawer-region";
const PANEL_SCROLL_ID: &str = "recomp-filter-drawer-scroll";
const PICKER_FIRST_ID: &str = "recomp-choice-first";
const SEARCH_INPUT_ID: &str = "recomp-search-input";

fn fr() -> bool {
    crate::app::i18n().language().starts_with("fr")
}

fn t(en: &'static str, fr_text: &'static str) -> &'static str {
    if fr() { fr_text } else { en }
}

#[derive(Default)]
enum Load {
    #[default]
    Loading,
    Ready(Arc<Catalog>),
    Error(String),
}

/// A choice the panel shows as a list.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Picker {
    Sort,
    Origin,
    Genre,
}

impl Picker {
    /// The row that opens it, which takes the focus back.
    fn row_id(self) -> &'static str {
        match self {
            Picker::Sort => DRAWER_SORT_ID,
            Picker::Origin => DRAWER_ORIGIN_ID,
            Picker::Genre => DRAWER_GENRE_ID,
        }
    }
}

struct State {
    load: Load,
    installed: HashMap<String, InstallInfo>,
    query: Query,
    search_open: bool,
    drawer_open: bool,
    /// The list open in the panel.
    picker: Option<Picker>,
    panel_scroll: ScrollHandle,
    search_input: Option<Rc<InputState>>,
    images: HashMap<String, Option<Arc<RenderImage>>>,
    scroll: ScrollHandle,
    needs_entry_focus: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            load: Load::Loading,
            installed: HashMap::new(),
            query: Query {
                os: Some(hydra_recomp::release::current_os()),
                limit: Some(PAGE_SIZE),
                ..Query::default()
            },
            search_open: false,
            drawer_open: false,
            picker: None,
            panel_scroll: ScrollHandle::new(),
            search_input: None,
            images: HashMap::new(),
            scroll: ScrollHandle::new(),
            needs_entry_focus: true,
        }
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn notify_bp(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

fn installed_map() -> HashMap<String, InstallInfo> {
    let db = crate::app::db();
    let downloads = crate::pages::recompilation::downloads_path();
    let entries: Vec<(String, String)> = db
        .entries(hydra_db::keys::RECOMPILATION_INSTALLS)
        .unwrap_or_default();
    entries
        .into_iter()
        .filter_map(|(slug, _)| {
            let object_id = format!("{}{slug}", hydra_recomp::OBJECT_ID_PREFIX);
            let r = recomp::Ref::parse(&object_id, &slug)?;
            let state = recomp::install_state(&db, &r, &downloads);
            state.installed.then(|| {
                (
                    slug,
                    InstallInfo {
                        version: state.version,
                        adopted: false,
                    },
                )
            })
        })
        .collect()
}

fn ensure_loaded() {
    let start = STATE.with(|s| {
        let s = s.borrow();
        matches!(s.load, Load::Loading)
    });
    if !start {
        return;
    }
    let map = installed_map();
    STATE.with(|s| {
        s.borrow_mut().installed = map;
    });

    std::thread::spawn(move || {
        let dir = hydra_recomp::default_cache_dir();
        if let Some((local_arc, _)) = hydra_recomp::fetch::shared_or_disk(&dir) {
            crate::ui_thread::invoke(move |cx| {
                STATE.with(|s| {
                    s.borrow_mut().load = Load::Ready(local_arc);
                });
                notify_bp(cx);
            });
            if let Ok(fresh_arc) =
                hydra_recomp::fetch::refresh_shared(&hydra_store::http_client(), &dir)
            {
                crate::ui_thread::invoke(move |cx| {
                    STATE.with(|s| {
                        s.borrow_mut().load = Load::Ready(fresh_arc);
                    });
                    notify_bp(cx);
                });
            }
            return;
        }

        match hydra_recomp::fetch::refresh_shared(&hydra_store::http_client(), &dir) {
            Ok(fresh_arc) => {
                crate::ui_thread::invoke(move |cx| {
                    STATE.with(|s| {
                        s.borrow_mut().load = Load::Ready(fresh_arc);
                    });
                    notify_bp(cx);
                });
            }
            Err(err) => {
                crate::ui_thread::invoke(move |cx| {
                    STATE.with(|s| {
                        s.borrow_mut().load = Load::Error(err);
                    });
                    notify_bp(cx);
                });
            }
        }
    });
}

fn refresh_installed_flags() {
    let map = installed_map();
    STATE.with(|s| {
        s.borrow_mut().installed = map;
    });
}

fn retry_load() {
    STATE.with(|s| {
        s.borrow_mut().load = Load::Loading;
    });
    ensure_loaded();
}

fn ensure_image(url: &str, max_width: u32) -> Option<Arc<RenderImage>> {
    if url.trim().is_empty() {
        return None;
    }
    let key = format!("{max_width}:{url}");
    let cached = STATE.with(|s| s.borrow().images.get(&key).cloned());
    if let Some(hit) = cached {
        return hit;
    }
    STATE.with(|s| {
        s.borrow_mut().images.insert(key.clone(), None);
    });
    let owned_url = url.to_string();
    crate::images::load_max_width(owned_url, max_width, move |image, cx| {
        let loaded = Some(image);
        STATE.with(|s| {
            s.borrow_mut().images.insert(key, loaded);
        });
        notify_bp(cx);
    });
    None
}

fn quick_install_or_play(row: &ResultItem, cx: &mut App) {
    let item = row.item.clone();
    let Some(r) = recomp::Ref::parse(&item.object_id, &item.slug) else {
        return;
    };
    let installed = row.installed && !row.update_available;
    let mut opts = ToastOptions::default();
    opts.fallback_visual = Some(FallbackVisual::Downloads);
    crate::big_picture::components::toast::show(ToastType::Success, item.name.clone(), opts, cx);

    let h = crate::pages::recompilation::handles();
    std::thread::spawn(move || {
        let res = crate::pages::recompilation::with_ctx(&h, |ctx| {
            if installed {
                recomp::play(ctx, &r)
            } else {
                let _ = hydra_core::library_actions::add_to_library(
                    &h.db,
                    &h.api,
                    "launchbox",
                    &item.object_id,
                    &item.name,
                    item.origin_name.as_deref(),
                );
                recomp::install(ctx, &r, None)
            }
        });
        crate::ui_thread::invoke(move |cx| {
            refresh_installed_flags();
            crate::big_picture::library::reload(cx);
            crate::shell::reload_library(cx);
            if !res.ok {
                let mut err_opts = ToastOptions::default();
                err_opts.message = res.reason;
                crate::big_picture::components::toast::show(
                    ToastType::Error,
                    item.name,
                    err_opts,
                    cx,
                );
            }
            notify_bp(cx);
        });
    });
}

fn sort_label(sort: SortBy) -> &'static str {
    match sort {
        SortBy::Popular => t("Popular", "Populaires"),
        SortBy::Stars => t("Stars", "Étoiles GitHub"),
        SortBy::Recent => t("Recently updated", "Mis à jour récemment"),
        SortBy::Added => t("Recently added", "Ajouts récents"),
        SortBy::Name => t("Name", "Nom A-Z"),
    }
}

fn open_details(object_id: &str, slug: &str, cx: &mut App) {
    crate::big_picture::navigate(&format!("/recompilation/{object_id}/{slug}"), cx);
}

fn pill(
    id: &str,
    face: Face,
    active: bool,
    overrides: FocusOverrides,
    handler: Handler,
) -> AnyElement {
    catalogue_tile::choice(id, face, active, overrides, false, handler)
}

/// Something is chosen that only the panel shows.
fn in_panel(query: &Query) -> bool {
    query.origin.is_some() || query.genre.is_some() || query.updates_only || query.new_only
}

fn edit_query(edit: impl FnOnce(&mut Query), cx: &mut App) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        edit(&mut s.query);
        s.query.limit = Some(PAGE_SIZE);
        s.scroll.set_offset(gpui::point(px(0.), px(0.)));
    });
    notify_bp(cx);
}

/// Every filter off, the search too; the order stays.
fn clear_filters(cx: &mut App) {
    let input = STATE.with(|s| s.borrow().search_input.clone());
    if let Some(input) = input {
        input.set_value("", cx);
    }
    edit_query(
        |query| {
            *query = Query {
                os: query.os.clone(),
                limit: Some(PAGE_SIZE),
                sort_by: query.sort_by,
                ..Query::default()
            };
        },
        cx,
    );
}

fn open_drawer(cx: &mut App) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.drawer_open = true;
        s.picker = None;
        s.panel_scroll.set_offset(gpui::point(px(0.), px(0.)));
    });
    notify_bp(cx);
}

/// Closes the panel; its layer gives the focus back.
fn close_drawer(cx: &mut App) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.drawer_open = false;
        s.picker = None;
    });
    notify_bp(cx);
}

/// Opens a list of the panel, or goes back to the rows with `None`.
fn show_picker(next: Option<Picker>, cx: &mut App) {
    let before = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.panel_scroll.set_offset(gpui::point(px(0.), px(0.)));
        std::mem::replace(&mut s.picker, next)
    });
    let target = match next {
        Some(_) => PICKER_FIRST_ID,
        None => before.map_or(DRAWER_SORT_ID, Picker::row_id),
    };
    filter_panel::focus_when_drawn(target);
    notify_bp(cx);
}

/// One line of a list of the panel.
fn choice(
    index: usize,
    label: String,
    on: bool,
    pick: impl Fn(&mut Query) + 'static,
) -> AnyElement {
    let id = if index == 0 {
        PICKER_FIRST_ID.to_string()
    } else {
        format!("recomp-choice-{index}")
    };
    filter_panel::row(
        &id,
        if on { "check-circle-fill" } else { "circle" },
        label,
        "",
        on,
        false,
        FocusOverrides::new(),
        Handler::new(move |_, cx| {
            edit_query(&pick, cx);
            show_picker(None, cx);
        }),
    )
}

/// The panel's rows, or the list open in it.
fn panel_rows(
    query: &Query,
    picker: Option<Picker>,
    result: Option<&QueryResult>,
) -> Vec<AnyElement> {
    let origins = result.map(|r| r.origins.as_slice()).unwrap_or_default();
    let genres = result.map(|r| r.genres.as_slice()).unwrap_or_default();
    let origin_name = |id: &str| {
        origins
            .iter()
            .find(|o| o.id == id)
            .map_or_else(|| id.to_string(), |o| o.name.clone())
    };
    match picker {
        Some(Picker::Sort) => {
            let mut rows = vec![filter_panel::title(t("Sort by", "Trier")).into_any_element()];
            for (i, sort) in [
                SortBy::Popular,
                SortBy::Stars,
                SortBy::Recent,
                SortBy::Added,
                SortBy::Name,
            ]
            .into_iter()
            .enumerate()
            {
                rows.push(choice(
                    i,
                    sort_label(sort).into(),
                    query.sort_by == sort,
                    move |q| q.sort_by = sort,
                ));
            }
            rows
        }
        Some(Picker::Origin) => {
            let mut rows = vec![
                filter_panel::title(t("Original console", "Console d'origine")).into_any_element(),
                choice(0, t("All", "Toutes").into(), query.origin.is_none(), |q| {
                    q.origin = None
                }),
            ];
            for (i, origin) in origins.iter().enumerate() {
                let id = origin.id.clone();
                rows.push(choice(
                    i + 1,
                    origin.name.clone(),
                    query.origin.as_ref() == Some(&id),
                    move |q| q.origin = Some(id.clone()),
                ));
            }
            rows
        }
        Some(Picker::Genre) => {
            let mut rows = vec![
                filter_panel::title("Genre").into_any_element(),
                choice(0, t("All", "Tous").into(), query.genre.is_none(), |q| {
                    q.genre = None
                }),
            ];
            for (i, genre) in genres.iter().enumerate() {
                let id = genre.id.clone();
                rows.push(choice(
                    i + 1,
                    words::genre(&id),
                    query.genre.as_ref() == Some(&id),
                    move |q| q.genre = Some(id.clone()),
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
                    Handler::new(move |_, cx| show_picker(Some(picker), cx)),
                )
            };
            let switch = |id, glyph, title: &'static str, on, flip: fn(&mut Query)| {
                filter_panel::toggle(
                    id,
                    glyph,
                    title,
                    on,
                    Handler::new(move |_, cx| edit_query(flip, cx)),
                )
            };
            let count = result.map_or(0, |r| r.total);
            let see = match count {
                0 => t("No port matches", "Aucune recomp ne correspond").to_string(),
                1 => t("See 1 recomp", "Voir 1 recomp").to_string(),
                n => format!("{} {n} recomps", t("See", "Voir")),
            };
            vec![
                filter_panel::title(t("Sort and filter", "Trier et filtrer")).into_any_element(),
                opens(
                    DRAWER_SORT_ID,
                    "sort-ascending",
                    t("Sort by", "Trier"),
                    sort_label(query.sort_by).into(),
                    query.sort_by != SortBy::Popular,
                    Picker::Sort,
                ),
                opens(
                    DRAWER_ORIGIN_ID,
                    "game-controller",
                    t("Original console", "Console d'origine"),
                    query
                        .origin
                        .as_deref()
                        .map_or_else(|| t("All", "Toutes").into(), origin_name),
                    query.origin.is_some(),
                    Picker::Origin,
                ),
                opens(
                    DRAWER_GENRE_ID,
                    "squares-four",
                    "Genre",
                    query
                        .genre
                        .as_deref()
                        .map_or_else(|| t("All", "Tous").into(), words::genre),
                    query.genre.is_some(),
                    Picker::Genre,
                ),
                switch(
                    "recomp-drawer-easy",
                    "check-circle",
                    t("Easy setup", "Configuration facile"),
                    query.easy_only,
                    |q| q.easy_only = !q.easy_only,
                ),
                switch(
                    DRAWER_HANDHELD_ID,
                    "monitor",
                    t("Great on a handheld", "Pour console portable"),
                    query.handheld_only,
                    |q| q.handheld_only = !q.handheld_only,
                ),
                switch(
                    "recomp-drawer-new",
                    "sparkle",
                    t("New ones", "Nouveautés"),
                    query.new_only,
                    |q| q.new_only = !q.new_only,
                ),
                switch(
                    DRAWER_UPDATES_ID,
                    "arrows-clockwise",
                    t("Updates available", "Mises à jour disponibles"),
                    query.updates_only,
                    |q| q.updates_only = !q.updates_only,
                ),
                div()
                    .pt(px(8.))
                    .child(filter_panel::button(
                        DRAWER_CLOSE_ID,
                        see,
                        None,
                        filter_panel::Tone::Main,
                        true,
                        FocusOverrides::new(),
                        Handler::new(|_, cx| close_drawer(cx)),
                    ))
                    .into_any_element(),
            ]
        }
    }
}

fn cover_card(
    row: &ResultItem,
    size: (f32, f32),
    device_w: u32,
    overrides: FocusOverrides,
) -> AnyElement {
    let focus_id = format!("recomp-card:{}", row.item.slug);
    let cover_src = row
        .item
        .cover_url
        .as_deref()
        .or(row.item.hero_url.as_deref())
        .unwrap_or("");
    let cover_img = ensure_image(cover_src, device_w);

    let obj = row.item.object_id.clone();
    let slug = row.item.slug.clone();
    let open = Handler::new(move |_, cx| {
        open_details(&obj, &slug, cx);
    });

    let row_x = row.clone();

    let mut card_actions = ItemActions::default();
    card_actions.press.x = Some(Handler::new(move |_, cx| {
        quick_install_or_play(&row_x, cx);
    }));

    FocusItem::new(focus_id.clone())
        .label(row.item.name.clone())
        .on_click(open)
        .accept_mouse_in_gamepad_mode()
        .navigation_overrides(overrides)
        .actions(card_actions)
        .wrap(catalogue_tile::cover(
            &focus_id,
            size,
            cover_img,
            words::badge(&row.item, row.installed, row.update_available)
                .map(|(label, color)| (label, color, words::badge_ink(color))),
            row.item.name.clone(),
            words::under_cover(&row.item),
        ))
        .into_any_element()
}

pub fn render(window: &mut Window, cx: &mut App) -> AnyElement {
    let (page, panel) = Group::vertical(RECOMP_CATALOG_REGION_ID)
        .scope(|| nav::elements::in_scroll(SCROLL_ID, || render_page(window, cx)));
    // the panel is a layer of its own, outside the page's region
    div()
        .relative()
        .size_full()
        .child(page)
        .children(panel.map(|panel| render_panel(panel, window)))
        .into_any_element()
}

/// What the open panel shows.
struct Panel {
    query: Query,
    picker: Option<Picker>,
    result: Option<QueryResult>,
}

fn render_panel(panel: Panel, window: &mut Window) -> AnyElement {
    let scroll = STATE.with(|s| s.borrow().panel_scroll.clone());
    Layer::new("recomp-filter-drawer-layer")
        .root_region(DRAWER_REGION_ID)
        .initial_focus(DRAWER_SORT_ID)
        .scope(|| {
            nav::elements::without_region(|| {
                Group::vertical(DRAWER_REGION_ID).scope(|| {
                    nav::elements::in_scroll(PANEL_SCROLL_ID, || {
                        filter_panel::panel(
                            "recomp-filter-drawer-veil",
                            DRAWER_REGION_ID,
                            PANEL_SCROLL_ID,
                            &scroll,
                            Handler::new(|_, cx| close_drawer(cx)),
                            panel_rows(&panel.query, panel.picker, panel.result.as_ref()),
                            window,
                        )
                    })
                })
            })
        })
}

/// The page, and what its panel shows when it is open.
fn render_page(window: &mut Window, cx: &mut App) -> (AnyElement, Option<Panel>) {
    ensure_loaded();

    // Ensure search InputState exists and is subscribed once
    let search_input = STATE.with(|s| {
        let mut s = s.borrow_mut();
        if let Some(existing) = &s.search_input {
            return existing.clone();
        }
        let state = Rc::new(InputState::new_in(cx));
        let text = state.text.clone();
        cx.subscribe(
            &text,
            |st, _: &gpui_elements::editable_text::TextChanged, cx| {
                let value = st.read(cx).as_str().to_string();
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    if s.query.search != value {
                        s.query.search = value;
                        s.query.limit = Some(PAGE_SIZE);
                    }
                });
                notify_bp(cx);
            },
        )
        .detach();
        s.search_input = Some(state.clone());
        state
    });

    let snap = STATE.with(|s| {
        let s = s.borrow();
        let catalog = match &s.load {
            Load::Loading => None,
            Load::Ready(c) => Some(Ok(c.clone())),
            Load::Error(e) => Some(Err(e.clone())),
        };
        (
            catalog,
            s.installed.clone(),
            s.query.clone(),
            s.picker,
            s.search_open,
            s.drawer_open,
            s.scroll.clone(),
            s.needs_entry_focus,
        )
    });
    let (
        catalog_res,
        installed,
        query,
        picker,
        search_open,
        drawer_open,
        scroll,
        needs_entry_focus,
    ) = snap;

    if needs_entry_focus {
        STATE.with(|s| s.borrow_mut().needs_entry_focus = false);
        let already = nav::current_focus_id().is_some_and(|id| id.starts_with("recomp-"));
        if !already {
            nav::set_focus(ALL_PILL_ID, window);
        }
    }

    let viewport = window.viewport_size();
    let vw = f32::from(viewport.width).max(1.);
    let side_pad = theme::spacing(16.);
    let grid_w = (vw - 2. * side_pad).max(1.);
    let cols = catalogue_tile::columns(vw);
    let (card_w, cover_h) = catalogue_tile::cover_size(grid_w, cols, window.scale_factor());
    let device_w = ((card_w * window.scale_factor()).round() as u32).max(200);

    let (result_opt, load_error): (Option<QueryResult>, Option<String>) = match catalog_res {
        None => (None, None),
        Some(Err(e)) => (None, Some(e)),
        Some(Ok(catalog)) => {
            let now = chrono::Utc::now();
            let qr = hydra_recomp::query::run(&catalog, &installed, &query, now);
            (Some(qr), None)
        }
    };

    let visible_items = result_opt
        .as_ref()
        .map(|r| r.items.clone())
        .unwrap_or_default();
    let total = result_opt.as_ref().map_or(0, |r| r.total);
    let capped =
        visible_items.len() < total && visible_items.len() >= hydra_recomp::query::MAX_LIMIT;
    // the next ones come before the end is reached
    if visible_items.len() < total && !capped {
        let last_rows = visible_items.len().saturating_sub(cols * 3);
        let near = nav::current_focus_id().is_some_and(|id| {
            visible_items[last_rows..]
                .iter()
                .any(|r| id.strip_prefix("recomp-card:") == Some(r.item.slug.as_str()))
        });
        let left = f32::from(scroll.max_offset().y) + f32::from(scroll.offset().y);
        let scrolled = f32::from(scroll.offset().y) < 0. && left < cover_h * 2.;
        if near || scrolled {
            STATE.with(|s| {
                let query = &mut s.borrow_mut().query;
                let next = visible_items.len() + PAGE_SIZE;
                query.limit = Some(next.min(hydra_recomp::query::MAX_LIMIT));
            });
            window.request_animation_frame();
        }
    }
    let header_up = FocusOverrideTarget::Region {
        region_id: crate::big_picture::nav::layout::BIG_PICTURE_HEADER_REGION_ID.into(),
        entry_direction: Some(FocusDirection::Down),
        initial_focus_id: crate::big_picture::layout::header::entry_focus_id(),
        prefer_remembered_focus: None,
    };

    let first_card_id = visible_items
        .first()
        .map(|r| format!("recomp-card:{}", r.item.slug));
    let pill_down = first_card_id
        .clone()
        .map(FocusOverrideTarget::item)
        .unwrap_or(FocusOverrideTarget::Region {
            region_id: RECOMP_CATALOG_REGION_ID.into(),
            entry_direction: Some(FocusDirection::Down),
            initial_focus_id: None,
            prefer_remembered_focus: None,
        });

    let all_active = !query.easy_only
        && !query.multiplayer_only
        && !query.handheld_only
        && !query.installed_only
        && !in_panel(&query);

    let pills_row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(10.))
        .child(pill(
            SEARCH_PILL_ID,
            Face::Icon("magnifying-glass", t("Search", "Rechercher").into()),
            search_open || !query.search.is_empty(),
            FocusOverrides::new()
                .with(FocusDirection::Up, header_up.clone())
                .with(
                    FocusDirection::Right,
                    FocusOverrideTarget::item(FILTER_PILL_ID),
                )
                .with(FocusDirection::Down, pill_down.clone()),
            Handler::new(|_, cx| {
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.search_open = !s.search_open;
                });
                notify_bp(cx);
            }),
        ))
        .child(pill(
            FILTER_PILL_ID,
            Face::Icon("funnel", t("Sort & filter", "Trier et filtrer").into()),
            drawer_open || in_panel(&query),
            FocusOverrides::new()
                .with(FocusDirection::Up, header_up.clone())
                .with(
                    FocusDirection::Left,
                    FocusOverrideTarget::item(SEARCH_PILL_ID),
                )
                .with(
                    FocusDirection::Right,
                    FocusOverrideTarget::item(ALL_PILL_ID),
                )
                .with(FocusDirection::Down, pill_down.clone()),
            Handler::new(|_, cx| open_drawer(cx)),
        ))
        .child(pill(
            ALL_PILL_ID,
            Face::Words(t("All", "Tout").into()),
            all_active,
            FocusOverrides::new()
                .with(FocusDirection::Up, header_up.clone())
                .with(
                    FocusDirection::Left,
                    FocusOverrideTarget::item(FILTER_PILL_ID),
                )
                .with(
                    FocusDirection::Right,
                    FocusOverrideTarget::item(EASY_PILL_ID),
                )
                .with(FocusDirection::Down, pill_down.clone()),
            Handler::new(|_, cx| clear_filters(cx)),
        ))
        .child(pill(
            EASY_PILL_ID,
            Face::Words(t("Easy setup", "Configuration facile").into()),
            query.easy_only,
            FocusOverrides::new()
                .with(FocusDirection::Up, header_up.clone())
                .with(FocusDirection::Left, FocusOverrideTarget::item(ALL_PILL_ID))
                .with(FocusDirection::Right, FocusOverrideTarget::item(MP_PILL_ID))
                .with(FocusDirection::Down, pill_down.clone()),
            Handler::new(|_, cx| {
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.query.easy_only = !s.query.easy_only;
                });
                notify_bp(cx);
            }),
        ))
        .child(pill(
            MP_PILL_ID,
            Face::Words(t("Multiplayer", "Multijoueur").into()),
            query.multiplayer_only,
            FocusOverrides::new()
                .with(FocusDirection::Up, header_up.clone())
                .with(
                    FocusDirection::Left,
                    FocusOverrideTarget::item(EASY_PILL_ID),
                )
                .with(
                    FocusDirection::Right,
                    FocusOverrideTarget::item(HANDHELD_PILL_ID),
                )
                .with(FocusDirection::Down, pill_down.clone()),
            Handler::new(|_, cx| {
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.query.multiplayer_only = !s.query.multiplayer_only;
                });
                notify_bp(cx);
            }),
        ))
        .child(pill(
            HANDHELD_PILL_ID,
            Face::Words(t("Handheld", "Console portable").into()),
            query.handheld_only,
            FocusOverrides::new()
                .with(FocusDirection::Up, header_up.clone())
                .with(FocusDirection::Left, FocusOverrideTarget::item(MP_PILL_ID))
                .with(
                    FocusDirection::Right,
                    FocusOverrideTarget::item(INSTALLED_PILL_ID),
                )
                .with(FocusDirection::Down, pill_down.clone()),
            Handler::new(|_, cx| {
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.query.handheld_only = !s.query.handheld_only;
                });
                notify_bp(cx);
            }),
        ))
        .child(pill(
            INSTALLED_PILL_ID,
            Face::Words(t("Installed", "Installés").into()),
            query.installed_only,
            FocusOverrides::new()
                .with(FocusDirection::Up, header_up)
                .with(
                    FocusDirection::Left,
                    FocusOverrideTarget::item(HANDHELD_PILL_ID),
                )
                .with(FocusDirection::Down, pill_down),
            Handler::new(|_, cx| {
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.query.installed_only = !s.query.installed_only;
                });
                notify_bp(cx);
            }),
        ));

    // Optional inline search input bar when open
    let search_bar = search_open.then(|| {
        let input_el = Input {
            state: &search_input,
            focus_id: SEARCH_INPUT_ID,
            placeholder: t(
                "Search recompilations by name, game or console...",
                "Rechercher par titre, jeu ou console...",
            )
            .into(),
            icon_left: Some("magnifying-glass"),
            navigation_overrides: None,
            collapsed: false,
        }
        .render(window);
        div().pt(px(2.)).max_w(px(grid_w.min(540.))).child(input_el)
    });

    // Grid body
    let body: AnyElement = if let Some(err) = load_error {
        div()
            .w_full()
            .py(px(64.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(16.))
                    .text_color(theme::text())
                    .child(format!(
                        "{}: {err}",
                        t("Catalog unavailable", "Catalogue indisponible")
                    )),
            )
            .child(pill(
                "recomp-retry-btn",
                Face::Words(t("Retry", "Réessayer").into()),
                true,
                FocusOverrides::new(),
                Handler::new(|_, _| retry_load()),
            ))
            .into_any_element()
    } else if result_opt.is_none() {
        div()
            .w_full()
            .py(px(64.))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(15.))
            .text_color(theme::text_secondary())
            .child(t(
                "Loading recompilations catalog...",
                "Chargement des recompilations...",
            ))
            .into_any_element()
    } else if visible_items.is_empty() {
        div()
            .w_full()
            .py(px(64.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(18.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::text())
                    .child(t(
                        "No matching ports",
                        "Aucune recompilation correspondante",
                    )),
            )
            .child(pill(
                "recomp-empty-reset",
                Face::Words(t("Reset filters", "Réinitialiser les filtres").into()),
                true,
                FocusOverrides::new(),
                Handler::new(|_, cx| clear_filters(cx)),
            ))
            .into_any_element()
    } else {
        let mut cards = Vec::with_capacity(visible_items.len());
        let len = visible_items.len();
        for (i, row) in visible_items.iter().enumerate() {
            let mut overrides = FocusOverrides::new();
            if i < cols {
                overrides =
                    overrides.with(FocusDirection::Up, FocusOverrideTarget::item(ALL_PILL_ID));
            } else {
                let up_slug = &visible_items[i - cols].item.slug;
                overrides = overrides.with(
                    FocusDirection::Up,
                    FocusOverrideTarget::item(&format!("recomp-card:{up_slug}")),
                );
            }
            if i + cols < len {
                let down_slug = &visible_items[i + cols].item.slug;
                overrides = overrides.with(
                    FocusDirection::Down,
                    FocusOverrideTarget::item(&format!("recomp-card:{down_slug}")),
                );
            }
            if i > 0 {
                let left_slug = &visible_items[i - 1].item.slug;
                overrides = overrides.with(
                    FocusDirection::Left,
                    FocusOverrideTarget::item(&format!("recomp-card:{left_slug}")),
                );
            }
            if i + 1 < len {
                let right_slug = &visible_items[i + 1].item.slug;
                overrides = overrides.with(
                    FocusDirection::Right,
                    FocusOverrideTarget::item(&format!("recomp-card:{right_slug}")),
                );
            }
            cards.push(cover_card(row, (card_w, cover_h), device_w, overrides));
        }

        div()
            .w_full()
            .flex()
            .flex_wrap()
            .gap_x(px(catalogue_tile::GAP))
            .gap_y(px(22.))
            .children(cards)
            .into_any_element()
    };

    let mut actions = nav::ScreenActionSet::default();
    if drawer_open {
        actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(
            move |_, cx| match picker {
                Some(_) => show_picker(None, cx),
                None => close_drawer(cx),
            },
        )));
        actions.press.x = Some(ScreenActionDefinition::Handler(Handler::new(|_, cx| {
            clear_filters(cx)
        })));
    } else {
        actions.press.y = Some(ScreenActionDefinition::Handler(Handler::new(|_, cx| {
            open_drawer(cx)
        })));
    }
    nav::screen_actions("recomp-catalog-actions", actions);

    let page = div()
        .relative()
        .size_full()
        .child(nav::elements::region_probe(RECOMP_CATALOG_REGION_ID))
        .child(nav::elements::scroll_probe(SCROLL_ID, &scroll))
        .child(
            div()
                .id("recomp-catalog-page")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .px(px(side_pad))
                .pt(px(16.))
                .pb(px(44.))
                .flex()
                .flex_col()
                .gap(px(18.))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(14.))
                        .child(marelle::title(t("Recompilations", "Recompilations"), 36.))
                        .child(pills_row),
                )
                .children(search_bar)
                .child(body)
                .children(capped.then(|| {
                    div()
                        .text_size(px(15.))
                        .text_color(theme::text_secondary())
                        .child(t(
                            "Search or filter to see the others.",
                            "Cherchez ou filtrez pour voir les autres.",
                        ))
                })),
        )
        .into_any_element();
    let panel = drawer_open.then_some(Panel {
        query,
        picker,
        result: result_opt,
    });
    (page, panel)
}
