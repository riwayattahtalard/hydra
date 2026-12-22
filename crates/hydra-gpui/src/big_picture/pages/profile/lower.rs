//! Dev-OS fork: Marelle's lower half of the profile: the games played last
//! in rounded rows, the library in small covers, the recent achievements in
//! panels and the friends in tiles, four a row.

use std::rc::Rc;

use gpui::{
    AnyElement, FontWeight, ImageSource, InteractiveElement, IntoElement, ParentElement,
    SharedString, Styled, Window, div, prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::library::Presentation;
use serde_json::Value;

use super::super::library::art::{self, Made};
use super::super::library::cards::vertical_sources;
use super::super::library::shelf::under_cover;
use super::sections::{Activity, FRIENDS_VIEW_ALL_ID, friend_item_id, target};
use crate::big_picture::components::catalogue_tile::cover;
use crate::big_picture::components::exact;
use crate::big_picture::components::filter_panel::ring;
use crate::big_picture::components::focus_carousel::CarouselOptions;
use crate::big_picture::components::vertical_game_card::cover_art;
use crate::big_picture::nav::{self, Handler, elements::FocusItem};
use crate::big_picture::theme;
use crate::marelle;
use crate::theme::hex;

pub use super::figures::on;

/// The panels' corners.
const RADIUS: f32 = 18.;
const GAP: f32 = 14.;
/// The friends in a row.
const COLUMNS: usize = 4;

/// A box's corners, upstream's or Marelle's.
pub fn corner() -> f32 {
    if on() { RADIUS } else { theme::spacing(2.) }
}

/// How many friends to ask for first: two full lines of tiles.
pub fn first_friends(upstream: usize) -> usize {
    if on() { 8 } else { upstream }
}

/// A message's box: a plain panel instead of the outlined one.
pub fn boxed(d: gpui::Div) -> gpui::Div {
    d.when(on(), |d| {
        d.rounded(px(RADIUS)).border_0().bg(hex(marelle::PANEL))
    })
}

/// The ground of an achievement group's lines: the panel's own.
pub fn line_ground() -> gpui::Rgba {
    if on() {
        theme::rgba8(0, 0, 0, 0.)
    } else {
        theme::secondary()
    }
}

/// One line of text, cut where the room ends.
fn line(text: impl Into<SharedString>, size: f32, color: gpui::Rgba) -> gpui::Div {
    div()
        .min_w_0()
        .text_size(px(size))
        .line_height(px((size * 1.4).round()))
        .text_color(color)
        .truncate()
        .child(text.into())
}

/// One game played lately: its wide picture, its name, when, how long.
pub fn activity_item(
    game: &Activity,
    id: &str,
    up: Option<&str>,
    down: Option<&str>,
    window: &mut Window,
) -> AnyElement {
    const WIDTH: f32 = 148.;
    const HEIGHT: f32 = 76.;
    let scale = window.scale_factor();
    let picture = game
        .image
        .as_deref()
        .map(|url| cover_art(url, WIDTH, HEIGHT, scale))
        .and_then(|art| art.image());
    let details = hydra_bp_data::helpers::game::game_details_path(
        &game.shop,
        &game.object_id,
        Some(&game.title),
    );
    let open = Handler::new(move |_, cx| {
        crate::big_picture::navigate(&details, cx);
    });
    let body = div()
        .id(SharedString::from(id.to_string()))
        .relative()
        .w_full()
        .min_w_0()
        .p(px(12.))
        .pr(px(22.))
        .rounded(px(RADIUS))
        .bg(hex(marelle::PANEL))
        .flex()
        .items_center()
        .gap(px(18.))
        .when(nav::pointer_events(), |d| {
            d.cursor_pointer().hover(|s| s.bg(hex(marelle::RAISED)))
        })
        .child(
            div()
                .flex_none()
                .w(px(WIDTH))
                .h(px(HEIGHT))
                .rounded(px(12.))
                .bg(hex(marelle::RAISED))
                .children(picture.map(|image| crate::components::cover::cover_rounded(image, 12.))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    line(game.title.clone(), 19., theme::text()).font_weight(FontWeight::SEMIBOLD),
                )
                .child(line(game.last_played.clone(), 15., theme::text_secondary())),
        )
        .child(line(game.playtime.clone(), 16., theme::text()).flex_none())
        .when(nav::is_focus_visible(id), |d| d.child(ring(RADIUS)));
    FocusItem::new(id.to_string())
        .label(game.title.clone())
        .navigation_overrides(
            FocusOverrides::new()
                .with(FocusDirection::Up, target(up))
                .with(FocusDirection::Down, target(down)),
        )
        .primary(open.clone())
        .on_click(open)
        .wrap(body)
        .into_any_element()
}

/// The library's cards: the covers of the library page.
pub fn library_options(
    rows: Rc<Vec<Presentation>>,
    ids: Vec<String>,
    width: f32,
    count: SharedString,
) -> CarouselOptions {
    let height = (width * 4. / 3.).round();
    CarouselOptions {
        header_meta: Some(count),
        card: Some(Rc::new(move |index, _, _, window: &mut Window| {
            let row = &rows[index];
            let scale = window.scale_factor();
            // the first picture that loads
            let mut image = None;
            for source in vertical_sources(&row.game) {
                let art = cover_art(&source, width, height, scale);
                if !art.is_failed() {
                    image = art.image();
                    break;
                }
            }
            cover(
                &ids[index],
                (width, height),
                image,
                None,
                row.game.title().to_string(),
                under_cover(row),
            )
            .into_any_element()
        })),
        // the cover, 8, the name's 20 and the line's 18
        virtual_card_height: Some(height + 46.),
        ..Default::default()
    }
}

/// Where the arrows lead from the friend at `index` of `count`: a grid, with
/// what stands above and below it.
fn neighbors(index: usize, count: usize) -> [Option<usize>; 4] {
    let column = index % COLUMNS;
    let last_row = (count - 1) / COLUMNS;
    let below = (index / COLUMNS < last_row).then(|| (index + COLUMNS).min(count - 1));
    [
        index.checked_sub(COLUMNS),
        below,
        (column > 0).then(|| index - 1),
        (column + 1 < COLUMNS && index + 1 < count).then_some(index + 1),
    ]
}

/// The friends: a face in the dome, a name and what they play.
pub fn friends(
    friends: &[Value],
    up: Option<&str>,
    view_all: bool,
    width: f32,
    scale: f32,
) -> AnyElement {
    let text = |v: &Value, key: &str| {
        v.get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let friends: Vec<(String, &Value)> = friends
        .iter()
        .filter_map(|friend| Some((text(friend, "id")?, friend)))
        .collect();
    let count = friends.len();
    let tile_w = ((width - GAP * (COLUMNS - 1) as f32) / COLUMNS as f32).floor();
    let ids: Vec<String> = friends.iter().map(|(id, _)| friend_item_id(id)).collect();
    let item = |index: usize| FocusOverrideTarget::item(ids[index].clone());
    let tiles = friends
        .iter()
        .enumerate()
        .map(|(index, (user_id, friend))| {
            let id = ids[index].clone();
            let [above, below, left, right] = neighbors(index, count);
            let mut overrides = FocusOverrides::new()
                .with(FocusDirection::Up, above.map_or_else(|| target(up), &item))
                .with(
                    FocusDirection::Down,
                    match below {
                        Some(below) => item(below),
                        None if view_all => FocusOverrideTarget::item(FRIENDS_VIEW_ALL_ID),
                        None => FocusOverrideTarget::Block,
                    },
                )
                .with(
                    FocusDirection::Right,
                    right.map_or(FocusOverrideTarget::Block, &item),
                );
            if let Some(left) = left {
                overrides.set(FocusDirection::Left, Some(item(left)));
            }
            let name = text(friend, "displayName").unwrap_or_default();
            let game = friend.get("currentGame").filter(|g| g.is_object());
            const FACE: f32 = 56.;
            let device = (FACE * scale).round() as u32;
            let face = text(friend, "profileImageUrl").and_then(|url| {
                art::picture(
                    &format!("bp-friend-face:{device}:{url}"),
                    &url,
                    move |image| Made::from(art::cover_fill(&image, device, device)),
                )
                .image()
            });
            let path = format!("/profile/{user_id}");
            let open = Handler::new(move |_, cx| {
                crate::big_picture::navigate(&path, cx);
            });
            let body = div()
                .id(SharedString::from(id.clone()))
                .relative()
                .w(px(tile_w))
                .h(px(84.))
                .p(px(14.))
                .rounded(px(RADIUS))
                .bg(hex(marelle::PANEL))
                .flex()
                .items_center()
                .gap(px(14.))
                .when(nav::pointer_events(), |d| {
                    d.cursor_pointer().hover(|s| s.bg(hex(marelle::RAISED)))
                })
                .child(marelle::face(face.map(ImageSource::Render), FACE))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            line(name.clone(), 17., theme::text())
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .children(game.map(|game| {
                            line(
                                text(game, "title").unwrap_or_default(),
                                14.,
                                theme::text_secondary(),
                            )
                        }))
                        .children(game.map(|game| {
                            line(
                                super::sections::session_duration(
                                    game.get("sessionDurationInSeconds").and_then(Value::as_f64),
                                ),
                                13.,
                                theme::text_secondary(),
                            )
                        })),
                )
                .when(nav::is_focus_visible(&id), |d| d.child(ring(RADIUS)));
            FocusItem::new(id)
                .label(name)
                .navigation_overrides(overrides)
                .primary(open.clone())
                .on_click(open)
                .wrap(body)
                .into_any_element()
        });
    div()
        .flex()
        .flex_wrap()
        .gap(px(GAP))
        .children(tiles)
        .into_any_element()
}

/// « View all » under the friends.
pub fn view_all(last_friend: Option<&str>) -> AnyElement {
    let show_all = Handler::new(|_, cx| {
        super::with_page(cx, |page| page.show_all_friends());
    });
    let body = div()
        .id(FRIENDS_VIEW_ALL_ID)
        .relative()
        .self_start()
        .h(px(48.))
        .px(px(22.))
        .rounded(px(14.))
        .bg(hex(marelle::RAISED))
        .flex()
        .items_center()
        .text_size(px(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::text())
        .when(nav::pointer_events(), |d| {
            d.cursor_pointer()
                .hover(|s| s.bg(hex(marelle::RAISED_HOVER)))
        })
        .child(exact("View All"))
        .when(nav::is_focus_visible(FRIENDS_VIEW_ALL_ID), |d| {
            d.child(ring(14.))
        });
    FocusItem::new(FRIENDS_VIEW_ALL_ID)
        .navigation_overrides(
            FocusOverrides::new()
                .with(FocusDirection::Up, target(last_friend))
                .with(FocusDirection::Down, FocusOverrideTarget::Block)
                .with(FocusDirection::Right, FocusOverrideTarget::Block),
        )
        .primary(show_all.clone())
        .on_click(show_all)
        .wrap(body)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrows_walk_the_grid() {
        // seven friends: four, then three
        assert_eq!(neighbors(0, 7), [None, Some(4), None, Some(1)]);
        // nobody right under the fourth: the last one
        assert_eq!(neighbors(3, 7), [None, Some(6), Some(2), None]);
        assert_eq!(neighbors(6, 7), [Some(2), None, Some(5), None]);
        assert_eq!(neighbors(0, 1), [None, None, None, None]);
    }
}
