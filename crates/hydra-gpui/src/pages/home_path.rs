//! Dev-OS fork: Marelle's home path. The last games played as a hopscotch
//! court: one cell, two, one, two, then the sky, a game picked at random.
//! The first cell plays; the others open their game.

use std::sync::Arc;

use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, RenderImage,
    SharedString, StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient,
    prelude::*, px, svg,
};

use super::{HomeResume, Recent};
use crate::assets::icon;
use crate::components::{ButtonTheme, button};
use crate::marelle::{self, say};
use crate::theme::{self, hex, rgba8};

const HEIGHT: f32 = 360.0;
const GAP: f32 = 14.0;
/// A cell of a two-cell step: a square.
const CELL: f32 = (HEIGHT - GAP) / 2.0;
const RADIUS: f32 = 18.0;
/// Under this width the path is one, two, sky.
const FULL_WIDTH: f32 = 1060.0;

/// The plum shade under a cell's words.
fn shade(angle: f32, dark: f32) -> Div {
    div().absolute().inset_0().bg(linear_gradient(
        angle,
        linear_color_stop(rgba8(20, 12, 24, dark), 0.),
        linear_color_stop(rgba8(20, 12, 24, 0.), 0.62),
    ))
}

fn frame(image: Option<Arc<RenderImage>>) -> Div {
    div()
        .relative()
        .size_full()
        .rounded(px(RADIUS))
        .overflow_hidden()
        .bg(hex(theme::SURFACE_CARD))
        .map(|d| match image {
            Some(image) => d.child(
                div()
                    .absolute()
                    .inset_0()
                    .child(crate::components::cover::cover_rounded(image, RADIUS)),
            ),
            None => d.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(marelle::mark(56., hex(theme::SURFACE_ELEVATED))),
            ),
        })
}

