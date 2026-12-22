//! Dev-OS fork: Marelle's figures of a player: four tiles in a row (hours,
//! achievements, games, points), then the favorite game.

use gpui::{
    AnyElement, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px,
};

use crate::marelle::{self, say};
use crate::theme::hex;

pub fn on() -> bool {
    crate::custom_theme::current().is_none()
}

/// The figures as the page counted them.
pub struct Figures {
    pub hours: String,
    pub achievements: String,
    pub games: String,
    pub points: String,
}

fn tile(value: String, line: &'static str) -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .px(px(20.))
        .py(px(16.))
        .rounded(px(18.))
        .bg(hex(marelle::PANEL))
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(marelle::title(value, 34.).truncate())
        .child(
            div()
                .text_size(px(16.))
                .line_height(px(23.))
                .text_color(hex(marelle::MUTE))
                .truncate()
                .child(line),
        )
        .into_any_element()
}

/// The tiles, then the favorite game: `(picture, title, play time)`.
pub fn section(
    figures: Figures,
    favorite: Option<(Option<AnyElement>, SharedString, SharedString)>,
) -> AnyElement {
    div()
        .px(px(64.))
        .flex()
        .flex_col()
        .gap(px(18.))
        .child(
            div()
                .flex()
                .gap(px(18.))
                .child(tile(figures.hours, say("played", "de jeu")))
                .child(tile(
                    figures.achievements,
                    say("achievements unlocked", "succès débloqués"),
                ))
                .child(tile(figures.games, say("games", "jeux")))
                .child(tile(figures.points, say("points earned", "points gagnés"))),
        )
        .children(favorite.map(|(picture, title, played)| {
            div()
                .p(px(12.))
                .rounded(px(18.))
                .bg(hex(marelle::PANEL))
                .flex()
                .items_center()
                .gap(px(18.))
                .child(
                    div()
                        .flex_none()
                        .size(px(76.))
                        .rounded(px(12.))
                        .overflow_hidden()
                        .bg(hex(marelle::RAISED))
                        .flex()
                        .items_center()
                        .justify_center()
                        .children(picture),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(15.))
                                .line_height(px(21.))
                                .text_color(hex(marelle::MUTE))
                                .child(say("Favorite game", "Jeu préféré")),
                        )
                        .child(
                            div()
                                .text_size(px(19.))
                                .line_height(px(27.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(hex(marelle::INK))
                                .truncate()
                                .child(title),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .pr(px(10.))
                        .text_size(px(17.))
                        .line_height(px(24.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(marelle::INK))
                        .child(played),
                )
        }))
        .into_any_element()
}
