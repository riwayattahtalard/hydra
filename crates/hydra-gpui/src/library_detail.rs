//! Dev-OS fork: the library's "list + details" view. The games the library
//! shows (its filters and search apply), grouped in a list on the left, and
//! the selected game's sheet on the right: its art, Play, play time,
//! HowLongToBeat and its details. The grid stays the other view; the
//! `libraryDetailView` setting remembers the choice.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, linear_color_stop, linear_gradient,
    prelude::*, px,
};
use hydra_core::library::LibraryGame;

use crate::game::hltb_search;
use crate::marelle;
use crate::theme::{self, hex, white};

const HERO_RADIUS: f32 = 22.;
const HERO_HEIGHT: f32 = 330.;

/// A logo as large as fits in 340 by 110.
fn logo_size(image: &gpui::RenderImage) -> (f32, f32) {
    let size = image.size(0);
    let (w, h) = (size.width.0.max(1) as f32, size.height.0.max(1) as f32);
    let fit = (340. / w).min(110. / h);
    ((w * fit).round(), (h * fit).round())
}

pub const PREF: &str = "libraryDetailView";

pub fn enabled() -> bool {
    crate::services::prefs::get()
        .get(PREF)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
}

pub fn set(on: bool, cx: &mut gpui::App) {
    let mut patch = serde_json::Map::new();
    patch.insert(PREF.into(), serde_json::Value::Bool(on));
    crate::services::prefs::update(patch, cx);
}

fn fr() -> bool {
    crate::app::i18n().language().starts_with("fr")
}

fn t(en: &'static str, fr_text: &'static str) -> &'static str {
    if fr() { fr_text } else { en }
}

/// The small picture of a game's row.
fn row_icon(game: &LibraryGame) -> Option<String> {
    game.str("iconUrl")
        .filter(|url| !url.is_empty())
        .map(str::to_string)
        .or_else(|| crate::marelle::portrait_url(game).map(|url| url.to_string()))
}

fn group_of(game: &LibraryGame) -> &'static str {
    if hydra_core::library::is_recompilation(game) {
        t("Recompilations", "Recompilations")
    } else if game.shop() == "launchbox" {
        t("Classics", "Classiques")
    } else if game.executable_path().is_some() {
        t("PC · Installed", "PC · Installés")
    } else {
        t("PC · Not installed", "PC · Non installés")
    }
}

fn date(game: &LibraryGame, key: &str) -> String {
    game.str(key)
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.format("%d/%m/%Y").to_string())
        .unwrap_or_else(|| t("Never", "Jamais").to_string())
}

thread_local! {
    static CATALOGUE_FILTER: std::cell::RefCell<Option<(Option<String>, Option<i64>)>> =
        const { std::cell::RefCell::new(None) };
}

/// The catalogue filter a genre or feature link asked for (the shell
/// applies it when the catalogue opens).
pub fn take_catalogue_filter() -> Option<(Option<String>, Option<i64>)> {
    CATALOGUE_FILTER.with(|f| f.borrow_mut().take())
}

fn open_catalogue(genre: Option<String>, tag: Option<i64>, cx: &mut gpui::App) {
    CATALOGUE_FILTER.with(|f| *f.borrow_mut() = Some((genre, tag)));
    crate::shell::navigate("/catalogue", cx);
}

/// The Steam tag the catalogue filters a feature by, if it has one.
fn feature_tag(id: u64) -> Option<i64> {
    Some(match id {
        2 => 4182,   // Singleplayer
        1 => 3859,   // Multiplayer
        9 => 1685,   // Co-op
        38 => 3843,  // Online Co-Op
        36 => 1775,  // PvP
        24 => 10816, // Split Screen
        28 => 7481,  // Controller
        _ => return None,
    })
}

