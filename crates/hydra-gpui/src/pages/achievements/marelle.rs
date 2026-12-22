//! Dev-OS fork: the achievements page as Marelle draws it: the game's art
//! in a rounded panel with how many are done, the choices in a row, and the
//! list in one panel. A custom CSS theme gets upstream's banner.

use std::sync::Arc;

use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    RenderImage, SharedString, StatefulInteractiveElement, Styled, div, linear_color_stop,
    linear_gradient, prelude::*, px, svg,
};

use super::AchievementsPage;
use crate::app::tr;
use crate::assets::icon;
use crate::components::cover::cover_rounded;
use crate::components::{ButtonTheme, button};
use crate::marelle::{self, say};
use crate::nav::NavEvent;
use crate::pages::home::marelle_view::chip;
use crate::theme::{hex, rgba8};

pub(super) const SIDE: f32 = 28.;
const TOP: f32 = 16.;
const PANEL: f32 = 220.;
const CARD: f32 = 104.;
const RADIUS: f32 = 22.;

pub(super) fn on() -> bool {
    crate::custom_theme::current().is_none()
}

/// One player's progress.
pub(super) struct Player {
    pub avatar: Option<Arc<RenderImage>>,
    pub name: SharedString,
    pub done: i64,
    pub all: i64,
}

impl Player {
    fn part(&self) -> f32 {
        if self.all > 0 {
            (self.done as f32 / self.all as f32).min(1.)
        } else {
            0.
        }
    }
}

/// "de Portal", "d’Ashen Vale".
fn of_game(title: &str) -> String {
    let vowel = title
        .chars()
        .next()
        .is_some_and(|c| "aeiouyàâéèêëîïôöùûüœh".contains(c.to_lowercase().next().unwrap_or(c)));
    if vowel {
        format!("d’{title}")
    } else {
        format!("de {title}")
    }
}

fn bar(part: f32) -> Div {
    div()
        .w_full()
        .h(px(8.))
        .rounded(px(4.))
        .overflow_hidden()
        .bg(rgba8(253, 245, 255, 0.2))
        .child(
            div()
                .h_full()
                .w(gpui::relative(part))
                .rounded(px(4.))
                .bg(hex(marelle::CITRON)),
        )
}

/// How tall [`AchievementsPage::marelle_banner`] is.
pub(super) fn banner_height(comparing: bool) -> f32 {
    TOP + PANEL + if comparing { 16. + CARD } else { 0. }
}

