//! Dev-OS fork: the RecompLauncher PC-port catalog (`/recomp-catalog`).
//!
//! The catalog from `hydra-recomp` as Marelle draws it: the sorts beside the
//! title, a panel of filters on the left, covers on the right. A cover opens
//! the port's page, which installs and plays it, or the emulator's. Only the
//! rows on screen are drawn, and only their covers stay in memory. Strings
//! are in this file (French and English) so upstream locale files stay
//! untouched.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use futures::StreamExt;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, prelude::*, px, svg,
};
use hydra_recomp::filters::RecompFeatureId;
use hydra_recomp::model::{Catalog, CatalogItem};
use hydra_recomp::query::{InstallInfo, Kind, MAX_LIMIT, Query, QueryResult, SortBy};

use super::home::marelle_view::{chip, cover_tile};
use super::{recomp_shelf as shelf, recomp_words as words};
use crate::app;
use crate::components::checkbox::checkbox_colored;
use crate::components::{ButtonTheme, ScrollArea, button};
use crate::images::{ImageCache, Recipe};
use crate::marelle;
use crate::nav::NavEvent;
use crate::theme::hex;
use crate::ui_thread;

/// The page's sides, the covers' gap and the filter panel.
const SIDE: f32 = 28.0;
const GAP: f32 = 18.0;
const PANEL_WIDTH: f32 = 236.0;
/// A row is its covers, their two lines and the gap under them.
const LINES: f32 = 10.0 + 38.0;
const ROW_GAP: f32 = 22.0;
/// The covers kept decoded once off screen, to scroll back at once.
const KEPT_COVERS: usize = 64 * 1024 * 1024;

fn fr() -> bool {
    app::i18n().language().starts_with("fr")
}

/// The page's strings: (English, French).
fn t(key: &str) -> &'static str {
    let (en, fr_text) = match key {
        "title" => ("Recompilations", "Recompilations"),
        "subtitle" => (
            "Native PC ports from the RecompLauncher catalog",
            "Portages PC natifs du catalogue RecompLauncher",
        ),
        "loading" => ("Loading the catalog…", "Chargement du catalogue…"),
        "error" => (
            "The catalog could not be loaded",
            "Impossible de charger le catalogue",
        ),
        "offline" => ("Offline: cached catalog", "Hors ligne : catalogue en cache"),
        "refresh" => ("Refresh", "Actualiser"),
        "search" => ("Search…", "Rechercher…"),
        "empty" => (
            "No port matches these filters",
            "Aucun portage ne correspond à ces filtres",
        ),
        "clear" => ("Clear the filters", "Effacer les filtres"),
        "sort_fresh" => ("New & updated", "Nouveautés"),
        "sort_popular" => ("Popular", "Populaires"),
        "sort_added" => ("Added", "Ajouts récents"),
        "sort_recent" => ("Updated", "Mis à jour"),
        "sort_stars" => ("Stars", "Étoiles"),
        "sort_name" => ("A to Z", "A à Z"),
        "group_kind" => ("Type", "Type"),
        "games" => ("Games", "Jeux"),
        "emulators" => ("Emulators", "Émulateurs"),
        "group_origin" => ("Original console", "Console d'origine"),
        "group_comfort" => ("Comfort", "Confort"),
        "group_state" => ("Show", "Afficher"),
        "group_genre" => ("Genre", "Genre"),
        "group_features" => ("Features", "Fonctions"),
        "consoles_more" => ("More consoles", "Plus de consoles"),
        "consoles_less" => ("Fewer consoles", "Moins de consoles"),
        "easy" => ("Easy setup", "Configuration facile"),
        "handheld" => ("Great on handhelds", "Console portable"),
        "multiplayer" => ("Multiplayer", "Multijoueur"),
        "achievements" => ("Achievements", "Succès"),
        "installed_only" => ("Installed", "Installées"),
        "updates" => ("Update ready", "Mise à jour prête"),
        "new_only" => ("New", "Nouveautés"),
        "hide_soon" => ("Hide upcoming", "Masquer celles à venir"),
        "this_pc" => ("For this PC only", "Pour ce PC seulement"),
        "feature_widescreen" => ("Widescreen", "Écran large"),
        "feature_highResolution" => ("High resolution", "Haute résolution"),
        "feature_highFramerate" => ("High frame rate", "Haute fréquence"),
        "feature_keyboardMouse" => ("Keyboard & mouse", "Clavier et souris"),
        "feature_controller" => ("Controller", "Manette"),
        "feature_mods" => ("Mods", "Mods"),
        "feature_hdTextures" => ("HD textures", "Textures HD"),
        "feature_saveStates" => ("Save states", "Sauvegardes d'état"),
        "feature_achievements" => ("Achievements", "Succès"),
        _ => ("", ""),
    };
    if fr() { fr_text } else { en }
}