impl HomeResume {
    /// The cell a game stands on: its art, its name, the citron ring.
    fn cell(&self, index: usize, game: &Recent) -> AnyElement {
        let path = game.path();
        div()
            .id(("home-cell", index))
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .rounded(px(RADIUS))
            .cursor_pointer()
            .on_click(move |_, _, cx| crate::shell::navigate(&path, cx))
            .map(crate::components::focus::keyboard_button)
            .child(
                frame(self.image(&game.cover))
                    .child(shade(0., 0.9).rounded(px(RADIUS)))
                    .child(
                        div()
                            .absolute()
                            .left(px(16.))
                            .right(px(12.))
                            .bottom(px(13.))
                            .text_size(px(15.))
                            .line_height(px(20.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(hex(marelle::INK))
                            .truncate()
                            .child(game.title.clone()),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(RADIUS))
                            .border_3()
                            .border_color(rgba8(232, 241, 91, 0.))
                            .hover(|s| s.border_color(hex(marelle::CITRON))),
                    ),
            )
            .into_any_element()
    }

    fn first_cell(&self, game: &Recent) -> AnyElement {
        let kind = game.kind;
        let art = if game.hero.is_some() && game.hero == self.empty_hero {
            self.image(&game.cover)
        } else {
            self.image(&game.hero).or_else(|| self.image(&game.cover))
        };
        let path = game.path();
        let (shop, id) = (game.shop.clone(), game.object_id.clone());
        let played = format!(
            "{} {}",
            marelle::hours(game.played_ms),
            say("played", "jouées")
        );
        div()
            .id("home-first-cell")
            .size_full()
            .rounded(px(RADIUS))
            .cursor_pointer()
            .on_click(move |_, _, cx| crate::shell::navigate(&path, cx))
            .child(
                frame(art)
                    .child(shade(0., 0.94).rounded(px(RADIUS)))
                    .child(shade(90., 0.72).rounded(px(RADIUS)))
                    .child(
                        div()
                            .absolute()
                            .left(px(24.))
                            .right(px(24.))
                            .bottom(px(24.))
                            .flex()
                            .flex_col()
                            .items_start()
                            .gap(px(14.))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.))
                                    .child(marelle::tag(
                                        kind.label(),
                                        kind.color(),
                                        hex(marelle::ON_ACCENT),
                                        13.,
                                    ))
                                    .child(marelle::tag(
                                        marelle::when_played(game.last_ms),
                                        hex(marelle::SINK),
                                        hex(marelle::INK),
                                        13.,
                                    )),
                            )
                            .child(
                                marelle::title(game.title.clone(), 42.)
                                    .max_w_full()
                                    .line_clamp(2),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(14.))
                                    .child(
                                        button("home-resume-play", ButtonTheme::Primary)
                                            .glyph("bp-play-fill", 16.)
                                            .label(say("Resume", "Reprendre"))
                                            .on_click(move |_, _, cx| {
                                                cx.stop_propagation();
                                                crate::services::games::play(&shop, &id, cx)
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .text_color(hex(marelle::INK))
                                            .child(played),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// No game played yet: the first cell asks for one.
    fn first_step(&self) -> AnyElement {
        div()
            .size_full()
            .rounded(px(RADIUS))
            .bg(hex(theme::SURFACE_CARD))
            .p(px(32.))
            .flex()
            .flex_col()
            .items_start()
            .justify_end()
            .gap(px(14.))
            .child(marelle::title(
                say("Lay your first cell", "Posez votre première case"),
                40.,
            ))
            .child(
                div()
                    .max_w(px(460.))
                    .text_size(px(15.))
                    .text_color(hex(marelle::MUTE))
                    .child(say(
                        "The games you play line up here. Pick one from a catalogue to start.",
                        "Les jeux auxquels vous jouez se rangent ici. Choisissez-en un dans un catalogue pour commencer.",
                    )),
            )
            .child(
                div()
                    .flex()
                    .gap(px(10.))
                    .child(
                        button("home-first-pc", ButtonTheme::Primary)
                            .label(say("See PC games", "Voir les jeux PC"))
                            .on_click(|_, _, cx| crate::shell::navigate("/catalogue", cx)),
                    )
                    .child(
                        button("home-first-recomps", ButtonTheme::Outline)
                            .label(say("See recomps", "Voir les recomps"))
                            .on_click(|_, _, cx| crate::shell::navigate("/recomp-catalog", cx)),
                    ),
            )
            .into_any_element()
    }

    /// The sky: a game at random.
    fn sky(&self) -> AnyElement {
        let ink = hex(marelle::ON_ACCENT);
        marelle::dome(div().id("home-sky"), CELL, RADIUS)
            .flex_none()
            .w(px(CELL))
            .h_full()
            .bg(hex(marelle::CITRON))
            .hover(|s| s.bg(hex(marelle::CITRON_LIGHT)))
            .cursor_pointer()
            .map(crate::components::focus::keyboard_button)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .child(
                svg()
                    .path(icon("bp-sparkle-fill"))
                    .size(px(34.))
                    .text_color(ink),
            )
            .child(marelle::title(say("Sky", "Ciel"), 27.).text_color(ink))
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(ink)
                    .child(SharedString::from(say("A random game", "Un jeu au hasard"))),
            )
            .on_click(|_, _, _| {
                super::super::home::next_random_game(|game, cx| {
                    if let Some((id, title)) = game {
                        crate::shell::navigate(
                            &format!(
                                "/game/steam/{id}?title={}&fromRandomizer=1",
                                crate::nav::encode(&title)
                            ),
                            cx,
                        );
                    }
                })
            })
            .into_any_element()
    }

    pub(super) fn path(&self, _cx: &mut Context<Self>) -> AnyElement {
        let column = |cells: Vec<AnyElement>| {
            div()
                .flex_none()
                .w(px(CELL))
                .h_full()
                .flex()
                .flex_col()
                .gap(px(GAP))
                .children(cells)
        };
        let wide = crate::shell::container_width() >= FULL_WIDTH;
        let games = &self.games;
        let cells = |from: usize, to: usize| -> Vec<AnyElement> {
            games
                .iter()
                .enumerate()
                .take(to)
                .skip(from)
                .map(|(i, g)| self.cell(i, g))
                .collect()
        };
        let court = div().w_full().h(px(HEIGHT)).flex().gap(px(GAP));
        let Some(first) = games.first() else {
            // nothing flashes in while the library is read
            if !self.loaded {
                return court.into_any_element();
            }
            return court
                .child(div().flex_1().min_w_0().h_full().child(self.first_step()))
                .child(self.sky())
                .into_any_element();
        };
        let (two, tall, two_more) = (cells(1, 3), cells(3, 4), cells(4, 6));
        court
            .child(
                div()
                    .flex_grow(1.6)
                    .flex_basis(px(0.))
                    .min_w(px(300.))
                    .h_full()
                    .child(self.first_cell(first)),
            )
            .when(!two.is_empty(), |d| d.child(column(two)))
            .when(wide && !tall.is_empty(), |d| {
                d.child(
                    div()
                        .flex_grow(1.)
                        .flex_basis(px(0.))
                        .min_w(px(200.))
                        .h_full()
                        .flex()
                        .flex_col()
                        .children(tall),
                )
            })
            .when(wide && !two_more.is_empty(), |d| d.child(column(two_more)))
            .child(self.sky())
            .into_any_element()
    }
}
