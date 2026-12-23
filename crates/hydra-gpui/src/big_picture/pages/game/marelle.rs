//! Dev-OS fork: Marelle's game page in Big Picture: the art fills the first
//! screen, with what the game is, its name and its actions at the left, and
//! the player's own figures at the right.

use gpui::{
    AnyElement, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::*, px, relative,
};
use hydra_core::library::LibraryGame;

use crate::big_picture::theme;
use crate::downloads_face as face;
use crate::game::data as game_data;
use crate::marelle::{self, Kind};
use crate::theme::hex;

/// Whether the page wears Marelle's layout (a custom CSS theme keeps
/// upstream's).
pub fn on() -> bool {
    crate::custom_theme::current().is_none()
}

/// The hero fills what the bottom bar leaves.
pub fn hero_height(window: &Window) -> f32 {
    if on() {
        (f32::from(window.viewport_size().height) - theme::BOTTOM_BAR_HEIGHT).max(560.)
    } else {
        super::hero::HERO_HEIGHT
    }
}

/// The player's own figures, for the hero's card.
#[derive(Default)]
pub struct Facts {
    pub rows: Vec<(SharedString, SharedString)>,
    /// Unlocked and total achievements.
    pub achievements: Option<(usize, usize)>,
}

/// "60 Hours" or "38½ h" as "60 h".
pub fn story_hours(duration: &str) -> Option<String> {
    let number = duration.split(' ').next()?.trim();
    (!number.is_empty() && number != "--").then(|| format!("{number} h"))
}

impl Facts {
    pub fn of(
        game: Option<&LibraryGame>,
        running: bool,
        hltb: Option<&[game_data::Hltb]>,
        achievements: Option<&[hydra_core::achievements::Achievement]>,
    ) -> Self {
        let mut rows: Vec<(SharedString, SharedString)> = Vec::new();
        if let Some(game) = game {
            let played = game.displayed_play_time();
            rows.push((
                marelle::say("Playtime", "Temps de jeu").into(),
                if played > 0. {
                    marelle::hours(played).into()
                } else {
                    marelle::say("Not played yet", "Pas encore joué").into()
                },
            ));
            if let Some(status) = hydra_core::play_status::of(game) {
                rows.push((
                    marelle::say("Status", "Statut").into(),
                    crate::services::play_status::label(status).into(),
                ));
            }
            if running {
                rows.push((
                    marelle::say("Right now", "En ce moment").into(),
                    marelle::say("Running", "En cours").into(),
                ));
            } else if let Some(at) = marelle::last_played_ms(game) {
                rows.push((
                    marelle::say("Last played", "Dernière partie").into(),
                    marelle::when_played(at).into(),
                ));
            }
        }
        if let Some(story) = hltb
            .and_then(|list| list.first())
            .and_then(|first| story_hours(&first.duration))
        {
            rows.push((
                marelle::say("Main story", "Histoire principale").into(),
                story.into(),
            ));
        }
        Facts {
            rows,
            achievements: achievements
                .filter(|list| !list.is_empty())
                .map(|list| (list.iter().filter(|a| a.unlocked).count(), list.len())),
        }
    }

    fn card(rows: Vec<(SharedString, SharedString)>) -> AnyElement {
        let last = rows.len().saturating_sub(1);
        cell()
            .children(rows.into_iter().enumerate().map(|(i, (label, value))| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(18.))
                    .py(px(11.))
                    .when(i < last, |d| {
                        d.border_b_1().border_color(hex(marelle::RAISED))
                    })
                    .child(div().text_color(hex(marelle::MUTE)).child(label))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(marelle::INK))
                            .child(value),
                    )
            }))
            .into_any_element()
    }

    pub fn render(self) -> Option<AnyElement> {
        if self.rows.is_empty() && self.achievements.is_none() {
            return None;
        }
        let rows = (!self.rows.is_empty()).then(|| Self::card(self.rows));
        let achievements = self.achievements.map(|(done, total)| {
            cell()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .py(px(8.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(marelle::INK))
                        .child(marelle::say("Achievements", "Succès"))
                        .child(format!("{done} {} {total}", marelle::say("of", "sur"))),
                )
                .child(
                    div()
                        .pb(px(8.))
                        .child(face::progress(done as f32 / total.max(1) as f32, 8.)),
                )
        });
        Some(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(14.))
                .w(px(330.))
                .children(rows)
                .children(achievements)
                .into_any_element(),
        )
    }
}

fn cell() -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .px(px(22.))
        .py(px(8.))
        .rounded(px(18.))
        .bg(hex(marelle::PANEL))
        .text_size(px(16.))
        .line_height(relative(1.3))
}

/// What the game is and where it comes from.
pub fn tags(shop: &str, object_id: &str, platform: Option<&str>, gog: bool) -> AnyElement {
    let kind = Kind::of(shop, object_id);
    let from: Option<String> = match shop {
        _ if gog => Some("GOG".into()),
        "steam" => Some("Steam".into()),
        "epic" => Some("Epic Games".into()),
        "launchbox" => platform.map(str::to_string),
        _ => None,
    };
    div()
        .flex()
        .gap(px(8.))
        .child(marelle::tag(
            kind.label(),
            kind.color(),
            hex(marelle::ON_ACCENT),
            14.,
        ))
        .children(from.map(|from| marelle::tag(from, hex(marelle::SINK), hex(marelle::INK), 14.)))
        .into_any_element()
}

/// The time to finish, a bar for each way to play.
pub fn how_long(list: &[game_data::Hltb]) -> AnyElement {
    let hours = |item: &game_data::Hltb| -> f32 {
        let number = item.duration.split(' ').next().unwrap_or_default();
        let half = if number.contains('½') { 0.5 } else { 0. };
        number.replace('½', "").parse::<f32>().unwrap_or(0.) + half
    };
    let longest = list.iter().map(hours).fold(1., f32::max);
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .px(px(18.))
        .pb(px(18.))
        .children(list.iter().map(|item| {
            let name = match item.title.as_str() {
                "Main Story" => marelle::say("Story", "Histoire").to_string(),
                "Main + Extra" | "Main + Sides" => {
                    marelle::say("With extras", "À-côtés").to_string()
                }
                "Completionist" => marelle::say("Everything", "Tout").to_string(),
                other => other.to_string(),
            };
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .text_size(px(15.))
                .child(
                    div()
                        .w(px(92.))
                        .flex_none()
                        .text_color(hex(marelle::MUTE))
                        .child(name),
                )
                .child(
                    div()
                        .flex_1()
                        .child(face::progress(hours(item) / longest, 8.)),
                )
                .child(
                    div()
                        .flex_none()
                        .min_w(px(52.))
                        .text_right()
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(marelle::INK))
                        .child(story_hours(&item.duration).unwrap_or_else(|| "–".into())),
                )
        }))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::story_hours;

    #[test]
    fn story_hours_reads_the_number() {
        assert_eq!(story_hours("60 Hours").as_deref(), Some("60 h"));
        assert_eq!(story_hours("38½ Hours").as_deref(), Some("38½ h"));
        assert_eq!(story_hours("--"), None);
        assert_eq!(story_hours(""), None);
    }
}