/// Steam's category ids as (id, name) (the ones a game sheet shows).
fn features(ids: &[u64]) -> Vec<(u64, &'static str)> {
    const NAMES: &[(u64, &str, &str)] = &[
        (2, "Single-player", "Solo"),
        (1, "Multi-player", "Multijoueur"),
        (9, "Co-op", "Coopération"),
        (38, "Online co-op", "Coop en ligne"),
        (36, "Online PvP", "JcJ en ligne"),
        (24, "Shared/split screen", "Écran partagé"),
        (22, "Steam achievements", "Succès Steam"),
        (23, "Steam Cloud", "Sauvegardes Cloud"),
        (28, "Full controller support", "Compatible manette"),
        (18, "Partial controller support", "Manette partielle"),
        (29, "Trading cards", "Cartes à échanger"),
        (30, "Steam Workshop", "Steam Workshop"),
        (44, "Remote Play Together", "Remote Play Together"),
        (43, "Remote Play on TV", "Remote Play sur TV"),
        (41, "Remote Play on phone", "Remote Play sur téléphone"),
        (25, "Leaderboards", "Classements"),
        (35, "In-app purchases", "Achats intégrés"),
        (8, "Valve Anti-Cheat", "Anti-triche Valve"),
        (13, "Captions", "Sous-titres"),
        (62, "Family Sharing", "Partage familial"),
    ];
    let fr = fr();
    NAMES
        .iter()
        .filter(|(id, _, _)| ids.contains(id))
        .map(|(id, en, fr_text)| (*id, if fr { *fr_text } else { *en }))
        .collect()
}

pub struct LibraryDetail {
    games: Vec<LibraryGame>,
    selected: Option<String>,
    collapsed: std::collections::HashSet<&'static str>,
    images: HashMap<String, Option<Arc<gpui::RenderImage>>>,
    hltb: HashMap<String, Option<Vec<crate::game::data::Hltb>>>,
    list_scroll: gpui::ScrollHandle,
    sheet_scroll: gpui::ScrollHandle,
    /// Steam's details (genres, studios, trailer) by game.
    details: HashMap<String, Option<Arc<hydra_store::steam::AppDetails>>>,
    /// Hydra's community score (averageScore, out of 5) by game.
    ratings: HashMap<String, Option<f64>>,
    /// The selected game's trailer, and the one to free on the next draw.
    player: Option<crate::game::media::Player>,
    retired: Vec<crate::game::media::Player>,
    /// The last draw: the trailer pauses once the view stops drawing.
    drawn_at: std::rc::Rc<std::cell::Cell<std::time::Instant>>,
    _watch: gpui::Task<()>,
}