impl AchievementsPage {
    /// The game's art with the progress; comparing, both players' cards
    /// under it.
    pub(super) fn marelle_banner(
        &self,
        players: Vec<Player>,
        subscriber: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let comparing = players.len() > 1;
        let one = players.first().filter(|_| !comparing);
        let title = match (&self.user_id, one) {
            // another player's page
            (Some(_), Some(player)) if marelle::french() => {
                format!("Succès {} sur {}", of_game(&player.name), self.title)
            }
            (Some(_), Some(player)) => format!("{}’s achievements in {}", player.name, self.title),
            _ if marelle::french() => format!("Succès {}", of_game(&self.title)),
            _ => format!("{} achievements", self.title),
        };
        let path = format!(
            "/game/{}/{}?title={}",
            self.shop,
            self.object_id,
            crate::nav::encode(&self.title)
        );
        let art = div()
            .relative()
            .h(px(PANEL))
            .w_full()
            .rounded(px(RADIUS))
            .overflow_hidden()
            .bg(hex(marelle::PANEL))
            .children(self.hero.clone().map(|image| {
                div()
                    .absolute()
                    .inset_0()
                    .child(cover_rounded(image, RADIUS))
            }))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(RADIUS))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(rgba8(21, 12, 26, 0.1), 0.1),
                        linear_color_stop(rgba8(21, 12, 26, 0.92), 1.),
                    )),
            )
            .child(
                div()
                    .absolute()
                    .left(px(30.))
                    .right(px(30.))
                    .bottom(px(28.))
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(12.))
                    .child(
                        div()
                            .id("achievements-title")
                            .max_w_full()
                            .cursor_pointer()
                            .map(crate::components::focus::keyboard_button)
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(NavEvent::Navigate(path.clone()))
                            }))
                            .child(marelle::title(title, 34.).truncate()),
                    )
                    .children(one.map(|player| {
                        div()
                            .w(px(420.))
                            .max_w_full()
                            .flex()
                            .flex_col()
                            .gap(px(10.))
                            .child(bar(player.part()))
                            .child(
                                div()
                                    .text_size(px(15.))
                                    .line_height(px(20.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(hex(marelle::INK))
                                    .child(if marelle::french() {
                                        format!("{} sur {} débloqués", player.done, player.all)
                                    } else {
                                        format!("{} of {} unlocked", player.done, player.all)
                                    }),
                            )
                    })),
            )
            .when(self.user_id.is_some(), |d| {
                d.child(
                    div().absolute().right(px(24.)).top(px(24.)).child(
                        button("compare-toggle", ButtonTheme::Outline)
                            .glyph(if self.comparing { "x-16" } else { "people" }, 16.)
                            .label(tr(if self.comparing {
                                "achievement.stop_comparing"
                            } else {
                                "achievement.compare_with_me"
                            }))
                            .on_click(cx.listener(move |page, _, _, cx| {
                                page.toggle_compare(subscriber, cx)
                            })),
                    ),
                )
            });
        div()
            .h(px(banner_height(comparing)))
            .w_full()
            .px(px(SIDE))
            .pt(px(TOP))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(art)
            .when(comparing, |d| {
                d.child(
                    div()
                        .flex()
                        .gap(px(16.))
                        .children(players.into_iter().map(card)),
                )
            })
    }

    /// All, unlocked, locked, each with how many.
    pub(super) fn status_chips(
        &self,
        counts: (usize, usize, usize),
        cx: &mut Context<Self>,
    ) -> Div {
        use super::Status;
        div().flex().flex_none().gap(px(8.)).children(
            [
                ("all", say("All", "Tous"), Status::All, counts.0),
                (
                    "unlocked",
                    say("Unlocked", "Débloqués"),
                    Status::Unlocked,
                    counts.1,
                ),
                (
                    "locked",
                    say("Locked", "À débloquer"),
                    Status::Locked,
                    counts.2,
                ),
            ]
            .map(|(id, label, status, count)| {
                chip(
                    SharedString::from(format!("achievements-{id}")),
                    format!("{label} ({count})").into(),
                    self.status == status,
                )
                .on_click(cx.listener(move |page, _, _, cx| {
                    page.status = Status::parse(id);
                    cx.notify();
                }))
            }),
        )
    }
}

fn card(player: Player) -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .h(px(CARD))
        .px(px(22.))
        .rounded(px(18.))
        .bg(hex(marelle::PANEL))
        .flex()
        .items_center()
        .gap(px(16.))
        .child(
            div()
                .size(px(64.))
                .flex_none()
                .rounded(px(18.))
                .overflow_hidden()
                .bg(hex(marelle::RAISED))
                .flex()
                .items_center()
                .justify_center()
                .map(|d| match player.avatar.clone() {
                    Some(image) => d.child(cover_rounded(image, 18.)),
                    None => d.child(
                        svg()
                            .path(icon("person"))
                            .size(px(24.))
                            .text_color(hex(marelle::INK)),
                    ),
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .gap(px(12.))
                        .text_size(px(16.))
                        .line_height(px(22.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(marelle::INK))
                        .child(div().min_w_0().truncate().child(player.name.clone()))
                        .child(div().flex_none().child(format!(
                            "{} {} {}",
                            player.done,
                            say("of", "sur"),
                            player.all
                        ))),
                )
                .child(bar(player.part())),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    #[test]
    fn french_elides_before_a_vowel() {
        assert_eq!(super::of_game("Ashen Vale"), "d’Ashen Vale");
        assert_eq!(super::of_game("ELDEN RING"), "d’ELDEN RING");
        assert_eq!(super::of_game("Portal"), "de Portal");
    }
}
