//! Dev-OS fork: the RecompLauncher PC-port catalog (`/recomp-catalog`).
//!
//! The 4.x fork's "Recompilations" page on Neo: the catalog from
//! `hydra-recomp`, its filters, sort, badges, and Install / Play through the
//! same `hydra-emulators::recompilation` calls as the official ports (their
//! object id is `ext_<slug>`). Strings are in this file (French and English)
//! so upstream locale files stay untouched.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use hydra_emulators::recompilation as recomp;
use hydra_recomp::filters::{RecompFeatureId, RecompStatus, is_recently_added};
use hydra_recomp::model::{Catalog, CatalogItem};
use hydra_recomp::query::{InstallInfo, Query, QueryResult, SortBy};

use crate::app;
use crate::components::{ButtonTheme, ScrollArea, button};
use crate::nav::NavEvent;
use crate::theme::{self, hex};
use crate::ui_thread;

const PAGE_SIZE: usize = 60;

fn fr() -> bool {
    app::i18n().language().starts_with("fr")
}

/// The page's strings: (English, French).
pub(crate) fn t(key: &str) -> &'static str {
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
        "search" => (
            "Search a port or a game…",
            "Rechercher un portage ou un jeu…",
        ),
        "more" => ("Show more", "Afficher plus"),
        "empty" => (
            "No port matches these filters",
            "Aucun portage ne correspond à ces filtres",
        ),
        "install" => ("Install", "Installer"),
        "installing" => ("Installing…", "Installation…"),
        "update" => ("Update", "Mettre à jour"),
        "play" => ("Play", "Jouer"),
        "play_game" => ("Play {}", "Jouer à {}"),
        "installed" => ("Installed", "Installé"),
        "failed" => ("Failed", "Échec"),
        "sort_popular" => ("Popular", "Populaires"),
        "sort_added" => ("Recently added", "Ajoutés récemment"),
        "sort_recent" => ("Latest release", "Dernière version"),
        "sort_stars" => ("Stars", "Étoiles"),
        "sort_name" => ("Name", "Nom"),
        "os_all" => ("All systems", "Tous les systèmes"),
        "consoles_all" => ("All consoles", "Toutes les consoles"),
        "consoles_more" => ("More consoles", "Plus de consoles"),
        "consoles_less" => ("Fewer consoles", "Moins de consoles"),
        "this_pc" => ("This PC", "Ce PC"),
        "genre_all" => ("All genres", "Tous les genres"),
        "feature_all" => ("All features", "Toutes les fonctions"),
        "new_only" => ("New", "Nouveautés"),
        "handheld" => ("Handheld", "Portable"),
        "installed_only" => ("Installed", "Installés"),
        "updates" => ("Updates", "Mises à jour"),
        "achievements" => ("Achievements", "Succès"),
        "multiplayer" => ("Multiplayer", "Multijoueur"),
        "hide_soon" => ("Hide upcoming", "Masquer à venir"),
        "badge_new" => ("New", "Nouveau"),
        "badge_update" => ("Update", "Mise à jour"),
        "badge_pack" => ("Pack", "Pack"),
        "status_soon" => ("Coming soon", "Bientôt"),
        "status_archived" => ("Archived", "Archivé"),
        "status_complete" => ("Complete", "Terminé"),
        "status_ended" => ("Ended", "Arrêté"),
        "status_paused" => ("Paused", "En pause"),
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

pub(crate) fn feature_key(id: RecompFeatureId) -> String {
    let name = serde_json::to_value(id)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    format!("feature_{name}")
}

fn status_key(status: RecompStatus) -> &'static str {
    match status {
        RecompStatus::Soon => "status_soon",
        RecompStatus::Archived => "status_archived",
        RecompStatus::Complete => "status_complete",
        RecompStatus::Ended => "status_ended",
        RecompStatus::Paused => "status_paused",
    }
}

const SORTS: [(SortBy, &str); 5] = [
    (SortBy::Popular, "sort_popular"),
    (SortBy::Added, "sort_added"),
    (SortBy::Recent, "sort_recent"),
    (SortBy::Stars, "sort_stars"),
    (SortBy::Name, "sort_name"),
];