impl LibraryDetail {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let drawn_at = std::rc::Rc::new(std::cell::Cell::new(std::time::Instant::now()));
        // the page left or the grid back: pause the trailer
        let watch = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(400))
                    .await;
                let alive = this.update(cx, |view, _| {
                    let idle =
                        view.drawn_at.get().elapsed() > std::time::Duration::from_millis(400);
                    if idle
                        && let Some(player) = view.player.as_mut()
                        && player.playing
                    {
                        player.pause();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        Self {
            games: Vec::new(),
            selected: None,
            collapsed: Default::default(),
            images: HashMap::new(),
            hltb: HashMap::new(),
            list_scroll: gpui::ScrollHandle::new(),
            sheet_scroll: gpui::ScrollHandle::new(),
            details: HashMap::new(),
            ratings: HashMap::new(),
            player: None,
            retired: Vec::new(),
            drawn_at: drawn_at.clone(),
            _watch: watch,
        }
    }

    /// The games the library shows now, in its order.
    pub fn set_games(&mut self, games: Vec<LibraryGame>, cx: &mut Context<Self>) {
        let same = games.len() == self.games.len()
            && games
                .iter()
                .zip(&self.games)
                .all(|(a, b)| a.identity_key() == b.identity_key());
        if same {
            return;
        }
        self.games = games;
        let keep = self
            .selected
            .as_ref()
            .is_some_and(|k| self.games.iter().any(|g| &g.identity_key() == k));
        if !keep {
            self.selected = self.games.first().map(LibraryGame::identity_key);
        }
        self.request(cx);
        cx.notify();
    }

    fn selected_game(&self) -> Option<LibraryGame> {
        let key = self.selected.as_ref()?;
        self.games
            .iter()
            .find(|g| &g.identity_key() == key)
            .cloned()
    }

    fn load_image(&mut self, url: Option<&str>, width: f32, cx: &mut Context<Self>) {
        let Some(url) = url.filter(|u| !u.is_empty()).map(str::to_string) else {
            return;
        };
        if self.images.contains_key(&url) {
            return;
        }
        self.images.insert(url.clone(), None);
        let this = cx.entity().downgrade();
        let key = url.clone();
        let device_w = (width * crate::app::scale()).ceil() as u32;
        crate::images::load_max_width(url, device_w, move |image, cx| {
            let _ = this.update(cx, |view, cx| {
                view.images.insert(key, Some(image));
                cx.notify();
            });
        });
    }

    fn image(&self, url: Option<&str>) -> Option<Arc<gpui::RenderImage>> {
        url.and_then(|u| self.images.get(u).cloned().flatten())
    }

    /// Hydra's community score: the stats cache (fresh for an hour, as the
    /// game page keeps it), else the API.
    fn request_rating(&mut self, game: &LibraryGame, cx: &mut Context<Self>) {
        let key = game.identity_key();
        if self.ratings.contains_key(&key) {
            return;
        }
        self.ratings.insert(key.clone(), None);
        let (shop, id) = (game.shop().to_string(), game.object_id().to_string());
        let this = cx.entity().downgrade();
        crate::ui_thread::spawn(
            "library-detail-rating",
            move || {
                let db = crate::app::db();
                let cached: Option<serde_json::Value> = db.get_in(
                    hydra_db::keys::GAME_STATS_CACHE,
                    &hydra_db::keys::game(&shop, &id),
                );
                let stats = cached.or_else(|| {
                    crate::app::api()
                        .get(
                            &format!("/games/{shop}/{id}/stats"),
                            &[],
                            hydra_core::api::Options::public(),
                        )
                        .ok()
                });
                stats
                    .and_then(|s| s.get("averageScore").and_then(serde_json::Value::as_f64))
                    .filter(|s| *s > 0.0)
            },
            move |rating, cx| {
                let _ = this.update(cx, |view, cx| {
                    view.ratings.insert(key, rating);
                    cx.notify();
                });
            },
        );
    }

    /// Steam's details of a Steam game, then its trailer.
    fn request_details(&mut self, game: &LibraryGame, cx: &mut Context<Self>) {
        if let Some(old) = self.player.take() {
            self.retired.push(old);
        }
        let key = game.identity_key();
        if let Some(Some(details)) = self.details.get(&key).cloned() {
            self.open_trailer(&details);
            return;
        }
        if self.details.contains_key(&key) {
            return;
        }
        let Some(app_id) = (game.shop() == "steam")
            .then(|| game.object_id().parse::<u64>().ok())
            .flatten()
        else {
            self.details.insert(key, None);
            return;
        };
        self.details.insert(key.clone(), None);
        let this = cx.entity().downgrade();
        let locale = crate::app::i18n().language().to_string();
        crate::ui_thread::spawn(
            "library-detail-steam",
            move || {
                crate::game::data::load_details(&crate::app::db(), app_id, &locale).map(Arc::new)
            },
            move |details, cx| {
                let _ = this.update(cx, |view, cx| {
                    view.details.insert(key.clone(), details.clone());
                    if view.selected.as_ref() == Some(&key)
                        && let Some(details) = details
                    {
                        view.open_trailer(&details);
                    }
                    cx.notify();
                });
            },
        );
    }

    fn open_trailer(&mut self, details: &hydra_store::steam::AppDetails) {
        let Some(url) = details
            .movies
            .iter()
            .find_map(|m| m.best_source().map(str::to_string))
        else {
            return;
        };
        let autoplay = crate::services::prefs::get()
            .get("autoplayGameTrailers")
            .and_then(serde_json::Value::as_bool)
            != Some(false)
            && !crate::theme::software_rendering();
        self.player = Some(crate::game::media::Player::open(
            0,
            url,
            Vec::new(),
            720,
            autoplay,
        ));
    }

    fn trailer(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let player = self.player.as_ref()?;
        let frame = player.frame.clone();
        let fit = player.fit.clone();
        let seen = player.seen.clone();
        let playing = player.playing;
        Some(
            div()
                .id("library-detail-trailer")
                .relative()
                .w_full()
                .max_w(px(760.))
                .h(px(400.))
                .rounded(px(16.))
                .overflow_hidden()
                .bg(gpui::black())
                .cursor_pointer()
                .on_click(cx.listener(|view, _, _, cx| {
                    if let Some(player) = view.player.as_mut() {
                        player.toggle();
                    }
                    cx.notify();
                }))
                .child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            crate::game::media::mark_seen(window, bounds, &seen);
                            if let Some(frame) = frame {
                                let s = frame.size();
                                let aspect = s.width.0 as f32 / s.height.0.max(1) as f32;
                                let (bw, bh) =
                                    (f32::from(bounds.size.width), f32::from(bounds.size.height));
                                let (w, h) = if bw / bh > aspect {
                                    (bh * aspect, bh)
                                } else {
                                    (bw, bw / aspect)
                                };
                                let rect = gpui::Bounds::new(
                                    gpui::point(
                                        bounds.origin.x + px((bw - w) / 2.),
                                        bounds.origin.y + px((bh - h) / 2.),
                                    ),
                                    gpui::size(px(w), px(h)),
                                );
                                crate::game::media::paint_frame(
                                    window,
                                    bounds,
                                    rect,
                                    gpui::Corners::all(px(16.)),
                                    frame,
                                    &fit,
                                );
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
                .when(!playing, |d| {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .size(px(64.))
                                    .rounded_full()
                                    .bg(theme::cyan(0.9))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(26.))
                                    .text_color(gpui::black())
                                    .child("▶"),
                            ),
                    )
                })
                .into_any_element(),
        )
    }

    /// The selected game's art and HowLongToBeat times.
    fn request(&mut self, cx: &mut Context<Self>) {
        let Some(game) = self.selected_game() else {
            return;
        };
        // the rows' icons (the cover when a game has no icon)
        let icons: Vec<String> = self.games.iter().filter_map(row_icon).collect();
        for url in icons {
            self.load_image(Some(&url), 64., cx);
        }
        let hero = game
            .str("libraryHeroImageUrl")
            .or(game.str("coverImageUrl"))
            .map(str::to_string);
        self.load_image(hero.as_deref(), 1400., cx);
        let logo = game.str("logoImageUrl").map(str::to_string);
        self.load_image(logo.as_deref(), 420., cx);
        let key = game.identity_key();
        self.request_details(&game, cx);
        self.request_rating(&game, cx);
        if self.hltb.contains_key(&key) {
            return;
        }
        self.hltb.insert(key.clone(), None);
        let (shop, id) = (game.shop().to_string(), game.object_id().to_string());
        let this = cx.entity().downgrade();
        let (hours, minutes) = (
            crate::app::i18n().t("game_details.hours"),
            crate::app::i18n().t("game_details.minutes"),
        );
        crate::ui_thread::spawn(
            "library-detail-hltb",
            move || hltb_search::by_title(&shop, &id, &hours, &minutes),
            move |times, cx| {
                let _ = this.update(cx, |view, cx| {
                    view.hltb.insert(key, Some(times));
                    cx.notify();
                });
            },
        );
    }

    fn list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut groups: Vec<(&'static str, Vec<&LibraryGame>)> = Vec::new();
        for game in &self.games {
            let name = group_of(game);
            match groups.iter_mut().find(|(n, _)| *n == name) {
                Some((_, list)) => list.push(game),
                None => groups.push((name, vec![game])),
            }
        }
        let mut rows: Vec<gpui::AnyElement> = Vec::new();
        for (name, games) in groups {
            let collapsed = self.collapsed.contains(name);
            rows.push(
                div()
                    .id(gpui::ElementId::Name(format!("detail-group-{name}").into()))
                    .h(px(34.))
                    .flex_none()
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(10.))
                    .cursor_pointer()
                    .hover(|s| s.bg(white(0.05)))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        if !view.collapsed.remove(name) {
                            view.collapsed.insert(name);
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(hex(theme::SUBTLE))
                            .child(if collapsed { "▸" } else { "▾" }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(13.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::BODY))
                            .child(name),
                    )
                    .child(
                        div()
                            .px(px(8.))
                            .rounded(px(6.))
                            .bg(white(0.08))
                            .text_size(px(11.))
                            .text_color(hex(theme::SUBTLE))
                            .child(games.len().to_string()),
                    )
                    .into_any_element(),
            );
            if collapsed {
                continue;
            }
            for game in games {
                let key = game.identity_key();
                let active = self.selected.as_ref() == Some(&key);
                let icon = self.image(row_icon(game).as_deref());
                rows.push(
                    Self::row(game, active, icon)
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.selected = Some(key.clone());
                            view.sheet_scroll.set_offset(gpui::point(px(0.), px(0.)));
                            view.request(cx);
                            cx.notify();
                        }))
                        .into_any_element(),
                );
            }
        }
        div()
            .id("library-detail-list")
            .w(px(320.))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.list_scroll)
            .pb(px(24.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .children(rows)
    }

    /// A game of the list: its cover, name, console and hours; citron when
    /// it is the one on the right.
    fn row(
        game: &LibraryGame,
        active: bool,
        cover: Option<Arc<gpui::RenderImage>>,
    ) -> gpui::Stateful<gpui::Div> {
        let (ink, soft) = if active {
            (marelle::ON_ACCENT, marelle::ON_ACCENT)
        } else {
            (marelle::INK, marelle::MUTE)
        };
        let text =
            |size: f32, height: f32| div().truncate().text_size(px(size)).line_height(px(height));
        let played = game.displayed_play_time();
        div()
            .id(gpui::ElementId::Name(
                format!("detail-row-{}", game.identity_key()).into(),
            ))
            .h(px(60.))
            .flex_none()
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded(px(14.))
            .cursor_pointer()
            .map(crate::components::focus::keyboard_button)
            .map(|d| {
                if active {
                    d.bg(hex(marelle::CITRON))
                } else {
                    d.hover(|s| s.bg(hex(marelle::PANEL)))
                }
            })
            .child(
                div()
                    .size(px(42.))
                    .flex_none()
                    .rounded(px(11.))
                    .overflow_hidden()
                    .bg(hex(marelle::RAISED))
                    .when_some(cover, |d, image| {
                        d.child(crate::components::cover::cover_rounded(image, 11.))
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        text(15., 20.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(ink))
                            .child(game.title().to_string()),
                    )
                    .child(
                        text(13., 18.)
                            .text_color(hex(soft))
                            .child(marelle::runs_on(game).to_string()),
                    ),
            )
            .when(played >= 60_000., |d| {
                d.child(
                    text(14., 18.)
                        .flex_none()
                        .text_color(hex(ink))
                        .child(marelle::hours(played)),
                )
            })
    }

    /// One figure of the sheet: what it is, the figure, what to know of it.
    fn stat(label: &'static str, value: String, note: String) -> impl IntoElement {
        div()
            .flex_1()
            .min_w(px(150.))
            .p(px(20.))
            .rounded(px(18.))
            .bg(hex(marelle::PANEL))
            .flex()
            .flex_col()
            .gap(px(6.))
            .text_size(px(14.))
            .line_height(px(20.))
            .text_color(hex(marelle::MUTE))
            .child(div().truncate().child(label))
            .child(marelle::title(value, 28.))
            .child(div().truncate().child(note))
    }

    fn info_row(label: &'static str, value: String) -> impl IntoElement {
        div()
            .flex()
            .py(px(9.))
            .border_b_1()
            .border_color(white(0.06))
            .child(
                div()
                    .w(px(130.))
                    .flex_none()
                    .text_size(px(13.))
                    .text_color(hex(theme::SUBTLE))
                    .child(label),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .text_color(hex(theme::MUTED))
                    .child(value),
            )
    }

    /// What the game is and where it stands.
    fn marks(game: &LibraryGame) -> gpui::Div {
        let kind = marelle::kind_of(game);
        div()
            .flex()
            .gap(px(8.))
            .child(marelle::tag(
                kind.label(),
                kind.color(),
                hex(marelle::ON_ACCENT),
                12.,
            ))
            .child(marelle::tag(
                if game.is_installed() || hydra_core::library::is_recompilation(game) {
                    t("Installed", "Installé")
                } else {
                    t("Not installed", "Non installé")
                },
                hex(marelle::SINK),
                hex(marelle::INK),
                12.,
            ))
    }

    /// The play time, the achievements, how long the story is, the
    /// community's score: those that are known.
    fn figures(
        game: &LibraryGame,
        story: Option<String>,
        rating: Option<f64>,
    ) -> Vec<gpui::AnyElement> {
        let played = game.displayed_play_time();
        let last = marelle::last_played_ms(game).map(marelle::when_played);
        let mut out = vec![
            Self::stat(
                t("Play time", "Temps de jeu"),
                if played >= 60_000. {
                    marelle::hours(played)
                } else {
                    "0 h".into()
                },
                match last {
                    Some(when) => format!(
                        "{} {}",
                        t("Last played", "Dernière partie"),
                        marelle::decapital(&when)
                    ),
                    None => t("Not played yet", "Pas encore joué").into(),
                },
            )
            .into_any_element(),
        ];
        let count = |key: &str| game.number(key).unwrap_or(0.).max(0.);
        let (all, done) = (count("achievementCount"), count("unlockedAchievementCount"));
        if all > 0. {
            out.push(
                Self::stat(
                    t("Achievements", "Succès"),
                    format!("{} %", (done / all * 100.).round()),
                    if fr() {
                        format!("{done} sur {all} débloqués")
                    } else {
                        format!("{done} of {all} unlocked")
                    },
                )
                .into_any_element(),
            );
        }
        if let Some(story) = story {
            out.push(
                Self::stat(
                    t("To finish it", "Pour le finir"),
                    story,
                    t("From HowLongToBeat", "Selon HowLongToBeat").into(),
                )
                .into_any_element(),
            );
        }
        if let Some(rating) = rating {
            out.push(
                Self::stat(
                    t("Score", "Note"),
                    if fr() {
                        format!("{rating:.1}").replace('.', ",")
                    } else {
                        format!("{rating:.1}")
                    },
                    t("Out of 5, from the players", "Sur 5, selon les joueurs").into(),
                )
                .into_any_element(),
            );
        }
        out
    }

    fn sheet(&self, game: LibraryGame, cx: &mut Context<Self>) -> impl IntoElement {
        let details = self.details.get(&game.identity_key()).cloned().flatten();
        let rating = self.ratings.get(&game.identity_key()).cloned().flatten();
        let trailer = self.trailer(cx);
        let hero = self.image(
            game.str("libraryHeroImageUrl")
                .or(game.str("coverImageUrl")),
        );
        let logo = self.image(game.str("logoImageUrl"));
        let (shop, id, title) = (
            game.shop().to_string(),
            game.object_id().to_string(),
            game.title().to_string(),
        );
        let (shop2, id2) = (shop.clone(), id.clone());
        let hltb = self
            .hltb
            .get(&game.identity_key())
            .and_then(Option::as_ref)
            .and_then(|times| times.first())
            .and_then(|first| first.duration.split(' ').next())
            .filter(|n| !n.is_empty() && *n != "--")
            .map(|n| format!("{n} h"));
        let figures = Self::figures(&game, hltb, rating);
        let marks = Self::marks(&game);
        let installed =
            game.executable_path().is_some() || hydra_core::library::is_recompilation(&game);
        let platform = marelle::runs_on(&game).to_string();
        let source = match game.shop() {
            "steam" => "Steam".to_string(),
            "launchbox" => "LaunchBox".to_string(),
            "custom" => t("Custom", "Personnalisé").to_string(),
            other => other.to_string(),
        };
        div()
            .id("library-detail-sheet")
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            .overflow_y_scroll()
            .track_scroll(&self.sheet_scroll)
            .child(
                div()
                    .pb(px(48.))
                    .pr(px(14.))
                    .flex()
                    .flex_col()
                    .gap(px(24.))
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(HERO_HEIGHT))
                            .flex_none()
                            .rounded(px(HERO_RADIUS))
                            .overflow_hidden()
                            .bg(hex(marelle::PANEL))
                            .when_some(hero, |d, image| {
                                d.child(div().absolute().inset_0().child(
                                    crate::components::cover::cover_rounded(image, HERO_RADIUS),
                                ))
                            })
                            // the ground under the words
                            .child(div().absolute().inset_0().rounded(px(HERO_RADIUS)).bg(
                                linear_gradient(
                                    180.,
                                    linear_color_stop(theme::rgba8(21, 12, 26, 0.), 0.25),
                                    linear_color_stop(theme::rgba8(21, 12, 26, 0.94), 1.),
                                ),
                            ))
                            .child(
                                div()
                                    .absolute()
                                    .left(px(32.))
                                    .right(px(32.))
                                    .bottom(px(30.))
                                    .flex()
                                    .flex_col()
                                    .items_start()
                                    .gap(px(14.))
                                    .child(marks)
                                    .child(match logo {
                                        Some(image) => {
                                            let (w, h) = logo_size(&image);
                                            gpui::img(image).w(px(w)).h(px(h)).into_any_element()
                                        }
                                        None => {
                                            marelle::title(title.clone(), 44.).into_any_element()
                                        }
                                    })
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(10.))
                                            .child(
                                                crate::components::button(
                                                    "library-detail-play",
                                                    crate::components::ButtonTheme::Primary,
                                                )
                                                .glyph("play-fill", 14.)
                                                .label(t("Play", "Jouer"))
                                                .on_click(move |_, _, cx| {
                                                    crate::services::games::play(&shop, &id, cx)
                                                }),
                                            )
                                            .child(
                                                crate::components::button(
                                                    "library-detail-open",
                                                    crate::components::ButtonTheme::Outline,
                                                )
                                                .label(t("Open the game page", "Ouvrir la fiche"))
                                                .on_click(move |_, _, cx| {
                                                    crate::shell::navigate(
                                                        &format!(
                                                            "/game/{shop2}/{id2}?title={}",
                                                            crate::nav::encode(&title)
                                                        ),
                                                        cx,
                                                    )
                                                }),
                                            ),
                                    ),
                            ),
                    )
                    .child(div().flex().flex_wrap().gap(px(18.)).children(figures))
                    .children(trailer)
                    .when_some(details.clone(), |d, details| {
                        d.child(div().flex().flex_wrap().gap(px(8.)).children(
                            details.genres.iter().enumerate().map(|(index, g)| {
                                let app_id = details.app_id;
                                div()
                                    .id(("library-detail-genre", index))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme::cyan(0.24)))
                                    // the catalogue filters by Steam's English
                                    // genre names: the same genre in English
                                    .on_click(move |_, _, cx| {
                                        crate::ui_thread::spawn(
                                            "library-detail-genre",
                                            move || {
                                                crate::game::data::load_details(
                                                    &crate::app::db(),
                                                    app_id,
                                                    "en",
                                                )
                                                .and_then(|d| d.genres.get(index).cloned())
                                            },
                                            |genre, cx| {
                                                if let Some(genre) = genre {
                                                    open_catalogue(Some(genre), None, cx);
                                                }
                                            },
                                        );
                                    })
                                    .px(px(12.))
                                    .py(px(5.))
                                    .rounded(px(10.))
                                    .bg(theme::cyan(0.12))
                                    .border_1()
                                    .border_color(theme::cyan(0.3))
                                    .text_size(px(13.))
                                    .text_color(hex(theme::BRAND_TEAL))
                                    .child(g.clone())
                            }),
                        ))
                        .when(!details.short_description.is_empty(), |d| {
                            d.child(
                                div()
                                    .max_w(px(760.))
                                    .text_size(px(14.))
                                    .line_height(gpui::relative(1.5))
                                    .text_color(hex(theme::BODY))
                                    .child(details.short_description.clone()),
                            )
                        })
                        .when(
                            !features(&details.category_ids).is_empty(),
                            |d| {
                                d.child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(8.))
                                        .child(
                                            div()
                                                .text_size(px(13.))
                                                .text_color(hex(theme::SUBTLE))
                                                .child(t("Features", "Fonctionnalités")),
                                        )
                                        .child(div().flex().flex_wrap().gap(px(8.)).children(
                                            features(&details.category_ids).into_iter().map(
                                                |(id, f)| {
                                                    let tag = feature_tag(id);
                                                    div()
                                                        .id(("library-detail-feature", id as usize))
                                                        .when_some(tag, |d, tag| {
                                                            d.cursor_pointer()
                                                                .hover(|s| {
                                                                    s.border_color(theme::cyan(0.6))
                                                                })
                                                                .on_click(move |_, _, cx| {
                                                                    open_catalogue(
                                                                        None,
                                                                        Some(tag),
                                                                        cx,
                                                                    )
                                                                })
                                                        })
                                                        .px(px(12.))
                                                        .py(px(5.))
                                                        .rounded(px(10.))
                                                        .bg(white(0.06))
                                                        .border_1()
                                                        .border_color(white(0.12))
                                                        .text_size(px(13.))
                                                        .text_color(hex(theme::MUTED))
                                                        .when(tag.is_some(), |d| d.underline())
                                                        .child(f)
                                                },
                                            ),
                                        )),
                                )
                            },
                        )
                    })
                    .child(
                        div()
                            .max_w(px(620.))
                            .flex()
                            .flex_col()
                            .child(Self::info_row(t("Platform", "Plateforme"), platform))
                            .child(Self::info_row(t("Source", "Source"), source))
                            .child(Self::info_row(
                                t("Status", "Statut"),
                                if installed {
                                    t("Installed", "Installé")
                                } else {
                                    t("Not installed", "Non installé")
                                }
                                .to_string(),
                            ))
                            .child(Self::info_row(
                                t("Added", "Ajouté le"),
                                date(&game, "addedToLibraryAt"),
                            ))
                            .when_some(details, |d, details| {
                                d.when(!details.developers.is_empty(), |d| {
                                    d.child(Self::info_row(
                                        t("Developer", "Développeur"),
                                        details.developers.join(", "),
                                    ))
                                })
                                .when(!details.publishers.is_empty(), |d| {
                                    d.child(Self::info_row(
                                        t("Publisher", "Éditeur"),
                                        details.publishers.join(", "),
                                    ))
                                })
                                .when(
                                    !details.release_date.is_empty(),
                                    |d| {
                                        d.child(Self::info_row(
                                            t("Release date", "Date de sortie"),
                                            details.release_date.clone(),
                                        ))
                                    },
                                )
                            }),
                    ),
            )
    }
}

impl Render for LibraryDetail {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.drawn_at.set(std::time::Instant::now());
        for mut old in self.retired.drain(..) {
            old.release(window);
        }
        if let Some(player) = self.player.as_mut() {
            player.tick();
            player.drop_retired(window);
            if player.playing || player.waiting {
                window.request_animation_frame();
            }
        }
        let sheet = match self.selected_game() {
            Some(game) => Some(self.sheet(game, cx).into_any_element()),
            None => None,
        };
        let list = self.list(cx).into_any_element();
        div()
            .size_full()
            .flex()
            .gap(px(24.))
            .child(list)
            .children(sheet)
    }
}
