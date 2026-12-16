//! Dev-OS fork: the RecompLauncher catalog in Big Picture
//! (`/recompilations`), for the controller: filters on one row, the ports
//! in a list, A installs, plays or updates the focused port.
//!
//! Its state lives here (a thread local on the UI thread), so upstream's
//! `Pages` only routes to it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    ScrollHandle, StatefulInteractiveElement, Styled, Window, div, px,
};
use hydra_emulators::recompilation as recomp;
use hydra_recomp::filters::{RecompStatus, is_recently_added};
use hydra_recomp::model::Catalog;
use hydra_recomp::query::{InstallInfo, Query, QueryResult, ResultItem, SortBy};

use crate::big_picture::app::BigPicture;
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group},
};
use crate::big_picture::theme;

const SCROLL_ID: &str = "recomp-catalog-scroll";
const FILTERS_REGION: &str = "recomp-catalog-filters";
const LIST_REGION: &str = "recomp-catalog-list";
const PAGE_SIZE: usize = 40;

fn fr() -> bool {
    crate::app::i18n().language().starts_with("fr")
}

fn t(en: &'static str, fr_text: &'static str) -> &'static str {
    if fr() { fr_text } else { en }
}

#[derive(Clone, PartialEq)]
enum Busy {
    Installing,
    Failed(String),
}

