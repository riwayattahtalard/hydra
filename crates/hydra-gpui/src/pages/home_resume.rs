//! Dev-OS fork: the home page's "Continue" section (RecompLauncher look):
//! the last game played in large, over its art, with Play, then the next
//! recently played games.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    BoxShadow, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, linear_color_stop, linear_gradient,
    prelude::*, px,
};
use hydra_db::keys;
use serde_json::Value;

use crate::theme::{self, hex, white};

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
    played_ms: u64,
    hero: Option<String>,
    cover: Option<String>,
}

pub struct HomeResume {
    games: Vec<Recent>,
    images: HashMap<String, Option<Arc<gpui::RenderImage>>>,
}

fn millis(value: &Value) -> Option<i64> {
    match value {
        Value::String(s) => chrono::DateTime::parse_from_rfc3339(s)
            .ok()
            .map(|d| d.timestamp_millis()),
        Value::Number(n) => n.as_i64(),
        _ => None,
    }
}

fn recent_games() -> Vec<Recent> {
    let db = crate::app::db();
    let games: Vec<(String, Value)> = db.entries(keys::GAMES).unwrap_or_default();
    let mut list: Vec<(i64, Recent)> = games
        .into_iter()
        .filter(|(_, g)| g.get("isDeleted").and_then(Value::as_bool) != Some(true))
        .filter_map(|(_, g)| {
            let last = millis(g.get("lastTimePlayed")?)?;
            let shop = g.get("shop")?.as_str()?.to_string();
            let object_id = g.get("objectId")?.as_str()?.to_string();
            let assets: Option<Value> =
                db.get_in(keys::GAME_SHOP_ASSETS, &keys::game(&shop, &object_id));
            let pick = |k: &str| {
                assets
                    .as_ref()
                    .and_then(|a| a.get(k))
                    .or_else(|| g.get(k))
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            };
            Some((
                last,
                Recent {
                    title: g
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    played_ms: g
                        .get("playTimeInMilliseconds")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                    hero: pick("libraryHeroImageUrl").or_else(|| pick("libraryImageUrl")),
                    cover: pick("coverImageUrl").or_else(|| pick("iconUrl")),
                    shop,
                    object_id,
                },
            ))
        })
        .collect();
    list.sort_by(|a, b| b.0.cmp(&a.0));
    list.into_iter().take(RECENT).map(|(_, r)| r).collect()
}

fn hours(ms: u64) -> String {
    let minutes = ms / 60_000;
    if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{:.1} h", minutes as f64 / 60.0)
    }
}

impl HomeResume {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut section = HomeResume {
            games: Vec::new(),
            images: HashMap::new(),
        };
        section.reload(cx);
        section
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        crate::ui_thread::spawn("home-resume", recent_games, move |games, cx| {
            let _ = this.update(cx, |section, cx| {
                section.games = games;
                section.request_images(cx);
                cx.notify();
            });
        });
    }

    fn request_images(&mut self, cx: &mut Context<Self>) {
        let mut wanted: Vec<(String, f32)> = Vec::new();
        for (i, g) in self.games.iter().enumerate() {
            if i == 0 {
                if let Some(url) = g.hero.clone().or_else(|| g.cover.clone()) {
                    wanted.push((url, 1200.));
                }
            } else if let Some(url) = g.cover.clone() {
                wanted.push((url, 180.));
            }
        }
        for (url, width) in wanted {
            if self.images.contains_key(&url) {
                continue;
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
                linear_color_stop(theme::rgba8(11, 18, 32, 0.96), 0.),
                linear_color_stop(theme::rgba8(11, 18, 32, 0.25), 1.),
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
                                .child(format!("{} {}", hours(game.played_ms), t("played"))),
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
    fn render(&mut self, _: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let Some(first) = self.games.first().cloned() else {
            return div();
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
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_color(hex(theme::MUTED))
                        .child(t("recent")),
                )
                .child(div().flex().gap(px(18.)).children(rest))
            })
    }
}