/// A feature's name in the interface's language.
pub(crate) fn feature_name(id: RecompFeatureId) -> &'static str {
    t(&feature_key(id))
}

fn feature_key(id: RecompFeatureId) -> String {
    let name = serde_json::to_value(id)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    format!("feature_{name}")
}

const SORTS: [(SortBy, &str); 6] = [
    (SortBy::Fresh, "sort_fresh"),
    (SortBy::Popular, "sort_popular"),
    (SortBy::Added, "sort_added"),
    (SortBy::Recent, "sort_recent"),
    (SortBy::Stars, "sort_stars"),
    (SortBy::Name, "sort_name"),
];

const FEATURES: [RecompFeatureId; 9] = [
    RecompFeatureId::Widescreen,
    RecompFeatureId::HighResolution,
    RecompFeatureId::HighFramerate,
    RecompFeatureId::KeyboardMouse,
    RecompFeatureId::Controller,
    RecompFeatureId::Mods,
    RecompFeatureId::HdTextures,
    RecompFeatureId::SaveStates,
    RecompFeatureId::Achievements,
];

enum Load {
    Loading,
    Ready(Arc<Catalog>),
    Failed(String),
}

pub struct RecompCatalogPage {
    load: Load,
    query: Query,
    this_pc_only: bool,
    all_origins: bool,
    installed: HashMap<String, InstallInfo>,
    /// The last query's result and what it was computed for: the filters
    /// run over ~3000 ports, so not on every frame.
    cached: Option<(String, Rc<QueryResult>)>,
    covers: ImageCache,
    /// The top of the covers in the page's content (last frame).
    grid_top: Rc<Cell<f32>>,
    scroll: ScrollArea,
    search: gpui::Entity<gpui_elements::editable_text::EditableTextState>,
    _search_sub: gpui::Subscription,
    /// The filter panel's groups that are folded.
    collapsed: std::collections::HashSet<&'static str>,
}

impl gpui::EventEmitter<NavEvent> for RecompCatalogPage {}