#[derive(Default)]
struct State {
    catalog: Option<Arc<Catalog>>,
    loading: bool,
    query: Query,
    this_pc: bool,
    new_only: bool,
    installed: HashMap<String, InstallInfo>,
    busy: HashMap<String, Busy>,
    cached: Option<(String, QueryResult)>,
    images: HashMap<String, Option<Arc<gpui::RenderImage>>>,
    scroll: ScrollHandle,
    initialized: bool,
    /// The last focused port, shown in the side panel.
    selected: Option<String>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// Re-renders Big Picture.
fn refresh(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

fn installed_ports() -> HashMap<String, InstallInfo> {
    let db = crate::app::db();
    let downloads = crate::pages::recompilation::downloads_path();
    db.entries::<String>(hydra_db::keys::RECOMPILATION_INSTALLS)
        .unwrap_or_default()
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

/// Loads the shared catalog (memory or disk) and the installed ports.
fn load(_cx: &mut App) {
    if with_state(|s| s.loading) {
        return;
    }
    with_state(|s| s.loading = true);
    crate::ui_thread::spawn(
        "bp-recomp-catalog",
        || {
            let dir = hydra_recomp::default_cache_dir();
            let catalog = hydra_recomp::fetch::shared_or_disk(&dir)
                .map(|(c, _)| c)
                .or_else(|| {
                    hydra_recomp::fetch::refresh_shared(&hydra_store::http_client(), &dir).ok()
                });
            (catalog, installed_ports())
        },
        |(catalog, installed), cx| {
            with_state(|s| {
                s.loading = false;
                s.catalog = catalog;
                s.installed = installed;
                s.cached = None;
            });
            refresh(cx);
        },
    );
}

fn result(s: &mut State) -> Option<QueryResult> {
    let catalog = s.catalog.clone()?;
    let key = format!(
        "{:?}|{}|{}|{}",
        s.query,
        s.this_pc,
        s.new_only,
        s.installed.len()
    );
    if let Some((k, r)) = &s.cached
        && *k == key
    {
        return Some(r.clone());
    }
    let mut query = s.query.clone();
    if s.this_pc {
        query.os = Some(hydra_recomp::release::current_os());
    }
    let now = chrono::Utc::now();
    let mut found = hydra_recomp::query::run(&catalog, &s.installed, &query, now);
    if s.new_only {
        query.limit = Some(200);
        found.items = hydra_recomp::query::run(&catalog, &s.installed, &query, now)
            .items
            .into_iter()
            .filter(|i| is_recently_added(&i.item.added_at, now))
            .collect();
        found.total = found.items.len();
    }
    s.cached = Some((key, found.clone()));
    Some(found)
}

fn change(cx: &mut App, f: impl FnOnce(&mut State)) {
    with_state(|s| {
        f(s);
        s.query.limit = Some(PAGE_SIZE);
    });
    refresh(cx);
}

/// Dev-OS fork: one game of an installed multi-game pack.
fn play_pack_game(row: &ResultItem, game: String) {
    let item = &row.item;
    let Some(r) = recomp::Ref::parse(&item.object_id, &item.slug) else {
        return;
    };
    let slug = item.slug.clone();
    let h = crate::pages::recompilation::handles();
    crate::ui_thread::spawn(
        "bp-recomp-play-pack",
        move || {
            crate::pages::recompilation::with_ctx(&h, |ctx| {
                recomp::play_pack_game(ctx, &r, Some(&game))
            })
        },
        move |result, cx| {
            if !result.ok {
                let reason = result.reason.unwrap_or_else(|| "launch_failed".into());
                log::error!("[recomp-catalog] bp play pack {slug}: {reason}");
                with_state(|s| s.busy.insert(slug, Busy::Failed(reason)));
                refresh(cx);
            }
        },
    );
}

/// The "Play <game>" entries under an installed pack.
fn pack_rows(item_row: &ResultItem, index: usize) -> Vec<AnyElement> {
    let item = &item_row.item;
    if !item_row.installed || item.games.len() < 2 {
        return Vec::new();
    }
    item.games
        .iter()
        .enumerate()
        .map(|(k, game)| {
            let id = format!("recomp-pack-{}-{}", item.slug, game.id);
            let focused = nav::is_focus_visible(&id);
            let press_row = item_row.clone();
            let game_id = game.id.clone();
            let press = Handler::new(move |_, _| play_pack_game(&press_row, game_id.clone()));
            FocusItem::new(id.clone())
                .navigation_order(index as f64 + (k as f64 + 1.) / 100.)
                .primary(press.clone())
                .on_click(press)
                .wrap(
                    div()
                        .id(gpui::ElementId::Name(id.into()))
                        .px(px(theme::spacing(3.)))
                        .py(px(theme::spacing(2.)))
                        .rounded(px(theme::spacing(2.)))
                        .border_2()
                        .border_color(if focused {
                            theme::text()
                        } else {
                            theme::black(0.)
                        })
                        .bg(theme::secondary_border())
                        .text_color(theme::text())
                        .child(format!("{} {}", t("A: Play", "A : Jouer à"), game.name)),
                )
                .into_any_element()
        })
        .collect()
}

fn install(row: &ResultItem, cx: &mut App) {
    let item = &row.item;
    let Some(r) = recomp::Ref::parse(&item.object_id, &item.slug) else {
        return;
    };
    let slug = item.slug.clone();
    if row.installed && !row.update_available {
        let h = crate::pages::recompilation::handles();
        crate::ui_thread::spawn(
            "bp-recomp-play",
            move || crate::pages::recompilation::with_ctx(&h, |ctx| recomp::play(ctx, &r)),
            move |result, cx| {
                if !result.ok {
                    let reason = result.reason.unwrap_or_else(|| "launch_failed".into());
                    log::error!("[recomp-catalog] bp play {slug}: {reason}");
                    with_state(|s| s.busy.insert(slug, Busy::Failed(reason)));
                    refresh(cx);
                }
            },
        );
        return;
    }
    with_state(|s| s.busy.insert(slug.clone(), Busy::Installing));
    refresh(cx);
    let h = crate::pages::recompilation::handles();
    crate::ui_thread::spawn(
        "bp-recomp-install",
        move || crate::pages::recompilation::with_ctx(&h, |ctx| recomp::install(ctx, &r, None)),
        move |result, cx| {
            with_state(|s| {
                if result.ok {
                    s.busy.remove(&slug);
                    crate::pages::recomp_adopt::refresh_library_entries();
                } else {
                    let reason = result.reason.unwrap_or_else(|| "install_failed".into());
                    log::error!("[recomp-catalog] bp install {slug}: {reason}");
                    s.busy.insert(slug, Busy::Failed(reason));
                }
            });
            crate::ui_thread::spawn("bp-recomp-installed", installed_ports, |installed, cx| {
                with_state(|s| {
                    s.installed = installed;
                    s.cached = None;
                });
                refresh(cx);
            });
            refresh(cx);
        },
    );
}

fn request_images(urls: Vec<String>) {
    for url in urls {
        let new = with_state(|s| {
            if s.images.contains_key(&url) {
                false
            } else {
                s.images.insert(url.clone(), None);
                true
            }
        });
        if !new {
            continue;
        }
        let key = url.clone();
        let device_w = (96.0 * crate::app::scale()).ceil() as u32;
        crate::images::load_max_width(url, device_w, move |image, cx| {
            with_state(|s| s.images.insert(key, Some(image)));
            refresh(cx);
        });
    }
}

/// A focusable pill of the filter row.
fn pill(id: String, label: String, active: bool, on_press: Handler) -> AnyElement {
    let focused = nav::is_focus_visible(&id);
    FocusItem::new(id.clone())
        .primary(on_press.clone())
        .on_click(on_press)
        .wrap(
            div()
                .id(gpui::ElementId::Name(id.into()))
                .flex_none()
                .h(px(44.))
                .flex()
                .items_center()
                .justify_center()
                .whitespace_nowrap()
                .px(px(theme::spacing(4.)))
                .rounded(px(999.))
                .border_2()
                .border_color(if focused {
                    theme::text()
                } else {
                    theme::secondary_border()
                })
                .bg(if active {
                    theme::primary()
                } else {
                    theme::black(0.)
                })
                .text_color(if active {
                    theme::background()
                } else {
                    theme::text()
                })
                .child(label),
        )
        .into_any_element()
}

fn sort_label(sort: SortBy) -> &'static str {
    match sort {
        SortBy::Popular => t("Popular", "Populaires"),
        SortBy::Added => t("Recently added", "Ajoutés récemment"),
        SortBy::Recent => t("Latest release", "Dernière version"),
        SortBy::Stars => t("Stars", "Étoiles"),
        SortBy::Name => t("Name", "Nom"),
    }
}

const SORTS: [SortBy; 5] = [
    SortBy::Popular,
    SortBy::Added,
    SortBy::Recent,
    SortBy::Stars,
    SortBy::Name,
];

fn action_label(item_row: &ResultItem) -> &'static str {
    let item = &item_row.item;
    let busy = with_state(|s| s.busy.get(&item.slug).cloned());
    match (&busy, item_row.installed) {
        (Some(Busy::Installing), _) => t("Installing…", "Installation…"),
        (_, true) if item_row.update_available => t("A: Update", "A : Mettre à jour"),
        (_, true) => t("A: Play", "A : Jouer"),
        _ if item.status == Some(RecompStatus::Soon) => t("Coming soon", "Bientôt"),
        _ => t("A: Install", "A : Installer"),
    }
}

fn cover_of(item_row: &ResultItem) -> Option<Arc<gpui::RenderImage>> {
    let item = &item_row.item;
    item.cover_url
        .as_ref()
        .or(item.icon_url.as_ref())
        .and_then(|url| with_state(|s| s.images.get(url).cloned().flatten()))
}

/// One cover of the grid: focus shows it in the panel, A acts on it.
fn tile(item_row: &ResultItem, index: usize) -> AnyElement {
    let item = &item_row.item;
    let id = format!("recomp-row-{}", item.slug);
    let focused = nav::is_focus_visible(&id);
    if focused {
        with_state(|s| s.selected = Some(item.slug.clone()));
    }
    let press_row = item_row.clone();
    let press = Handler::new(move |_, cx| install(&press_row, cx));
    FocusItem::new(id.clone())
        .navigation_order(index as f64)
        .primary(press.clone())
        .on_click(press)
        .wrap(
            div()
                .id(gpui::ElementId::Name(id.into()))
                .w(gpui::relative(0.23))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .w_full()
                        .h(px(230.))
                        .rounded(px(16.))
                        .overflow_hidden()
                        .bg(theme::secondary_border())
                        .border_3()
                        .border_color(if focused {
                            theme::text()
                        } else {
                            theme::black(0.)
                        })
                        .when_some(cover_of(item_row), |d, image| {
                            d.child(crate::components::cover::cover_rounded(image, 13.))
                        }),
                )
                .child(
                    div()
                        .text_color(if item_row.installed {
                            theme::primary()
                        } else if focused {
                            theme::text()
                        } else {
                            theme::text_secondary()
                        })
                        .truncate()
                        .child(item.name.clone()),
                ),
        )
        .into_any_element()
}