pub(crate) const FEATURES: [RecompFeatureId; 9] = [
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

#[derive(Clone, PartialEq)]
enum Action {
    Installing,
    Failed(String),
}

enum Load {
    Loading,
    Ready(Arc<Catalog>),
    Failed(String),
}

pub struct RecompCatalogPage {
    load: Load,
    query: Query,
    new_only: bool,
    this_pc_only: bool,
    all_origins: bool,
    installed: HashMap<String, InstallInfo>,
    actions: HashMap<String, Action>,
    /// The last query's result and what it was computed for: the filters
    /// run over ~2900 ports, so not on every frame.
    cached: Option<(String, QueryResult)>,
    /// Cover thumbnails by URL (`None`: loading or failed).
    images: HashMap<String, Option<Arc<gpui::RenderImage>>>,
    scroll: ScrollArea,
    search: gpui::Entity<gpui_elements::editable_text::EditableTextState>,
    _search_sub: gpui::Subscription,
    /// Dev-OS fork: the port shown in the side panel, and folded groups.
    selected: Option<String>,
    collapsed: std::collections::HashSet<String>,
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

/// The catalog ports installed by this app, keyed by slug. Only the
/// ports in the installs list are read from disk. Worker thread.
fn read_installed() -> HashMap<String, InstallInfo> {
    let db = app::db();
    let downloads = super::recompilation::downloads_path();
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

impl RecompCatalogPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let search = crate::components::text_field::text_state(cx);
        let search_sub = cx.subscribe(
            &search,
            |page: &mut Self, state, _: &gpui_elements::editable_text::TextChanged, cx| {
                let text = state.read(cx).as_str().to_string();
                if text != page.query.search {
                    page.query.search = text;
                    page.query.limit = Some(PAGE_SIZE);
                    cx.notify();
                }
            },
        );
        let mut page = RecompCatalogPage {
            load: Load::Loading,
            query: Query {
                limit: Some(PAGE_SIZE),
                ..Query::default()
            },
            new_only: false,
            this_pc_only: true,
            all_origins: false,
            installed: HashMap::new(),
            actions: HashMap::new(),
            cached: None,
            images: HashMap::new(),
            scroll: ScrollArea::new(),
            search,
            _search_sub: search_sub,
            selected: None,
            collapsed: Default::default(),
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
            self.query.limit = Some(PAGE_SIZE);
            self.search.update(cx, |state, cx| state.emplace(&text, cx));
            cx.notify();
        }
    }

    /// Re-reads the installed ports on a worker.
    fn reload_installed(&mut self, cx: &mut Context<Self>) {
        let page = cx.entity().downgrade();
        ui_thread::spawn(
            "recomp-catalog-installed",
            read_installed,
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
            "{:?}|{}|{}|{:?}",
            self.query,
            self.new_only,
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
        self.cached = Some((key, result));
    }

    /// Starts loading the covers of the rows shown.
    fn request_images(&mut self, urls: Vec<String>, cx: &mut Context<Self>) {
        for url in urls {
            if self.images.contains_key(&url) {
                continue;
            }
            self.images.insert(url.clone(), None);
            let page = cx.entity().downgrade();
            let key = url.clone();
            let device_w = (64.0 * crate::app::scale()).ceil() as u32;
            crate::images::load_max_width(url, device_w, move |image, cx| {
                let _ = page.update(cx, |page, cx| {
                    page.images.insert(key, Some(image));
                    cx.notify();
                });
            });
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
                let dir = hydra_recomp::default_cache_dir();
                let local = hydra_recomp::fetch::shared_or_disk(&dir);
                let needs_download = force || local.as_ref().is_none_or(|(_, stale)| *stale);
                if let Some((catalog, _)) = &local {
                    let (catalog, installed) = (catalog.clone(), read_installed());
                    let page = early.clone();
                    ui_thread::invoke(move |cx| {
                        let _ = page.update(cx, |page, cx| page.show(Ok(catalog), installed, cx));
                    });
                }
                if !needs_download {
                    return None;
                }
                let client = hydra_store::http_client();
                let fresh = hydra_recomp::fetch::refresh_shared(&client, &dir);
                if let Ok(catalog) = &fresh {
                    super::recomp_adopt::adopt_launcher_library(catalog);
                }
                // a failed refresh keeps the cached catalog on screen
                (local.is_none() || fresh.is_ok()).then(|| (fresh, read_installed()))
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
        let mut result = hydra_recomp::query::run(catalog, &self.installed, &query, now);
        if self.new_only {
            // the window is small: filter the page's rows, recount the total
            let mut all = query.clone();
            all.offset = 0;
            all.limit = Some(200);
            let rows = hydra_recomp::query::run(catalog, &self.installed, &all, now);
            result.items = rows
                .items
                .into_iter()
                .filter(|i| is_recently_added(&i.item.added_at, now))
                .collect();
            result.total = result.items.len();
        }
        result
    }

    fn set(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Self)) {
        f(self);
        self.query.limit = Some(PAGE_SIZE);
        cx.notify();
    }

    fn install(&mut self, item: &CatalogItem, cx: &mut Context<Self>) {
        let Some(r) = recomp::Ref::parse(&item.object_id, &item.slug) else {
            return;
        };
        self.actions.insert(item.slug.clone(), Action::Installing);
        cx.notify();
        let slug = item.slug.clone();
        let page = cx.entity().downgrade();
        let h = super::recompilation::handles();
        ui_thread::spawn(
            "recomp-catalog-install",
            move || super::recompilation::with_ctx(&h, |ctx| recomp::install(ctx, &r, None)),
            move |result, cx| {
                let _ = page.update(cx, |page, cx| {
                    if result.ok {
                        page.actions.remove(&slug);
                        super::recomp_adopt::refresh_library_entries();
                    } else {
                        let reason = result.reason.unwrap_or_else(|| "install_failed".into());
                        log::error!("[recomp-catalog] install {slug}: {reason}");
                        page.actions.insert(slug, Action::Failed(reason));
                    }
                    page.reload_installed(cx);
                    cx.notify();
                });
            },
        );
    }

    fn play(&mut self, item: &CatalogItem, cx: &mut Context<Self>) {
        self.play_game(item, None, cx);
    }

    /// Dev-OS fork: one game of a multi-game pack, or the port itself.
    fn play_game(&mut self, item: &CatalogItem, game: Option<String>, cx: &mut Context<Self>) {
        let Some(r) = recomp::Ref::parse(&item.object_id, &item.slug) else {
            return;
        };
        let slug = item.slug.clone();
        let page = cx.entity().downgrade();
        let h = super::recompilation::handles();
        ui_thread::spawn(
            "recomp-catalog-play",
            move || {
                super::recompilation::with_ctx(&h, |ctx| {
                    recomp::play_pack_game(ctx, &r, game.as_deref())
                })
            },
            move |result, cx| {
                if !result.ok {
                    let reason = result.reason.unwrap_or_else(|| "launch_failed".into());
                    log::error!("[recomp-catalog] play {slug}: {reason}");
                    let _ = page.update(cx, |page, cx| {
                        page.actions.insert(slug, Action::Failed(reason));
                        cx.notify();
                    });
                }
            },
        );
    }
}

fn chip(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    active: bool,
) -> gpui::Stateful<gpui::Div> {
    let id: SharedString = id.into();
    div()
        .id(gpui::ElementId::Name(id))
        .px(px(12.))
        .py(px(6.))
        .rounded(px(999.))
        .border_1()
        // Dev-OS fork: amber pills (graphite when off)
        .border_color(if active {
            theme::cyan(0.55)
        } else {
            theme::white(0.12)
        })
        .bg(if active {
            theme::cyan(0.16)
        } else {
            theme::white(0.05)
        })
        .text_size(px(theme::SMALL_SIZE))
        .text_color(if active {
            hex(theme::BRAND_TEAL)
        } else {
            hex(theme::MUTED)
        })
        .cursor_pointer()
        .hover(|s| s.bg(theme::white(0.1)))
        .child(label.into())
}

fn badge(label: &str, color: u32) -> AnyElement {
    div()
        .px(px(6.))
        .py(px(1.))
        .rounded(px(4.))
        .bg(hex(color))
        .text_size(px(theme::TINY_SIZE))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(hex(0xffffff))
        .child(label.to_string())
        .into_any_element()
}

/// The next value in a cycle, `None` being "all".
pub(crate) fn cycle<T: Clone + PartialEq>(current: &Option<T>, values: &[T]) -> Option<T> {
    match current {
        None => values.first().cloned(),
        Some(value) => {
            let index = values.iter().position(|v| v == value).map_or(0, |i| i + 1);
            values.get(index).cloned()
        }
    }
}

impl Render for RecompCatalogPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(24.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::MUTED))
                            .child(t("title")),
                    )
                    .child(
                        div()
                            .text_size(px(theme::HINT_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(t("subtitle")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .w(px(320.))
                            .child(crate::components::text_field::text_field(
                                "recomp-search",
                                &self.search,
                                t("search"),
                                crate::components::text_field::FieldTheme::Dark,
                            )),
                    )
                    .child(
                        button("recomp-refresh", ButtonTheme::Outline)
                            .small(true)
                            .label(t("refresh"))
                            .on_click(cx.listener(|page, _, _, cx| page.fetch(true, cx))),
                    ),
            );

        let status = match &self.load {
            Load::Loading => Some(div().child(t("loading")).into_any_element()),
            Load::Failed(error) => Some(
                div()
                    .text_color(hex(theme::ERROR))
                    .child(format!("{} ({error})", t("error")))
                    .into_any_element(),
            ),
            Load::Ready(_) => None,
        };
        if let Some(status) = status {
            return self.page_shell(window, cx, header, status);
        }
        self.ensure_result();
        let Some((_, result)) = self.cached.clone() else {
            return self.page_shell(window, cx, header, div().into_any_element());
        };
        let urls: Vec<String> = result
            .items
            .iter()
            .filter_map(|row| {
                row.item
                    .cover_url
                    .clone()
                    .or_else(|| row.item.icon_url.clone())
            })
            .collect();
        self.request_images(urls, cx);

        let sort_label = SORTS
            .iter()
            .find(|(s, _)| *s == self.query.sort_by)
            .map_or("", |(_, k)| t(k));
        let genres: Vec<String> = result.genres.iter().map(|c| c.id.clone()).collect();
        let genre_label = self
            .query
            .genre
            .clone()
            .unwrap_or_else(|| t("genre_all").to_string());
        let feature_label = self.query.feature.map_or_else(
            || t("feature_all").to_string(),
            |f| t(&feature_key(f)).to_string(),
        );

        let toggles: [(&str, &str, bool); 6] = [
            ("handheld", "handheld", self.query.handheld_only),
            ("installed", "installed_only", self.query.installed_only),
            ("updates", "updates", self.query.updates_only),
            ("achievements", "achievements", self.query.achievements_only),
            ("multiplayer", "multiplayer", self.query.multiplayer_only),
            ("hide-soon", "hide_soon", self.query.hide_upcoming),
        ];

        let filters = div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .child(
                chip("recomp-sort", sort_label, true).on_click(cx.listener(|page, _, _, cx| {
                    page.set(cx, |p| {
                        let i = SORTS
                            .iter()
                            .position(|(s, _)| *s == p.query.sort_by)
                            .unwrap_or(0);
                        p.query.sort_by = SORTS[(i + 1) % SORTS.len()].0;
                    })
                })),
            )
            .child(
                chip(
                    "recomp-os",
                    if self.this_pc_only {
                        t("this_pc")
                    } else {
                        t("os_all")
                    },
                    self.this_pc_only,
                )
                .on_click(
                    cx.listener(|page, _, _, cx| {
                        page.set(cx, |p| p.this_pc_only = !p.this_pc_only)
                    }),
                ),
            )
            .child(
                chip("recomp-genre", genre_label, self.query.genre.is_some()).on_click(
                    cx.listener(move |page, _, _, cx| {
                        let next = cycle(&page.query.genre, &genres);
                        page.set(cx, |p| p.query.genre = next)
                    }),
                ),
            )
            .child(
                chip(
                    "recomp-feature",
                    feature_label,
                    self.query.feature.is_some(),
                )
                .on_click(cx.listener(|page, _, _, cx| {
                    let next = cycle(&page.query.feature, &FEATURES);
                    page.set(cx, |p| p.query.feature = next)
                })),
            )
            .child(
                chip(
                    "recomp-new",
                    format!("{} ({})", t("new_only"), result.new_count),
                    self.new_only,
                )
                .on_click(cx.listener(|page, _, _, cx| page.set(cx, |p| p.new_only = !p.new_only))),
            )
            .children(toggles.into_iter().map(|(id, key, active)| {
                chip(format!("recomp-{id}"), t(key), active).on_click(cx.listener(
                    move |page, _, _, cx| {
                        page.set(cx, |p| {
                            let q = &mut p.query;
                            match id {
                                "handheld" => q.handheld_only = !q.handheld_only,
                                "installed" => q.installed_only = !q.installed_only,
                                "updates" => q.updates_only = !q.updates_only,
                                "achievements" => q.achievements_only = !q.achievements_only,
                                "multiplayer" => q.multiplayer_only = !q.multiplayer_only,
                                _ => q.hide_upcoming = !q.hide_upcoming,
                            }
                        })
                    },
                ))
            }));

        const TOP_ORIGINS: usize = 10;
        let shown = if self.all_origins {
            result.origins.len()
        } else {
            TOP_ORIGINS
        };
        let mut consoles = div().flex().flex_wrap().gap(px(8.)).child(
            chip(
                "recomp-origin-all",
                t("consoles_all"),
                self.query.origin.is_none(),
            )
            .on_click(cx.listener(|page, _, _, cx| page.set(cx, |p| p.query.origin = None))),
        );
        for origin in result.origins.iter().take(shown) {
            let id = origin.id.clone();
            let active = self.query.origin.as_deref() == Some(id.as_str());
            consoles = consoles.child(
                chip(
                    format!("recomp-origin-{id}"),
                    format!("{} ({})", origin.name, origin.count),
                    active,
                )
                .on_click(cx.listener(move |page, _, _, cx| {
                    let id = id.clone();
                    page.set(cx, |p| {
                        p.query.origin = if active { None } else { Some(id) }
                    })
                })),
            );
        }
        if result.origins.len() > TOP_ORIGINS {
            let label = if self.all_origins {
                t("consoles_less").to_string()
            } else {
                format!(
                    "{} (+{})",
                    t("consoles_more"),
                    result.origins.len() - TOP_ORIGINS
                )
            };
            consoles = consoles.child(chip("recomp-origin-more", label, false).on_click(
                cx.listener(|page, _, _, cx| {
                    page.all_origins = !page.all_origins;
                    cx.notify();
                }),
            ));
        }

        // Full-width portrait cover grid (matching Big Picture Recompilations)
        let tiles: Vec<AnyElement> = result
            .items
            .iter()
            .map(|row| self.tile(row, cx))
            .collect();

        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(consoles)
            .child(filters)
            .child(
                div()
                    .text_size(px(theme::HINT_SIZE))
                    .text_color(hex(theme::SUBTLE))
                    .child(format!(
                        "{} / {}{}",
                        result.total,
                        result.all_count,
                        if result.offline {
                            format!(" · {}", t("offline"))
                        } else {
                            String::new()
                        }
                    )),
            );
        if tiles.is_empty() {
            body = body.child(div().text_color(hex(theme::SUBTLE)).child(t("empty")));
        } else {
            body = body.child(div().flex().flex_wrap().gap(px(16.)).children(tiles));
        }
        if result.items.len() < result.total && !self.new_only {
            body = body.child(
                button("recomp-more", ButtonTheme::Outline)
                    .label(t("more"))
                    .on_click(cx.listener(|page, _, _, cx| {
                        let limit = page.query.limit.unwrap_or(PAGE_SIZE) + PAGE_SIZE;
                        page.query.limit = Some(limit.min(200));
                        cx.notify();
                    })),
            );
        }
        self.page_shell(window, cx, header, body.into_any_element())
    }
}