thread_local! {
    /// A search to show when the page opens (home, catalogue).
    static PENDING_SEARCH: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Opens the page with `search` in its search field.
pub fn open_with_search(search: &str, cx: &mut gpui::App) {
    PENDING_SEARCH.with(|p| *p.borrow_mut() = Some(search.to_string()));
    crate::shell::navigate("/recomp-catalog", cx);
}

impl RecompCatalogPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let search = crate::components::text_field::text_state(cx);
        let search_sub = cx.subscribe(
            &search,
            |page: &mut Self, state, _: &gpui_elements::editable_text::TextChanged, cx| {
                let text = state.read(cx).as_str().to_string();
                if text != page.query.search {
                    page.query.search = text;
                    cx.notify();
                }
            },
        );
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        cx.spawn(async move |this, cx| {
            while let Some(done) = rx.next().await {
                let alive = this.update(cx, |page: &mut Self, cx| {
                    if page.covers.finish(done) {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        let mut covers = ImageCache::new(app::loader(), tx).with_failed_retry();
        covers.set_retained(KEPT_COVERS);
        let mut page = RecompCatalogPage {
            load: Load::Loading,
            query: Query {
                sort_by: SortBy::Fresh,
                limit: Some(MAX_LIMIT),
                ..Query::default()
            },
            this_pc_only: true,
            all_origins: false,
            installed: HashMap::new(),
            cached: None,
            covers,
            grid_top: Rc::new(Cell::new(120.)),
            scroll: ScrollArea::new(),
            search,
            _search_sub: search_sub,
            collapsed: ["genre", "features"].into_iter().collect(),
        };
        page.fetch(false, cx);
        page.take_pending_search(cx);
        page
    }

    pub fn on_enter(&mut self, cx: &mut Context<Self>) {
        self.reload_installed(cx);
        self.take_pending_search(cx);
    }

    fn take_pending_search(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = PENDING_SEARCH.with(|p| p.borrow_mut().take()) {
            self.query.search = text.clone();
            self.search.update(cx, |state, cx| state.emplace(&text, cx));
            cx.notify();
        }
    }

    /// Re-reads the installed ports on a worker.
    fn reload_installed(&mut self, cx: &mut Context<Self>) {
        let page = cx.entity().downgrade();
        ui_thread::spawn(
            "recomp-catalog-installed",
            shelf::installed,
            move |installed, cx| {
                let _ = page.update(cx, |page, cx| {
                    page.installed = installed;
                    page.cached = None;
                    cx.notify();
                });
            },
        );
    }

    fn ensure_result(&mut self) {
        let key = format!(
            "{:?}|{}|{:?}",
            self.query,
            self.this_pc_only,
            self.installed
                .iter()
                .map(|(k, v)| (k, &v.version))
                .collect::<std::collections::BTreeMap<_, _>>()
        );
        if self.cached.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        let result = match &self.load {
            Load::Ready(catalog) => self.result(catalog),
            _ => return,
        };
        self.cached = Some((key, Rc::new(result)));
    }

    /// Asks for the covers of these rows and lets go of the others.
    fn request_covers(&mut self, urls: HashSet<String>) {
        // a cover at its widest tile
        let px = (230.0 * app::scale()).ceil() as u32;
        self.covers.set_wanted(urls.clone());
        for url in urls {
            self.covers.request(&url, Recipe::Width { px }, px);
        }
    }

    /// Shows the shared catalog at once (memory, else disk) and downloads
    /// a fresh one in the background when it is stale, missing or `force`d.
    fn fetch(&mut self, force: bool, cx: &mut Context<Self>) {
        if !matches!(self.load, Load::Ready(_)) {
            self.load = Load::Loading;
        }
        cx.notify();
        let page = cx.entity().downgrade();
        let early = page.clone();
        ui_thread::spawn(
            "recomp-catalog",
            move || {
                if let Some((catalog, _)) = shelf::local() {
                    let installed = shelf::installed();
                    let page = early.clone();
                    ui_thread::invoke(move |cx| {
                        let _ = page.update(cx, |page, cx| page.show(Ok(catalog), installed, cx));
                    });
                }
                shelf::refresh(force).map(|fresh| (fresh, shelf::installed()))
            },
            move |result, cx| {
                if let Some((fresh, installed)) = result {
                    let _ = page.update(cx, |page, cx| page.show(fresh, installed, cx));
                }
            },
        );
    }

    fn show(
        &mut self,
        catalog: Result<Arc<Catalog>, String>,
        installed: HashMap<String, InstallInfo>,
        cx: &mut Context<Self>,
    ) {
        self.installed = installed;
        self.cached = None;
        self.load = match catalog {
            Ok(catalog) => Load::Ready(catalog),
            Err(error) => {
                log::warn!("[recomp-catalog] {error}");
                Load::Failed(error)
            }
        };
        cx.notify();
    }

    fn result(&self, catalog: &Catalog) -> QueryResult {
        let mut query = self.query.clone();
        if self.this_pc_only {
            query.os = Some(hydra_recomp::release::current_os());
        }
        let now = chrono::Utc::now();
        hydra_recomp::query::run(catalog, &self.installed, &query, now)
    }

    fn set(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Self)) {
        f(self);
        cx.notify();
    }
}

/// One group of the filter panel: its boxes, by key and label.
struct FilterGroup {
    key: &'static str,
    title: &'static str,
    boxes: Vec<(String, String, bool)>,
    /// "More" / "fewer" under the boxes.
    more: Option<String>,
}

fn flip<T: PartialEq>(list: &mut Vec<T>, value: T) {
    match list.iter().position(|v| *v == value) {
        Some(at) => {
            list.remove(at);
        }
        None => list.push(value),
    }
}

impl RecompCatalogPage {
    /// The title and its line, then the sorts.
    fn header(&self, cx: &mut Context<Self>) -> Div {
        let line = match &self.cached {
            Some((_, result)) => {
                let ports = result.total - result.emulators;
                let ports = app::i18n().format_number(ports as f64);
                let emulators = match (result.emulators, fr()) {
                    (0, _) => String::new(),
                    (1, true) => " et 1 émulateur".into(),
                    (n, true) => format!(" et {n} émulateurs"),
                    (1, false) => " and 1 emulator".into(),
                    (n, false) => format!(" and {n} emulators"),
                };
                let text = if result.emulators > 0 && result.emulators == result.total {
                    match (result.total, fr()) {
                        (1, true) => "1 émulateur pour PC.".to_string(),
                        (n, true) => format!("{n} émulateurs pour PC."),
                        (1, false) => "1 PC emulator.".to_string(),
                        (n, false) => format!("{n} PC emulators."),
                    }
                } else if fr() {
                    format!(
                        "{ports} portages natifs{emulators}. Vous apportez votre propre copie de \
                         chaque jeu."
                    )
                } else {
                    format!("{ports} native ports{emulators}. Bring your own copy of each game.")
                };
                if result.offline {
                    format!("{text} {}.", t("offline"))
                } else {
                    text
                }
            }
            None => t("subtitle").to_string(),
        };
        div()
            .flex()
            .flex_wrap()
            .items_end()
            .justify_between()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(marelle::title(t("title"), 36.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .text_color(hex(marelle::MUTE))
                            .child(line),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .children(SORTS.iter().map(|&(sort, key)| {
                        chip(key, t(key).into(), self.query.sort_by == sort).on_click(cx.listener(
                            move |page, _, _, cx| page.set(cx, |p| p.query.sort_by = sort),
                        ))
                    }))
                    .child(crate::components::tooltip::attach(
                        button("recomp-refresh", ButtonTheme::Outline)
                            .glyph("sync-16", 16.)
                            .on_click(cx.listener(|page, _, _, cx| page.fetch(true, cx)))
                            .min_h(px(36.))
                            .size(px(36.))
                            .p_0()
                            .relative(),
                        "recomp-refresh",
                        t("refresh"),
                        crate::components::tooltip::Place::Bottom,
                    )),
            )
    }

    fn filter_groups(&self, result: &QueryResult) -> Vec<FilterGroup> {
        const TOP_ORIGINS: usize = 6;
        let q = &self.query;
        let shown = if self.all_origins {
            result.origins.len()
        } else {
            TOP_ORIGINS
        };
        let one = |key: &str, on: bool| (key.to_string(), t(key).to_string(), on);
        vec![
            FilterGroup {
                key: "kind",
                title: t("group_kind"),
                boxes: vec![
                    one("games", q.kind == Kind::Games),
                    one("emulators", q.kind == Kind::Emulators),
                ],
                more: None,
            },
            FilterGroup {
                key: "origin",
                title: t("group_origin"),
                boxes: result
                    .origins
                    .iter()
                    .enumerate()
                    .filter(|(at, o)| *at < shown || q.origins.contains(&o.id))
                    .map(|(_, o)| (o.id.clone(), o.name.clone(), q.origins.contains(&o.id)))
                    .collect(),
                more: (result.origins.len() > TOP_ORIGINS).then(|| {
                    if self.all_origins {
                        t("consoles_less").to_string()
                    } else {
                        format!(
                            "{} ({})",
                            t("consoles_more"),
                            result.origins.len() - TOP_ORIGINS
                        )
                    }
                }),
            },
            FilterGroup {
                key: "comfort",
                title: t("group_comfort"),
                boxes: vec![
                    one("easy", q.easy_only),
                    one("handheld", q.handheld_only),
                    one("multiplayer", q.multiplayer_only),
                    one("achievements", q.achievements_only),
                ],
                more: None,
            },
            FilterGroup {
                key: "state",
                title: t("group_state"),
                boxes: vec![
                    one("installed_only", q.installed_only),
                    one("updates", q.updates_only),
                    one("new_only", q.new_only),
                    one("hide_soon", q.hide_upcoming),
                    one("this_pc", self.this_pc_only),
                ],
                more: None,
            },
            FilterGroup {
                key: "genre",
                title: t("group_genre"),
                boxes: words::GENRES
                    .iter()
                    .map(|id| {
                        (
                            id.to_string(),
                            words::genre(id),
                            q.genres.iter().any(|g| g == id),
                        )
                    })
                    .collect(),
                more: None,
            },
            FilterGroup {
                key: "features",
                title: t("group_features"),
                boxes: FEATURES
                    .iter()
                    .map(|&id| one(&feature_key(id), q.features.contains(&id)))
                    .collect(),
                more: None,
            },
        ]
    }

    fn toggle_filter(&mut self, group: &str, key: &str, cx: &mut Context<Self>) {
        self.set(cx, |page| {
            let q = &mut page.query;
            let kind = |q: &mut Query, kind| {
                q.kind = if q.kind == kind { Kind::All } else { kind };
            };
            match (group, key) {
                ("kind", "games") => kind(q, Kind::Games),
                ("kind", _) => kind(q, Kind::Emulators),
                ("origin", id) => flip(&mut q.origins, id.to_string()),
                ("genre", id) => flip(&mut q.genres, id.to_string()),
                ("features", id) => {
                    if let Some(feature) = FEATURES.into_iter().find(|f| feature_key(*f) == id) {
                        flip(&mut q.features, feature);
                    }
                }
                (_, "easy") => q.easy_only = !q.easy_only,
                (_, "handheld") => q.handheld_only = !q.handheld_only,
                (_, "multiplayer") => q.multiplayer_only = !q.multiplayer_only,
                (_, "achievements") => q.achievements_only = !q.achievements_only,
                (_, "installed_only") => q.installed_only = !q.installed_only,
                (_, "updates") => q.updates_only = !q.updates_only,
                (_, "new_only") => q.new_only = !q.new_only,
                (_, "hide_soon") => q.hide_upcoming = !q.hide_upcoming,
                (_, "this_pc") => page.this_pc_only = !page.this_pc_only,
                _ => {}
            }
        });
    }

    fn filtered(&self) -> bool {
        let q = &self.query;
        !q.search.is_empty()
            || q.kind != Kind::All
            || !q.origins.is_empty()
            || !q.genres.is_empty()
            || !q.features.is_empty()
            || q.easy_only
            || q.handheld_only
            || q.multiplayer_only
            || q.achievements_only
            || q.installed_only
            || q.updates_only
            || q.new_only
            || q.hide_upcoming
    }

    fn clear_filters(&mut self, cx: &mut Context<Self>) {
        self.search.update(cx, |state, cx| state.emplace("", cx));
        self.set(cx, |page| {
            page.query = Query {
                sort_by: page.query.sort_by,
                limit: Some(MAX_LIMIT),
                ..Query::default()
            };
            page.this_pc_only = true;
        });
    }

    /// The panel on the left: the search, then the groups of boxes.
    fn filter_panel(&self, result: &QueryResult, cx: &mut Context<Self>) -> Div {
        div()
            .w(px(PANEL_WIDTH))
            .flex_none()
            .p(px(18.))
            .rounded(px(18.))
            .bg(hex(marelle::PANEL))
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(crate::components::text_field::text_field(
                "recomp-search",
                &self.search,
                t("search"),
                crate::components::text_field::FieldTheme::Dark,
            ))
            .children(self.filter_groups(result).into_iter().map(|group| {
                let key = group.key;
                let folded = self.collapsed.contains(key);
                let marked = group.boxes.iter().filter(|b| b.2).count();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .id(key)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.))
                            .cursor_pointer()
                            .map(crate::components::focus::keyboard_button)
                            .on_click(cx.listener(move |page, _, _, cx| {
                                if !page.collapsed.remove(key) {
                                    page.collapsed.insert(key);
                                }
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(marelle::INK))
                                    .child(if folded && marked > 0 {
                                        format!("{} ({marked})", group.title)
                                    } else {
                                        group.title.to_string()
                                    }),
                            )
                            .child(
                                svg()
                                    .path(crate::assets::icon(if folded {
                                        "chevron-down"
                                    } else {
                                        "chevron-up"
                                    }))
                                    .size(px(14.))
                                    .flex_none()
                                    .text_color(hex(marelle::MUTE)),
                            ),
                    )
                    .when(!folded, |d| {
                        d.children(group.boxes.into_iter().map(|(id, label, on)| {
                            let element = SharedString::from(format!("recomp-{key}-{id}"));
                            checkbox_colored(
                                gpui::ElementId::Name(element),
                                on,
                                label,
                                false,
                                hex(marelle::INK),
                            )
                            .on_click(
                                cx.listener(move |page, _, _, cx| page.toggle_filter(key, &id, cx)),
                            )
                        }))
                        .children(group.more.map(|label| {
                            div()
                                .id("recomp-origin-more")
                                .text_size(px(14.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(hex(marelle::CITRON))
                                .cursor_pointer()
                                .hover(|s| s.text_color(hex(marelle::CITRON_LIGHT)))
                                .map(crate::components::focus::keyboard_button)
                                .on_click(cx.listener(|page, _, _, cx| {
                                    page.all_origins = !page.all_origins;
                                    cx.notify();
                                }))
                                .child(label)
                        }))
                    })
            }))
            .when(self.filtered(), |d| {
                d.child(
                    button("recomp-clear", ButtonTheme::Outline)
                        .label(t("clear"))
                        .on_click(cx.listener(|page, _, _, cx| page.clear_filters(cx))),
                )
            })
    }

    fn tile(
        &self,
        row: &hydra_recomp::query::ResultItem,
        width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let item = &row.item;
        let path = match &item.emulator {
            Some(system) => format!("/emulators?system={system}"),
            None => format!("/recompilation/{}/{}", item.object_id, item.slug),
        };
        let image = cover_url(item)
            .and_then(|url| self.covers.get(url))
            .map(|art| art.image.clone());
        let line = match self.query.sort_by {
            SortBy::Fresh | SortBy::Added | SortBy::Recent => shelf::news(item),
            _ => None,
        };
        let height = (width * 4. / 3.).round();
        let badge = words::badge(item, row.installed, row.update_available);
        cover_tile(
            gpui::ElementId::Name(format!("recomp-tile-{}", item.slug).into()),
            width,
            [image, None],
            marelle::Kind::Recomp,
            item.name.clone().into(),
            line.unwrap_or_else(|| words::under_cover(item)).into(),
        )
        .relative()
        .children(item.emulator.as_ref().map(|system| {
            crate::emulator_face::cover(system, width, height, 14.)
                .absolute()
                .top_0()
                .left_0()
                .border_3()
                .border_color(crate::theme::rgba8(255, 162, 124, 0.))
                .hover(|s| s.border_color(hex(marelle::PEACH)))
        }))
        .children(badge.map(|(label, color)| {
            div()
                .absolute()
                .top(px(10.))
                .left(px(10.))
                .child(marelle::tag(label, color, words::badge_ink(color), 12.))
        }))
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.emit(NavEvent::Navigate(path.clone()));
        }))
        .into_any_element()
    }

    fn grid(&self, result: &QueryResult, width: f32, now: Instant, cx: &mut Context<Self>) -> Div {
        if result.items.is_empty() {
            return div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(16.))
                .py(px(72.))
                .child(marelle::mark(64., hex(marelle::RAISED)))
                .child(marelle::title(t("empty"), 20.))
                .child(
                    button("recomp-empty-clear", ButtonTheme::Primary)
                        .label(t("clear"))
                        .on_click(cx.listener(|page, _, _, cx| page.clear_filters(cx))),
                );
        }
        let place = self.place(result, width, now);
        let grid_top = self.grid_top.clone();
        let (top, offset) = (self.scroll.viewport_top(), self.scroll.offset(now));
        let shown = place.items.clone();
        div()
            .relative()
            .w_full()
            .h(px(place.rows as f32 * place.pitch - ROW_GAP))
            .child(
                canvas(
                    move |b, _, _| grid_top.set(f32::from(b.origin.y) - top + offset),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(place.first_row as f32 * place.pitch))
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .gap_x(px(GAP))
                    .gap_y(px(ROW_GAP))
                    .children(
                        result.items[shown]
                            .iter()
                            .map(|row| self.tile(row, place.tile, cx)),
                    ),
            )
    }

    /// Where the covers stand, and which ones are on screen.
    fn place(&self, result: &QueryResult, width: f32, now: Instant) -> Place {
        let (columns, tile) = marelle::tiles(width, 144., GAP);
        let pitch = (tile * 4. / 3.).round() + LINES + ROW_GAP;
        let rows = result.items.len().div_ceil(columns);
        let viewport = match self.scroll.viewport_height() {
            h if h > 0. => h,
            _ => 1200.,
        };
        let top = self.grid_top.get() - self.scroll.offset(now);
        let shown = shelf::rows_shown(rows, pitch, top, viewport, 2);
        Place {
            tile,
            pitch,
            rows,
            first_row: shown.start,
            items: shown.start * columns..(shown.end * columns).min(result.items.len()),
        }
    }
}

struct Place {
    tile: f32,
    pitch: f32,
    rows: usize,
    first_row: usize,
    items: std::ops::Range<usize>,
}

fn cover_url(item: &CatalogItem) -> Option<&String> {
    item.cover_url.as_ref().or(item.icon_url.as_ref())
}

impl Render for RecompCatalogPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_result();
        self.covers.drop_evicted(window);
        let now = Instant::now();
        self.scroll.settle(now);
        let body = match (&self.load, self.cached.clone()) {
            (Load::Ready(_), Some((_, result))) => {
                // the page's scrollbar gutter
                let page = crate::shell::container_width() - 9. - 2. * SIDE;
                let width = page - PANEL_WIDTH - 24.;
                let shown = self.place(&result, width, now).items;
                self.request_covers(
                    result.items[shown]
                        .iter()
                        .filter_map(|row| cover_url(&row.item).cloned())
                        .collect(),
                );
                let panel = self.filter_panel(&result, cx);
                div()
                    .flex()
                    .items_start()
                    .gap(px(24.))
                    .child(panel)
                    .child(div().w(px(width)).child(self.grid(&result, width, now, cx)))
                    .into_any_element()
            }
            (Load::Failed(error), _) => div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(8.))
                .child(marelle::title(t("error"), 20.))
                .child(div().text_color(hex(marelle::MUTE)).child(error.clone()))
                .into_any_element(),
            _ => div()
                .text_color(hex(marelle::MUTE))
                .child(t("loading"))
                .into_any_element(),
        };
        if self.scroll.animating(now) {
            window.request_animation_frame();
        }
        let column = div()
            .px(px(SIDE))
            .pt(px(20.))
            .pb(px(SIDE))
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(self.header(cx))
            .child(body);
        let content = self.scroll.render(now, window, column);
        div()
            .id("recomp-catalog")
            .size_full()
            .on_scroll_wheel(
                cx.listener(|page: &mut Self, ev: &gpui::ScrollWheelEvent, _, cx| {
                    if page.scroll.wheel(ev) {
                        cx.notify();
                    }
                }),
            )
            .child(content)
    }
}

