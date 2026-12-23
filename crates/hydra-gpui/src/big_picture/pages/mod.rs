//! The routed pages. A route without its page shows a placeholder that
//! registers the page's entry region with one focus item, so the shell's
//! navigation (route focus, sidebar return, back) works on every route.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Styled, WeakEntity,
    Window, div, px,
};

mod catalogue;
// Dev-OS fork: the RecompLauncher catalog
mod bilan; // Dev-OS fork
mod cleanup; // Dev-OS fork
mod component_lab;
mod downloads;
mod emulators;
mod game;
mod game_achievements;
pub mod home;
pub(in crate::big_picture) mod library;
mod mods; // Dev-OS fork
mod performance; // Dev-OS fork
mod profile;
mod recomp_catalog;
mod recomp_detail;
pub(in crate::big_picture) mod screenshots;
pub(in crate::big_picture) mod settings;
pub(in crate::big_picture) use game::assets_record as game_assets_record;

use super::app::BigPicture;
use super::nav::{self, elements::FocusItem, elements::Group, layout as ids};
use super::router::{Location, Route};
use super::theme;

pub struct Pages {
    #[allow(dead_code)]
    root: WeakEntity<BigPicture>,
    library: library::LibraryPage,
    downloads: downloads::DownloadsPage,
    pub(in crate::big_picture) game: game::GamePage,
    pub(in crate::big_picture) lab: component_lab::ComponentLab,
    game_achievements: game_achievements::GameAchievementsPage,
    home: home::HomePage,
    emulators: emulators::EmulatorsPage,
    bilan: bilan::BilanPage,
    cleanup: cleanup::CleanupPage,
    performance: performance::PerformancePage,
    mods: mods::ModsPage,
    settings: settings::SettingsPage,
    pub(in crate::big_picture) profile: profile::ProfilePage,
    catalogue: catalogue::CataloguePage,
}

impl Pages {
    pub fn achievements_updated(
        &mut self,
        shop: &str,
        object_id: &str,
        list: &[hydra_core::achievements::Achievement],
    ) -> bool {
        let game = self.game.achievements_updated(shop, object_id, list);
        let page = self
            .game_achievements
            .achievements_updated(shop, object_id, list);
        game || page
    }