impl RecompCatalogPage {
    #[allow(dead_code)]
    fn row(
        &self,
        row: &hydra_recomp::query::ResultItem,
        now: chrono::DateTime<chrono::Utc>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let item = &row.item;
        let mut badges: Vec<AnyElement> = Vec::new();
        if let Some(status) = item.status {
            badges.push(badge(t(status_key(status)), 0x5b5f6b));
        }
        if is_recently_added(&item.added_at, now) {
            badges.push(badge(t("badge_new"), theme::BRAND_TEAL));
        }
        if row.update_available {
            badges.push(badge(t("badge_update"), theme::WARNING));
        }
        if !item.games.is_empty() {
            badges.push(badge(
                &format!("{} · {}", t("badge_pack"), item.games.len()),
                theme::BRAND_BLUE,
            ));
        }
        let runs_here =
            item.systems.is_empty() || item.systems.contains(&hydra_recomp::release::current_os());
        let action = self.actions.get(&item.slug).cloned();
        let id = SharedString::from(format!("recomp-row-{}", item.slug));
        let primary: AnyElement = match (&action, row.installed) {
            (Some(Action::Installing), _) => button(
                gpui::ElementId::Name(format!("{id}-busy").into()),
                ButtonTheme::Dark,
            )
            .disabled(true)
            .label(t("installing"))
            .into_any_element(),
            (_, true) if row.update_available => {
                let it = item.clone();
                button(
                    gpui::ElementId::Name(format!("{id}-upd").into()),
                    ButtonTheme::Primary,
                )
                .label(t("update"))
                .on_click(cx.listener(move |page, _, _, cx| page.install(&it, cx)))
                .into_any_element()
            }
            (_, true) => {
                let it = item.clone();
                button(
                    gpui::ElementId::Name(format!("{id}-play").into()),
                    ButtonTheme::Primary,
                )
                .label(t("play"))
                .on_click(cx.listener(move |page, _, _, cx| page.play(&it, cx)))
                .into_any_element()
            }
            (_, false) => {
                let it = item.clone();
                button(
                    gpui::ElementId::Name(format!("{id}-inst").into()),
                    ButtonTheme::Outline,
                )
                .disabled(!runs_here || item.status == Some(RecompStatus::Soon))
                .label(t("install"))
                .on_click(cx.listener(move |page, _, _, cx| page.install(&it, cx)))
                .into_any_element()
            }
        };
        let subtitle = [
            item.origin_name.clone(),
            Some(item.author.clone()),
            Some(format!("v{}", item.version)),
            item.genre.clone(),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");

        div()
            .id(id)
            .flex_none()
            .w(px(340.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .p(px(18.))
            .rounded(px(18.))
            .bg(hex(theme::SURFACE_CARD))
            .border_1()
            .border_color(theme::white(0.06))
            .child(
                div()
                    .flex_none()
                    .w_full()
                    .h(px(400.))
                    .rounded(px(14.))
                    .overflow_hidden()
                    .bg(hex(theme::SURFACE_ELEVATED))
                    .when_some(
                        item.cover_url
                            .as_ref()
                            .or(item.icon_url.as_ref())
                            .and_then(|url| self.images.get(url).cloned().flatten()),
                        |d, image| d.child(crate::components::cover::cover_rounded(image, 14.)),
                    ),
            )
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(hex(theme::MUTED))
                                    .truncate()
                                    .child(item.name.clone()),
                            )
                            .children(badges),
                    )
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .truncate()
                            .child(subtitle),
                    )
                    .when_some(item.blurb.clone(), |d, blurb| {
                        d.child(
                            div()
                                .text_size(px(theme::SMALL_SIZE))
                                .text_color(hex(theme::BODY))
                                .line_clamp(8)
                                .child(blurb),
                        )
                    })
                    .when(row.installed && item.games.len() > 1, |d| {
                        d.child(div().flex().flex_wrap().gap(px(6.)).children(
                            item.games.iter().map(|game| {
                                let it = item.clone();
                                let game_id = game.id.clone();
                                button(
                                    gpui::ElementId::Name(
                                        format!("recomp-pack-{}-{}", item.slug, game.id).into(),
                                    ),
                                    ButtonTheme::Outline,
                                )
                                .label(t("play_game").replace("{}", &game.name))
                                .on_click(cx.listener(
                                    move |page, _, _, cx| {
                                        page.play_game(&it, Some(game_id.clone()), cx)
                                    },
                                ))
                            }),
                        ))
                    })
                    .when_some(
                        match &action {
                            Some(Action::Failed(reason)) => Some(reason.clone()),
                            _ => None,
                        },
                        |d, reason| {
                            d.child(
                                div()
                                    .text_size(px(theme::SMALL_SIZE))
                                    .text_color(hex(theme::ERROR))
                                    .child(format!("{} : {reason}", t("failed"))),
                            )
                        },
                    ),
            )
            .when(row.installed, |d| {
                d.child(
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::SUCCESS))
                        .child(t("installed")),
                )
            })
            .child({
                let detail_path = format!("/recompilation/{}/{}", item.object_id, item.slug);
                let details_btn = button(
                    gpui::ElementId::Name(format!("recomp-row-{}-details", item.slug).into()),
                    ButtonTheme::Outline,
                )
                .label(if fr() { "Détails" } else { "Details" })
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(NavEvent::Navigate(detail_path.clone()));
                }));
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().flex_1().child(primary))
                    .child(details_btn)
            })
            .into_any_element()
    }
}

