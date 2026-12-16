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
use crate::theme::{self, hex, white};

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

fn play_time(ms: f64) -> String {
    let minutes = (ms / 60_000.0).round() as u64;
    if minutes == 0 {
        t("Not played", "Pas joué").to_string()
    } else if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{} h {:02}", minutes / 60, minutes % 60)
    }
}

pub struct LibraryDetail {
    games: Vec<LibraryGame>,
    selected: Option<String>,
    collapsed: std::collections::HashSet<&'static str>,
    images: HashMap<String, Option<Arc<gpui::RenderImage>>>,
    hltb: HashMap<String, Option<Vec<crate::game::data::Hltb>>>,
    list_scroll: gpui::ScrollHandle,
    sheet_scroll: gpui::ScrollHandle,
}

impl LibraryDetail {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            games: Vec::new(),
            selected: None,
            collapsed: Default::default(),
            images: HashMap::new(),
            hltb: HashMap::new(),
            list_scroll: gpui::ScrollHandle::new(),
            sheet_scroll: gpui::ScrollHandle::new(),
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

    /// The selected game's art and HowLongToBeat times.
    fn request(&mut self, cx: &mut Context<Self>) {
        let Some(game) = self.selected_game() else {
            return;
        };
        let hero = game
            .str("libraryHeroImageUrl")
            .or(game.str("coverImageUrl"))
            .map(str::to_string);
        self.load_image(hero.as_deref(), 1400., cx);
        let logo = game.str("logoImageUrl").map(str::to_string);
        self.load_image(logo.as_deref(), 420., cx);
        let key = game.identity_key();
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
                            .rounded_full()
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
                let icon = self.image(game.str("iconUrl"));
                rows.push(
                    div()
                        .id(gpui::ElementId::Name(format!("detail-row-{key}").into()))
                        .h(px(34.))
                        .pl(px(30.))
                        .pr(px(12.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .rounded(px(10.))
                        .cursor_pointer()
                        .bg(if active {
                            theme::cyan(0.16)
                        } else {
                            white(0.0)
                        })
                        .hover(|s| s.bg(white(0.06)))
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.selected = Some(key.clone());
                            view.sheet_scroll.set_offset(gpui::point(px(0.), px(0.)));
                            view.request(cx);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .size(px(20.))
                                .flex_none()
                                .rounded(px(5.))
                                .overflow_hidden()
                                .bg(white(0.08))
                                .when_some(icon, |d, image| {
                                    d.child(crate::components::cover::cover_rounded(image, 5.))
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(14.))
                                .text_color(if active {
                                    hex(theme::BRAND_TEAL)
                                } else {
                                    hex(theme::MUTED)
                                })
                                .child(game.title().to_string()),
                        )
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
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .bg(hex(theme::DARK_BACKGROUND))
            .border_r_1()
            .border_color(white(0.06))
            .children(rows)
    }

    fn stat(icon: &'static str, label: &'static str, value: String) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                gpui::svg()
                    .path(crate::assets::icon(icon))
                    .size(px(18.))
                    .text_color(hex(theme::BRAND_TEAL)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(hex(theme::SUBTLE))
                            .child(label),
                    )
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(theme::MUTED))
                            .child(value),
                    ),
            )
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

    fn sheet(&self, game: LibraryGame) -> impl IntoElement {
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
            .map(|first| first.duration.clone())
            .unwrap_or_else(|| "—".to_string());
        let installed =
            game.executable_path().is_some() || hydra_core::library::is_recompilation(&game);
        let platform = if hydra_core::library::is_recompilation(&game) {
            "PC Recompilation".to_string()
        } else {
            game.str("platform").unwrap_or("PC (Windows)").to_string()
        };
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
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(520.))
                    .when_some(hero, |d, image| {
                        d.child(crate::components::cover::cover_rounded(image, 0.))
                    })
                    .child(div().absolute().inset_0().bg(linear_gradient(
                        180.,
                        linear_color_stop(theme::rgba8(18, 19, 22, 0.35), 0.),
                        linear_color_stop(hex(theme::BACKGROUND), 1.),
                    ))),
            )
            .child(
                div()
                    .relative()
                    .px(px(40.))
                    .pt(px(48.))
                    .pb(px(48.))
                    .flex()
                    .flex_col()
                    .gap(px(22.))
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap(px(24.))
                            .min_h(px(200.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(40.))
                                    .line_height(gpui::relative(1.05))
                                    .font_weight(FontWeight::EXTRA_BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .child(title.clone()),
                            )
                            .when_some(logo, |d, image| {
                                d.child(
                                    div().w(px(280.)).h(px(110.)).flex_none().child(
                                        gpui::img(image)
                                            .size_full()
                                            .object_fit(gpui::ObjectFit::Contain),
                                    ),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(10.))
                            .child(
                                crate::components::button(
                                    "library-detail-play",
                                    crate::components::ButtonTheme::Primary,
                                )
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
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(28.))
                            .p(px(18.))
                            .rounded(px(16.))
                            .bg(hex(theme::SURFACE_CARD))
                            .border_1()
                            .border_color(white(0.06))
                            .child(Self::stat(
                                "calendar",
                                t("Last played", "Dernière partie"),
                                date(&game, "lastTimePlayed"),
                            ))
                            .child(Self::stat(
                                "clock-16",
                                t("Time played", "Temps joué"),
                                play_time(game.displayed_play_time()),
                            ))
                            .child(Self::stat("trophy-13", "HowLongToBeat", hltb)),
                    )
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
                            )),
                    ),
            )
    }
}

impl Render for LibraryDetail {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sheet = self.selected_game().map(|g| self.sheet(g));
        div()
            .size_full()
            .flex()
            .child(self.list(cx))
            .children(sheet)
    }
}