/// The side panel: the selected port's cover, details and action.
fn panel(item_row: &ResultItem, index: usize, now: chrono::DateTime<chrono::Utc>) -> AnyElement {
    let item = &item_row.item;
    let busy = with_state(|s| s.busy.get(&item.slug).cloned());
    let mut badges: Vec<String> = Vec::new();
    if let Some(origin) = &item.origin_name {
        badges.push(origin.clone());
    }
    if is_recently_added(&item.added_at, now) {
        badges.push(t("New", "Nouveau").into());
    }
    if item_row.update_available {
        badges.push(t("Update", "Mise à jour").into());
    }
    if item_row.installed {
        badges.push(t("Installed", "Installé").into());
    }
    if !item.games.is_empty() {
        badges.push(format!("Pack · {}", item.games.len()));
    }
    let subtitle = [
        Some(item.author.clone()),
        Some(format!("v{}", item.version)),
        item.genre.clone(),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    div()
        .flex_none()
        .w(px(360.))
        .flex()
        .flex_col()
        .gap(px(theme::spacing(3.)))
        .p(px(theme::spacing(4.)))
        .rounded(px(22.))
        .bg(theme::surface())
        .child(
            div()
                .w_full()
                .h(px(200.))
                .rounded(px(16.))
                .overflow_hidden()
                .bg(theme::secondary_border())
                .when_some(cover_of(item_row), |d, image| {
                    d.child(crate::components::cover::cover_rounded(image, 16.))
                }),
        )
        .child(
            div()
                .text_size(px(26.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::text())
                .child(item.name.clone()),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(6.))
                .children(badges.into_iter().map(|b| {
                    div()
                        .px(px(10.))
                        .py(px(3.))
                        .rounded_full()
                        .bg(theme::secondary_border())
                        .text_size(px(14.))
                        .text_color(theme::text())
                        .child(b)
                })),
        )
        .child(div().text_color(theme::text_secondary()).child(subtitle))
        .when_some(item.blurb.clone(), |d, blurb| {
            d.child(
                div()
                    .text_color(theme::text_secondary())
                    .line_clamp(6)
                    .child(blurb),
            )
        })
        .child(
            div()
                .px(px(16.))
                .py(px(10.))
                .rounded_full()
                .bg(theme::primary())
                .text_color(gpui::rgb(0x121316))
                .font_weight(FontWeight::SEMIBOLD)
                .child(action_label(item_row)),
        )
        .children(pack_rows(item_row, index))
        .when_some(
            match busy {
                Some(Busy::Failed(reason)) => Some(reason),
                _ => None,
            },
            |d, reason| {
                d.child(
                    div()
                        .text_color(gpui::rgb(0xe11d48))
                        .child(format!("{} : {reason}", t("Failed", "Échec"))),
                )
            },
        )
        .into_any_element()
}

use gpui::prelude::FluentBuilder;

pub fn render(_window: &mut Window, cx: &mut Context<BigPicture>) -> AnyElement {
    if !with_state(|s| s.initialized) {
        with_state(|s| {
            s.initialized = true;
            s.this_pc = true;
            s.query.limit = Some(PAGE_SIZE);
        });
    }
    if with_state(|s| s.catalog.is_none()) {
        load(cx);
    }
    let found = with_state(result);
    let (sort, this_pc, new_only, installed_only, handheld_only, origin) = with_state(|s| {
        (
            s.query.sort_by,
            s.this_pc,
            s.new_only,
            s.query.installed_only,
            s.query.handheld_only,
            s.query.origin.clone(),
        )
    });
    // the desktop page's other filters (same order and labels)
    let (genre, feature, updates_only, achievements_only, multiplayer_only, hide_upcoming) =
        with_state(|s| {
            (
                s.query.genre.clone(),
                s.query.feature,
                s.query.updates_only,
                s.query.achievements_only,
                s.query.multiplayer_only,
                s.query.hide_upcoming,
            )
        });
    let genres: Vec<String> = found
        .as_ref()
        .map(|f| f.genres.iter().map(|c| c.id.clone()).collect())
        .unwrap_or_default();
    use crate::pages::recomp_catalog as desk;
    let scroll = with_state(|s| s.scroll.clone());
    let now = chrono::Utc::now();

    let content = nav::elements::in_scroll(SCROLL_ID, || {
        let filters = Group::horizontal(FILTERS_REGION).scope(|| {
            let origins: Vec<(String, String)> = found
                .as_ref()
                .map(|f| {
                    f.origins
                        .iter()
                        .map(|o| (o.id.clone(), format!("{} ({})", o.name, o.count)))
                        .collect()
                })
                .unwrap_or_default();
            let origin_label = origin
                .as_ref()
                .and_then(|id| origins.iter().find(|(o, _)| o == id))
                .map(|(_, l)| l.clone())
                .unwrap_or_else(|| t("All consoles", "Toutes les consoles").into());
            let ids: Vec<String> = origins.iter().map(|(id, _)| id.clone()).collect();
            div()
                .flex()
                .flex_wrap()
                .gap(px(theme::spacing(2.)))
                .child(nav::elements::region_probe(FILTERS_REGION))
                .child(pill(
                    "recomp-bp-sort".into(),
                    sort_label(sort).into(),
                    true,
                    Handler::new(|_, cx| {
                        change(cx, |s| {
                            let i = SORTS
                                .iter()
                                .position(|x| *x == s.query.sort_by)
                                .unwrap_or(0);
                            s.query.sort_by = SORTS[(i + 1) % SORTS.len()];
                        })
                    }),
                ))
                .child(pill(
                    "recomp-bp-origin".into(),
                    origin_label,
                    origin.is_some(),
                    Handler::new(move |_, cx| {
                        let ids = ids.clone();
                        change(cx, |s| {
                            s.query.origin = match &s.query.origin {
                                None => ids.first().cloned(),
                                Some(current) => {
                                    let i =
                                        ids.iter().position(|x| x == current).map_or(0, |i| i + 1);
                                    ids.get(i).cloned()
                                }
                            }
                        })
                    }),
                ))
                .child(pill(
                    "recomp-bp-this-pc".into(),
                    t("This PC", "Ce PC").into(),
                    this_pc,
                    Handler::new(|_, cx| change(cx, |s| s.this_pc = !s.this_pc)),
                ))
                .child(pill(
                    "recomp-bp-new".into(),
                    format!(
                        "{} ({})",
                        t("New", "Nouveautés"),
                        found.as_ref().map_or(0, |f| f.new_count)
                    ),
                    new_only,
                    Handler::new(|_, cx| change(cx, |s| s.new_only = !s.new_only)),
                ))
                .child(pill(
                    "recomp-bp-installed".into(),
                    t("Installed", "Installés").into(),
                    installed_only,
                    Handler::new(|_, cx| {
                        change(cx, |s| s.query.installed_only = !s.query.installed_only)
                    }),
                ))
                .child(pill(
                    "recomp-bp-handheld".into(),
                    t("Handheld", "Portable").into(),
                    handheld_only,
                    Handler::new(|_, cx| {
                        change(cx, |s| s.query.handheld_only = !s.query.handheld_only)
                    }),
                ))
                .child(pill(
                    "recomp-bp-genre".into(),
                    genre
                        .clone()
                        .unwrap_or_else(|| desk::t("genre_all").to_string()),
                    genre.is_some(),
                    Handler::new(move |_, cx| {
                        let genres = genres.clone();
                        change(cx, |s| s.query.genre = desk::cycle(&s.query.genre, &genres))
                    }),
                ))
                .child(pill(
                    "recomp-bp-feature".into(),
                    feature.map_or_else(
                        || desk::t("feature_all").to_string(),
                        |f| desk::t(&desk::feature_key(f)).to_string(),
                    ),
                    feature.is_some(),
                    Handler::new(|_, cx| {
                        change(cx, |s| {
                            s.query.feature = desk::cycle(&s.query.feature, &desk::FEATURES)
                        })
                    }),
                ))
                .child(pill(
                    "recomp-bp-updates".into(),
                    desk::t("updates").into(),
                    updates_only,
                    Handler::new(|_, cx| {
                        change(cx, |s| s.query.updates_only = !s.query.updates_only)
                    }),
                ))
                .child(pill(
                    "recomp-bp-achievements".into(),
                    desk::t("achievements").into(),
                    achievements_only,
                    Handler::new(|_, cx| {
                        change(cx, |s| {
                            s.query.achievements_only = !s.query.achievements_only
                        })
                    }),
                ))
                .child(pill(
                    "recomp-bp-multiplayer".into(),
                    desk::t("multiplayer").into(),
                    multiplayer_only,
                    Handler::new(|_, cx| {
                        change(cx, |s| s.query.multiplayer_only = !s.query.multiplayer_only)
                    }),
                ))
                .child(pill(
                    "recomp-bp-hide-soon".into(),
                    desk::t("hide_soon").into(),
                    hide_upcoming,
                    Handler::new(|_, cx| {
                        change(cx, |s| s.query.hide_upcoming = !s.query.hide_upcoming)
                    }),
                ))
                .into_any_element()
        });

        let list = Group::grid(LIST_REGION).scope(|| {
            let mut column = div()
                .flex()
                .flex_col()
                .gap(px(theme::spacing(2.)))
                .child(nav::elements::region_probe(LIST_REGION));
            match &found {
                None => {
                    column = column.child(
                        div()
                            .text_color(theme::text_secondary())
                            .child(t("Loading the catalog…", "Chargement du catalogue…")),
                    )
                }
                Some(f) if f.items.is_empty() => {
                    column = column.child(div().text_color(theme::text_secondary()).child(t(
                        "No port matches these filters",
                        "Aucun portage ne correspond à ces filtres",
                    )))
                }
                Some(f) => {
                    request_images(
                        f.items
                            .iter()
                            .filter_map(|r| {
                                r.item.cover_url.clone().or_else(|| r.item.icon_url.clone())
                            })
                            .collect(),
                    );
                    // grouped by console, in the catalog's order
                    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
                    for (i, r) in f.items.iter().enumerate() {
                        let name = r.item.origin_name.clone().unwrap_or_else(|| "PC".into());
                        match groups.iter_mut().find(|(g, _)| *g == name) {
                            Some((_, v)) => v.push(i),
                            None => groups.push((name, vec![i])),
                        }
                    }
                    let mut grid = div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(theme::spacing(4.)));
                    for (name, idx) in groups {
                        grid = grid
                            .child(
                                div()
                                    .text_size(px(20.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::text())
                                    .child(format!("{name} ({})", idx.len())),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap_x(gpui::relative(0.0266))
                                    .gap_y(px(theme::spacing(4.)))
                                    .children(idx.into_iter().map(|i| tile(&f.items[i], i))),
                            );
                    }
                    let selected = with_state(|s| s.selected.clone())
                        .and_then(|slug| f.items.iter().position(|r| r.item.slug == slug))
                        .unwrap_or(0);
                    column = column.child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(theme::spacing(5.)))
                            .child(grid)
                            .child(panel(&f.items[selected], selected, now)),
                    );
                    if f.items.len() < f.total && !new_only {
                        column = column.child(pill(
                            "recomp-bp-more".into(),
                            t("Show more", "Afficher plus").into(),
                            false,
                            Handler::new(|_, cx| {
                                with_state(|s| {
                                    let limit = s.query.limit.unwrap_or(PAGE_SIZE) + PAGE_SIZE;
                                    s.query.limit = Some(limit.min(200));
                                });
                                refresh(cx);
                            }),
                        ));
                    }
                }
            }
            column.into_any_element()
        });

        div()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(5.)))
            .px(px(theme::spacing(16.)))
            .pb(px(40.))
            .child(
                div()
                    .text_size(px(32.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::text())
                    .child("Recompilations"),
            )
            .child(filters)
            .child(list)
            .into_any_element()
    });

    div()
        .id("recomp-catalog-page")
        .relative()
        .size_full()
        .child(nav::elements::scroll_probe(SCROLL_ID, &scroll))
        .child(
            div()
                .id("recomp-catalog-box")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .child(div().min_h_full().bg(theme::background()).child(content)),
        )
        .into_any_element()
}