impl RecompCatalogPage {
    fn tile(
        &self,
        row: &hydra_recomp::query::ResultItem,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let item = &row.item;
        let detail_path = format!("/recompilation/{}/{}", item.object_id, item.slug);
        let easy = item
            .needs
            .as_deref()
            .is_none_or(|n| n.trim().is_empty() || n.to_lowercase().contains("nothing"))
            || item.tags.iter().any(|t| t.eq_ignore_ascii_case("easy"));
        let pack_count = item.games.len();
        let subtitle = item
            .origin_name
            .clone()
            .unwrap_or_else(|| "PC".to_string());

        div()
            .id(SharedString::from(format!("recomp-tile-{}", item.slug)))
            .w(px(172.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .cursor_pointer()
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(NavEvent::Navigate(detail_path.clone()));
            }))
            .child(
                div()
                    .relative()
                    .w(px(172.))
                    .h(px(244.))
                    .rounded(px(16.))
                    .overflow_hidden()
                    .bg(hex(theme::SURFACE_CARD))
                    .border_1()
                    .border_color(theme::white(0.08))
                    .hover(|s| s.border_color(hex(theme::BRAND_TEAL)))
                    .when_some(
                        item.cover_url
                            .as_ref()
                            .or(item.icon_url.as_ref())
                            .and_then(|url| self.images.get(url).cloned().flatten()),
                        |d, image| d.child(crate::components::cover::cover_rounded(image, 16.)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .h(px(52.))
                            .bg(gpui::linear_gradient(
                                180.,
                                gpui::linear_color_stop(theme::rgba8(11, 17, 25, 0.0), 0.),
                                gpui::linear_color_stop(theme::rgba8(11, 17, 25, 0.88), 1.),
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
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .child(
                                        div()
                                            .w(px(22.))
                                            .h(px(22.))
                                            .rounded_full()
                                            .bg(theme::rgba8(15, 23, 34, 0.84))
                                            .border_1()
                                            .border_color(theme::white(0.14))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                div().w(px(7.)).h(px(7.)).rounded_full().bg(hex(
                                                    if row.installed {
                                                        theme::BRAND_TEAL
                                                    } else {
                                                        theme::ACCENT_CYAN
                                                    },
                                                )),
                                            ),
                                    )
                                    .when(easy, |d| {
                                        d.child(
                                            div()
                                                .px(px(7.))
                                                .py(px(3.))
                                                .rounded(px(8.))
                                                .bg(theme::rgba8(15, 23, 34, 0.84))
                                                .border_1()
                                                .border_color(theme::white(0.12))
                                                .text_size(px(10.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(theme::white(0.92))
                                                .child(if fr() { "Facile" } else { "Easy" }),
                                        )
                                    }),
                            )
                            .when(pack_count > 1, |d| {
                                d.child(
                                    div()
                                        .px(px(7.))
                                        .py(px(3.))
                                        .rounded(px(8.))
                                        .bg(theme::rgba8(15, 23, 34, 0.84))
                                        .border_1()
                                        .border_color(theme::white(0.12))
                                        .text_size(px(10.))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme::white(0.92))
                                        .child(pack_count.to_string()),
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
                            .text_size(px(theme::SMALL_SIZE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(if row.installed {
                                theme::BRAND_TEAL
                            } else {
                                theme::MUTED
                            }))
                            .truncate()
                            .child(item.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(hex(theme::SUBTLE))
                            .truncate()
                            .child(subtitle),
                    ),
            )
            .into_any_element()
    }

    /// The page: header and body in the shared scroller (wheel, scrollbar).
    fn page_shell(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        header: impl IntoElement,
        body: AnyElement,
    ) -> AnyElement {
        let now = Instant::now();
        if self.scroll.animating(now) {
            window.request_animation_frame();
        }
        let column = div()
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(header)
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
            .into_any_element()
    }
}

/// At startup: the catalog is read from disk (and refreshed when stale) so
/// the page has it ready, and RecompLauncher's installs are adopted.
pub fn warm() {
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
