//! Dev-OS fork: the home page's last played games: Marelle's hopscotch path
//! (home_path.rs), or a "Continue" banner and a row while a custom theme is
//! on.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{
    BoxShadow, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, linear_color_stop, linear_gradient,
    prelude::*, px,
};
use image::imageops::FilterType;

use crate::theme::{self, hex, white};

#[path = "home_path.rs"]
mod path;

const RECENT: usize = 6;

fn t(key: &str) -> &'static str {
    let fr = crate::app::i18n().language().starts_with("fr");
    let (en, fr_text) = match key {
        "continue" => ("CONTINUE", "REPRENDRE"),
        "play" => ("Play", "Jouer"),
        "details" => ("Details", "Détails"),
        "played" => ("played", "jouées"),
        "recent" => ("Recently played", "Joués récemment"),
        _ => ("", ""),
    };
    if fr { fr_text } else { en }
}

#[derive(Clone)]
struct Recent {
    shop: String,
    object_id: String,
    title: String,
    kind: crate::marelle::Kind,
    /// When it was last played, unix ms.
    last_ms: i64,
    played_ms: f64,
    hero: Option<String>,
    cover: Option<String>,
}

impl Recent {
    fn path(&self) -> String {
        format!(
            "/game/{}/{}?title={}",
            self.shop,
            self.object_id,
            crate::nav::encode(&self.title)
        )
    }
}

pub struct HomeResume {
    games: Vec<Recent>,
    /// The library was read once.
    loaded: bool,
    images: HashMap<String, Option<Arc<gpui::RenderImage>>>,
    /// The first game's wide art has nothing in its middle, which is all the
    /// path's cell shows of it: its cover stands there instead.
    empty_hero: Option<String>,
}

fn recent_games() -> Vec<Recent> {
    let library = hydra_core::library::load_library(
        &crate::app::db(),
        hydra_core::library::Collection::All,
        hydra_core::library_sync::auth_context(&crate::app::db()).as_ref(),
    )
    .unwrap_or_default();
    crate::marelle::recent_games(&library, RECENT)
        .into_iter()
        .map(|group| {
            let game = &group.game;
            Recent {
                shop: game.shop().to_string(),
                object_id: game.object_id().to_string(),
                title: game.title().to_string(),
                kind: crate::marelle::kind_of(game),
                last_ms: crate::marelle::last_played_ms(game).unwrap_or(0),
                played_ms: game.displayed_play_time(),
                hero: crate::marelle::wide_url(game),
                cover: crate::marelle::portrait_url(game),
            }
        })
        .collect()
}