/// A port's name and pictures, for the servers' answers. Worker thread.
fn look(object_id: &str) -> Option<hydra_core::port_looks::Look> {
    let (catalog, _) = hydra_recomp::fetch::shared_or_disk(&hydra_recomp::default_cache_dir())?;
    let item = catalog.find(object_id.strip_prefix(hydra_recomp::OBJECT_ID_PREFIX)?)?;
    Some(hydra_core::port_looks::Look {
        title: item.name.clone(),
        cover: item.cover_url.clone(),
        hero: item.hero_url.clone().or_else(|| item.cover_url.clone()),
        logo: item.logo_url.clone(),
        icon: item.icon_url.clone(),
    })
}

/// At startup: the catalog is read from disk (and refreshed when stale) so
/// the page has it ready, and RecompLauncher's installs are adopted.
pub fn warm() {
    hydra_core::port_looks::set_lookup(look);
    let _ = std::thread::Builder::new()
        .name("recomp-catalog-warm".into())
        .spawn(|| {
            let dir = hydra_recomp::default_cache_dir();
            let local = hydra_recomp::fetch::shared_or_disk(&dir);
            let catalog = match local {
                Some((catalog, false)) => catalog,
                _ => match hydra_recomp::fetch::refresh_shared(&hydra_store::http_client(), &dir) {
                    Ok(catalog) => catalog,
                    Err(error) => {
                        log::warn!("[recomp-catalog] warm: {error}");
                        return;
                    }
                },
            };
            super::recomp_adopt::adopt_launcher_library(&catalog);
        });
}
