//! Dev-OS fork: Marelle's rows under the path: seven covers a row with their
//! two lines, or four wide pictures.

use std::rc::Rc;

use gpui::{IntoElement, Window};

use super::data::HomeGame;
use super::{CardVariant, art, cover_art_at};
use crate::big_picture::components::catalogue_tile::cover;
use crate::big_picture::components::focus_carousel::{CarouselOptions, RING_SPACE};
use crate::marelle::{self, say};

/// The room the carousel leaves between two slides.
const SLIDE_GAP: f32 = 16.;

pub fn on() -> bool {
    crate::custom_theme::current().is_none()
}

/// A card's width, a whole number of them filling the row.
pub fn card_width(variant: CardVariant, width: f32) -> f32 {
    let (wanted, most) = match variant {
        CardVariant::Vertical => (140., 9.),
        CardVariant::Horizontal => (250., 5.),
    };
    let taken = 2. * RING_SPACE + SLIDE_GAP;
    let count = ((width + SLIDE_GAP + 8.) / (wanted + taken))
        .floor()
        .clamp(1., most);
    ((width + SLIDE_GAP) / count - taken).floor()
}

fn line_of(game: &HomeGame) -> String {
    if let Some(genre) = game.genres.first() {
        return genre.clone();
    }
    match game.download_sources.len() {
        0 => "PC".into(),
        1 => "1 source".into(),
        n => format!("{n} sources"),
    }
}

/// The row's cards: the covers the catalogues share.
pub fn options(
    variant: CardVariant,
    width: f32,
    games: impl Iterator<Item = (String, HomeGame)>,
) -> CarouselOptions {
    let height = match variant {
        CardVariant::Vertical => width * 4. / 3.,
        CardVariant::Horizontal => width * 9. / 16.,
    }
    .round();
    struct Card {
        id: String,
        title: String,
        line: String,
        /// The pictures to try, in order.
        urls: Vec<String>,
    }
    let cards: Vec<Card> = games
        .map(|(id, game)| {
            use hydra_bp_data::helpers::image;
            let urls = match variant {
                CardVariant::Vertical => [
                    marelle::steam_cover(&game.shop, &game.object_id),
                    image::game_cover_image_source(&game.obj),
                ],
                CardVariant::Horizontal => [
                    image::game_landscape_image_source(&game.obj),
                    image::game_cover_image_source(&game.obj),
                ],
            };
            Card {
                id,
                title: game.title.clone(),
                line: line_of(&game),
                urls: urls
                    .into_iter()
                    .flatten()
                    .filter(|url| !url.is_empty())
                    .collect(),
            }
        })
        .collect();
    CarouselOptions {
        card: Some(Rc::new(move |index, _, _, window: &mut Window| {
            let card = &cards[index];
            let mut image = None;
            for url in &card.urls {
                match cover_art_at(url, width, height, window, None) {
                    art::Art::Ready { image: found, .. } => image = Some(found),
                    art::Art::Failed => continue,
                    art::Art::Loading => {}
                }
                break;
            }
            cover(
                &card.id,
                (width, height),
                image,
                None,
                card.title.clone(),
                card.line.clone(),
            )
            .into_any_element()
        })),
        ..Default::default()
    }
}

/// The hard games' title.
pub fn challenge_title() -> &'static str {
    say("Games to finish", "Jeux à terminer")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_fill_the_row() {
        for (variant, width, count) in [
            (CardVariant::Vertical, 1152., 7.),
            (CardVariant::Horizontal, 1152., 4.),
        ] {
            let card = card_width(variant, width);
            let used = count * (card + 2. * RING_SPACE) + (count - 1.) * SLIDE_GAP;
            assert!(used <= width && width - used < count, "{card} {used}");
        }
    }
}