impl HomeResume {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut section = HomeResume {
            games: Vec::new(),
            loaded: false,
            images: HashMap::new(),
            empty_hero: None,
        };
        section.reload(cx);
        section
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        crate::ui_thread::spawn("home-resume", recent_games, move |games, cx| {
            let _ = this.update(cx, |section, cx| {
                section.games = games;
                section.loaded = true;
                section.request_images(cx);
                cx.notify();
            });
        });
    }

    fn request_images(&mut self, cx: &mut Context<Self>) {
        let first = self.games.first().and_then(|g| {
            let art = g.hero.clone().or_else(|| g.cover.clone())?;
            Some((art, g.cover.clone()))
        });
        if let Some((art, cover)) = first {
            self.request_hero(art, cover, cx);
        }
        let mut wanted: Vec<(String, f32)> = Vec::new();
        for g in self.games.iter().skip(1) {
            if let Some(url) = g.cover.clone() {
                wanted.push((url, 420.));
            }
        }
        for (url, width) in wanted {
            self.request_image(url, width, cx);
        }
    }

    fn request_image(&mut self, url: String, width: f32, cx: &mut Context<Self>) {
        if self.images.contains_key(&url) {
            return;
        }
        self.images.insert(url.clone(), None);
        let this = cx.entity().downgrade();
        let key = url.clone();
        let device_w = (width * crate::app::scale()).ceil() as u32;
        crate::images::load_max_width(url, device_w, move |image, cx| {
            let _ = this.update(cx, |section, cx| {
                section.images.insert(key, Some(image));
                cx.notify();
            });
        });
    }

    /// The first game's wide art, and its cover when that art's middle is empty.
    fn request_hero(&mut self, url: String, cover: Option<String>, cx: &mut Context<Self>) {
        if self.images.contains_key(&url) {
            return;
        }
        self.images.insert(url.clone(), None);
        let this = cx.entity().downgrade();
        let device_w = (1200. * crate::app::scale()).ceil() as u32;
        let empty = Arc::new(AtomicBool::new(false));
        let found = empty.clone();
        crate::images::load_processed(
            url.clone(),
            move |img| {
                let img = if img.width() > device_w.max(1) {
                    img.resize(device_w.max(1), u32::MAX, FilterType::CatmullRom)
                } else {
                    img
                };
                let img = img.to_rgba8();
                found.store(crate::empty_art::empty_middle(&img), Ordering::Relaxed);
                img
            },
            move |image, cx| {
                let _ = this.update(cx, |section, cx| {
                    section.images.insert(url.clone(), Some(image));
                    if empty.load(Ordering::Relaxed)
                        && let Some(cover) = cover.filter(|cover| *cover != url)
                    {
                        section.empty_hero = Some(url);
                        section.request_image(cover, 600., cx);
                    }
                    cx.notify();
                });
            },
        );
    }

    fn image(&self, url: &Option<String>) -> Option<Arc<gpui::RenderImage>> {
        url.as_ref()
            .and_then(|u| self.images.get(u).cloned().flatten())
    }

    fn featured(&self, game: &Recent) -> impl IntoElement {
        let art = self.image(&game.hero.clone().or_else(|| game.cover.clone()));
        let (shop, id) = (game.shop.clone(), game.object_id.clone());
        let (shop2, id2, title) = (
            game.shop.clone(),
            game.object_id.clone(),
            crate::nav::encode(&game.title),
        );
        div()
            .relative()
            .w_full()
            .h(px(260.))
            .rounded(px(24.))
            .overflow_hidden()
            .border_1()
            .border_color(white(0.1))
            .bg(hex(theme::SURFACE_ELEVATED))
            .shadow(vec![
                BoxShadow::new(px(0.), px(18.), theme::navy_shadow(0.55)).blur_radius(px(40.)),
            ])
            .when_some(art, |d, image| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(crate::components::cover::cover_rounded(image, 0.)),
                )
            })
            .child(div().absolute().inset_0().bg(linear_gradient(
                90.,
                linear_color_stop(theme::rgba8(18, 19, 22, 0.96), 0.),
                linear_color_stop(theme::rgba8(18, 19, 22, 0.25), 1.),
            )))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .p(px(32.))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(theme::BRAND_TEAL))
                            .child(t("continue")),
                    )
                    .child(
                        div()
                            .max_w(px(640.))
                            .text_size(px(44.))
                            .font_family(crate::marelle::title_font())
                            .line_height(gpui::relative(1.05))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .text_color(hex(theme::MUTED))
                            .child(game.title.clone()),
                    )
                    .child(
                        div().flex().gap(px(8.)).child(
                            div()
                                .px(px(12.))
                                .py(px(6.))
                                .rounded_full()
                                .bg(white(0.1))
                                .text_size(px(13.))
                                .text_color(hex(theme::MUTED))
                                .child(format!(
                                    "{} {}",
                                    crate::marelle::hours(game.played_ms),
                                    t("played")
                                )),
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(10.))
                            .mt(px(6.))
                            .child(
                                crate::components::button(
                                    "home-resume-play",
                                    crate::components::ButtonTheme::Primary,
                                )
                                .label(t("play"))
                                .on_click(move |_, _, cx| {
                                    crate::services::games::play(&shop, &id, cx)
                                }),
                            )
                            .child(
                                crate::components::button(
                                    "home-resume-details",
                                    crate::components::ButtonTheme::Outline,
                                )
                                .label(t("details"))
                                .on_click(move |_, _, cx| {
                                    crate::shell::navigate(
                                        &format!("/game/{shop2}/{id2}?title={title}"),
                                        cx,
                                    )
                                }),
                            ),
                    ),
            )
    }

    fn tile(&self, game: &Recent, index: usize) -> impl IntoElement {
        let cover = self.image(&game.cover);
        let path = format!(
            "/game/{}/{}?title={}",
            game.shop,
            game.object_id,
            crate::nav::encode(&game.title)
        );
        div()
            .id(("home-resume-tile", index))
            .w(px(132.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(8.))
            .cursor_pointer()
            .on_click(move |_, _, cx| crate::shell::navigate(&path, cx))
            .child(
                div()
                    .w_full()
                    .h(px(176.))
                    .rounded(px(18.))
                    .overflow_hidden()
                    .border_1()
                    .border_color(white(0.08))
                    .bg(hex(theme::SURFACE_ELEVATED))
                    .hover(|s| s.border_color(white(0.9)))
                    .when_some(cover, |d, image| {
                        d.child(crate::components::cover::cover_rounded(image, 0.))
                    }),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hex(theme::MUTED))
                    .truncate()
                    .child(game.title.clone()),
            )
    }
}

impl Render for HomeResume {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if crate::sidebar::rail::on() {
            return self.path(cx);
        }
        let Some(first) = self.games.first().cloned() else {
            return div().into_any_element();
        };
        let rest: Vec<_> = self
            .games
            .iter()
            .enumerate()
            .skip(1)
            .map(|(i, g)| self.tile(g, i).into_any_element())
            .collect();
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(18.))
            .mb(px(28.))
            .child(self.featured(&first))
            .when(!rest.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(px(20.))
                        .font_family(crate::marelle::title_font())
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(hex(theme::MUTED))
                        .child(t("recent")),
                )
                .child(div().flex().gap(px(18.)).children(rest))
            })
            .into_any_element()
    }
}