    pub fn new(
        root: WeakEntity<BigPicture>,
        _window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> Self {
        Pages {
            library: library::LibraryPage::new(root.clone(), cx),
            downloads: downloads::DownloadsPage::new(root.clone()),
            game: game::GamePage::new(root.clone()),
            lab: component_lab::ComponentLab::new(root.clone()),
            game_achievements: game_achievements::GameAchievementsPage::new(root.clone()),
            home: home::HomePage::new(root.clone()),
            emulators: emulators::EmulatorsPage::new(),
            bilan: bilan::BilanPage::new(),
            cleanup: cleanup::CleanupPage::new(),
            performance: performance::PerformancePage::new(),
            mods: mods::ModsPage::default(),
            settings: settings::SettingsPage::new(root.clone()),
            profile: profile::ProfilePage::new(root.clone()),
            catalogue: catalogue::CataloguePage::new(root.clone()),
            root,
        }
    }

    /// The location changed (a page is created, kept or dropped).
    pub fn location_changed(&mut self, location: &Location, cx: &mut Context<BigPicture>) {
        // the profile's `?screenshot=` (a screenshot notification): the
        // screenshot opens by id, then the parameter (and `tab`) leaves the
        // location (a replace)
        if let Route::Profile { user_id } = location.route()
            && let Some(screenshot) = super::router::search_param(&location.search, "screenshot")
            && crate::screenshot_ui::enabled()
        {
            let me = crate::app::user_details()
                .and_then(|u| u.get("id").and_then(|v| v.as_str()).map(str::to_string));
            if let Some(target) = user_id.or(me) {
                let path = without_search_params(location, &["screenshot", "tab"]);
                cx.defer(move |cx| {
                    screenshots::lightbox::open_by_id(target, screenshot, cx);
                    if let Some(root) = crate::big_picture::root() {
                        root.update(cx, |root, cx| root.navigate(&path, true, cx));
                    }
                });
            }
        }
        // the profile's `?souvenir=` (a souvenir notification): opened once
        // the souvenirs load, the parameter dropped (a replace)
        if let Route::Profile { .. } = location.route()
            && let Some(souvenir) = super::router::search_param(&location.search, "souvenir")
        {
            profile::souvenir_lightbox::request(souvenir);
            let path = without_search_params(location, &["souvenir"]);
            cx.defer(move |cx| {
                if let Some(root) = crate::big_picture::root() {
                    root.update(cx, |root, cx| root.navigate(&path, true, cx));
                }
            });
        }
        // the game page's `?openCloudSaveConflict=1` (where a launch blocked
        // by a cloud save conflict sends it): the cloud modal opens once the
        // game is eligible, the parameter leaves the location (a replace)
        if let Route::Game { .. } = location.route()
            && super::router::search_param(&location.search, "openCloudSaveConflict").as_deref()
                == Some("1")
        {
            self.game.cloud_conflict_link = true;
            let path = without_search_params(location, &["openCloudSaveConflict"]);
            cx.defer(move |cx| {
                if let Some(root) = crate::big_picture::root() {
                    root.update(cx, |root, cx| root.navigate(&path, true, cx));
                }
            });
        }
        // a page that isn't routed any more unmounts
        if location.route() != Route::Home {
            self.home.unmount();
        }
        self.settings
            .location_changed(location.route() == Route::Settings, &location.search);
        // the catalogue sets its header title; the other pages keep the
        // default one
        let fr = crate::app::i18n().language().starts_with("fr");
        match location.route() {
            Route::Catalogue => {
                nav::set_history_top_title(if fr { "Jeux PC" } else { "PC Games" });
            }
            Route::EmulationGames => {
                nav::set_history_top_title(if fr {
                    "Jeux Émulation"
                } else {
                    "Emulation Games"
                });
            }
            _ => {}
        }
        self.cleanup.left(); // Dev-OS fork
        self.mods.left();
        self.catalogue.location_changed(
            matches!(location.route(), Route::Catalogue | Route::EmulationGames),
            location.route() == Route::EmulationGames,
            &location.search,
        );
    }

    /// The routed page.
    pub fn render(
        &mut self,
        route: &Route,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> Option<AnyElement> {
        // every route has its page: the placeholder stays for new ones
        let (name, region): (&'static str, &'static str) = match route {
            Route::Home => return Some(self.home.render(window, cx)),
            Route::Catalogue | Route::EmulationGames => {
                return Some(self.catalogue.render(window, cx));
            }
            Route::ComponentLab => return Some(self.lab.render(window, cx)),
            Route::Downloads => return Some(self.downloads.render(window, cx)),
            Route::Settings => return Some(self.settings.render(route, window, cx)),
            Route::Library => return Some(self.library.render(window, cx)),
            Route::Profile { user_id } => {
                return Some(self.profile.render(user_id.as_deref(), window, cx));
            }
            Route::Game { shop, object_id } => {
                if hydra_recomp::is_catalog_object_id(object_id) || shop == "recompilation" {
                    let slug = object_id
                        .strip_prefix(hydra_recomp::OBJECT_ID_PREFIX)
                        .unwrap_or(object_id);
                    return Some(recomp_detail::render(object_id, slug, window, cx));
                }
                return Some(self.game.render(shop, object_id, window, cx));
            }
            Route::Recompilation { object_id, slug } => {
                return Some(recomp_detail::render(object_id, slug, window, cx));
            }
            Route::GameAchievements { shop, object_id } => {
                return Some(self.game_achievements.render(shop, object_id, window, cx));
            }
            Route::RecompCatalog => return Some(recomp_catalog::render(window, cx)),
            Route::Bilan => return Some(self.bilan.render(window, cx)),
            Route::Performance { shop, object_id } => {
                return Some(self.performance.render(shop, object_id, window, cx));
            }
            Route::Mods { slug } => return Some(self.mods.render(slug, window, cx)),
            Route::Cleanup => return Some(self.cleanup.render(window, cx)),
            Route::Emulators => {
                return Some(
                    self.emulators
                        .render(&mut self.settings.emulation, window, cx),
                );
            }
            Route::NotFound => return None,
        };
        #[allow(unreachable_code)]
        Some(placeholder(name, region))
    }
}

/// The location's path without the search parameters `names` (for a
/// replace).
fn without_search_params(location: &Location, names: &[&str]) -> String {
    let rest: Vec<String> = super::router::parse_search(&location.search)
        .into_iter()
        .filter(|(k, _)| !names.contains(&k.as_str()))
        .map(|(k, v)| {
            format!(
                "{}={}",
                hydra_core::screenshots::feed::encode_component(&k),
                hydra_core::screenshots::feed::encode_component(&v)
            )
        })
        .collect();
    if rest.is_empty() {
        location.pathname.clone()
    } else {
        format!("{}?{}", location.pathname, rest.join("&"))
    }
}

/// A route without its page yet: its entry region and one focus item.
#[allow(dead_code)]
fn placeholder(name: &'static str, region: &'static str) -> AnyElement {
    let item = format!("placeholder-{region}");
    Group::vertical(region).scope(|| {
        let focused = nav::is_focus_visible(&item);
        div()
            .relative()
            .size_full()
            .p(px(theme::spacing(16.)))
            .child(nav::elements::region_probe(region))
            .child(
                FocusItem::new(item.clone()).wrap(
                    div()
                        .id("placeholder")
                        .relative()
                        .px(px(theme::spacing(6.)))
                        .py(px(theme::spacing(4.)))
                        .rounded(px(theme::spacing(1.)))
                        .border_1()
                        .border_color(if focused {
                            theme::text_secondary()
                        } else {
                            theme::secondary_border()
                        })
                        .text_color(theme::text())
                        .child(format!("{name} (not ported yet)")),
                ),
            )
            .into_any_element()
    })
}
