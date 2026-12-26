//! Dev-OS fork: the top of Marelle's home in Big Picture: the last games
//! played as a hopscotch path (one cell, two, one, two, one, then the sky, a
//! game at random) under the name of the focused one, over its art. A plays,
//! X opens the game's page, Y its menu. Without a game played yet, the
//! featured game's hero stands here instead (hero.rs).

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, FontWeight, InteractiveElement, IntoElement, MouseButton, ObjectFit, ParentElement,
    Pixels, SharedString, Styled, StyledImage, Window, div, img, linear_color_stop,
    linear_gradient, prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::library::{LibraryGame, Presentation};

use super::super::library::{art, hero::HeroState, hero::background_layers};
use crate::big_picture::components::icon;
use crate::big_picture::components::vertical_game_card::cover_art_at;
use crate::big_picture::nav::{
    self, Handler, ItemActions, elements::FocusItem, elements::Group, layout as nav_ids,
};
use crate::big_picture::theme;
use crate::marelle::{self, say};
use crate::theme::hex;

pub const REGION_ID: &str = "home-court";
const SKY_ID: &str = "home-court-sky";
const GAMES: usize = 7;

pub fn is_cell(id: &str) -> bool {
    id.starts_with(REGION_ID)
}

fn cell_id(index: usize) -> String {
    format!("{REGION_ID}-{index}")
}

#[derive(Default)]
pub struct Court {
    /// The library the games were read from.
    source: Option<Rc<Vec<LibraryGame>>>,
    games: Vec<Presentation>,
    hero: HeroState,
    /// The game shown behind the path: the last one focused.
    shown: usize,
}

/// What a cell does.
pub struct Actions {
    pub play: Handler,
    pub open: Handler,
    pub menu: Rc<dyn Fn((f32, f32), &mut Window, &mut gpui::App)>,
}

impl Court {
    /// Follows the library; true while there is a game to show.
    pub fn sync(&mut self, library: &Rc<Vec<LibraryGame>>) -> bool {
        if !self.source.as_ref().is_some_and(|s| Rc::ptr_eq(s, library)) {
            self.source = Some(library.clone());
            self.games = crate::marelle::recent_games(library, GAMES);
            self.shown = self.shown.min(self.games.len().saturating_sub(1));
        }
        !self.games.is_empty()
    }

    pub fn games(&self) -> &[Presentation] {
        &self.games
    }

    pub fn render(
        &mut self,
        actions: Vec<Actions>,
        down: Option<FocusOverrideTarget>,
        up: FocusOverrideTarget,
        (width, height): (f32, f32),
        window: &mut Window,
    ) -> AnyElement {
        let scale = window.scale_factor();
        // the board is drawn at 1920x1080
        let k = (width / 1920.).min(height / 996.).max(0.5);
        let focus = nav::current_focus_id();
        if let Some(index) = (0..self.games.len()).find(|i| focus.as_deref() == Some(&cell_id(*i)))
        {
            self.shown = index;
        }
        let game = self.games[self.shown].game.clone();
        let hero_src = hydra_bp_data::helpers::preferred_assets::resolve_preferred_game_assets(
            Some(&*game.0),
            None,
        )
        .hero_src;
        let (device_w, device_h) = (
            (width * scale).round() as u32,
            (height * scale).round() as u32,
        );
        let (layers, _) = background_layers(&mut self.hero, &hero_src, device_w, device_h, window);

        // the path's columns
        let count = self.games.len();
        let mut columns: Vec<Vec<usize>> = Vec::new();
        let mut from = 0;
        for size in [1, 2, 1, 2, 1] {
            let to = (from + size).min(count);
            if from < to {
                columns.push((from..to).collect());
            }
            from = to;
        }
        let square = 206. * k;
        let gap = 18. * k;
        let row_h = 2. * square + gap;
        let side = theme::spacing(16.);
        // the squares and the sky keep their size; the others share the rest
        let squares = columns.iter().skip(1).filter(|c| c.len() == 2).count() as f32;
        let talls: Vec<bool> = columns.iter().map(|c| c.len() == 1).collect();
        let tall_count = talls.iter().skip(1).filter(|t| **t).count() as f32;
        let free = width - 2. * side - (squares + 1.) * square - columns.len() as f32 * gap;
        let first_w = if tall_count > 0. {
            (free * 1.5 / (1.5 + tall_count)).min(760. * k)
        } else {
            free.min(900. * k)
        };
        let tall_w = if tall_count > 0. {
            ((free - first_w) / tall_count).min(420. * k)
        } else {
            0.
        };

        let ids: Vec<Vec<String>> = columns
            .iter()
            .map(|c| c.iter().map(|i| cell_id(*i)).collect())
            .chain(std::iter::once(vec![SKY_ID.to_string()]))
            .collect();
        let overrides = |column: usize, row: usize| {
            let beside = |c: &Vec<String>| nav::get_item_focus_target(&c[row.min(c.len() - 1)]);
            let mut o = FocusOverrides::new();
            o.set(
                FocusDirection::Left,
                Some(match column {
                    0 => nav::get_item_focus_target(nav_ids::sidebar_item_ids::HOME),
                    _ => beside(&ids[column - 1]),
                }),
            );
            o.set(
                FocusDirection::Right,
                Some(match ids.get(column + 1) {
                    Some(next) => beside(next),
                    None => FocusOverrideTarget::Block,
                }),
            );
            o.set(
                FocusDirection::Up,
                Some(if row > 0 {
                    nav::get_item_focus_target(&ids[column][row - 1])
                } else {
                    up.clone()
                }),
            );
            o.set(
                FocusDirection::Down,
                Some(match ids[column].get(row + 1) {
                    Some(next) => nav::get_item_focus_target(next),
                    None => down.clone().unwrap_or(FocusOverrideTarget::Block),
                }),
            );
            o
        };

        let mut actions: Vec<Option<Actions>> = actions.into_iter().map(Some).collect();
        let path = Group::horizontal(REGION_ID).scope(|| {
            let mut cells: Vec<AnyElement> = Vec::new();
            for (c, column) in columns.iter().enumerate() {
                let w = match (c, column.len()) {
                    (0, _) => first_w,
                    (_, 1) => tall_w,
                    _ => square,
                };
                let boxes: Vec<AnyElement> = column
                    .iter()
                    .enumerate()
                    .filter_map(|(row, &index)| {
                        let h = if column.len() == 1 { row_h } else { square };
                        Some(cell(
                            index,
                            &self.games[index].game,
                            actions.get_mut(index)?.take()?,
                            overrides(c, row),
                            (w, h, k),
                            window,
                        ))
                    })
                    .collect();
                cells.push(
                    div()
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap(px(gap))
                        .children(boxes)
                        .into_any_element(),
                );
            }
            cells.push(sky(overrides(columns.len(), 0), (square, row_h, k)));
            div()
                .relative()
                .flex()
                .items_end()
                .gap(px(gap))
                .child(nav::elements::region_probe(REGION_ID))
                .children(cells)
                .into_any_element()
        });

        let ground = theme::background();
        let clear = theme::with_alpha(ground, 0.);
        let wash = |angle: f32, a: f32, from: f32, to: f32| {
            div().absolute().inset_0().bg(linear_gradient(
                angle,
                linear_color_stop(theme::with_alpha(ground, a), from),
                linear_color_stop(clear, to),
            ))
        };
        div()
            .relative()
            .flex_none()
            .w_full()
            .h(px(height))
            .overflow_hidden()
            .bg(ground)
            .children(layers)
            .child(wash(90., 0.88, 0.04, 0.78))
            .child(wash(0., 1., 0.14, 0.64))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top_0()
                    .h(px(200. * k))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(theme::with_alpha(ground, 0.85), 0.),
                        linear_color_stop(clear, 1.),
                    )),
            )
            .child(
                div()
                    .absolute()
                    .left(px(side))
                    .top(px(theme::HEADER_HEIGHT + 36. * k))
                    .w(px((1100. * k).min(width - 2. * side)))
                    .child(words(&game, k)),
            )
            .child(
                div()
                    .absolute()
                    .left(px(side))
                    .right(px(side))
                    .bottom(px(44. * k))
                    .child(path),
            )
            .into_any_element()
    }
}

/// The shown game: its kind, when it was played, its name, its hours.
fn words(game: &LibraryGame, k: f32) -> impl IntoElement {
    let kind = marelle::kind_of(game);
    let size = (21. * k).max(13.);
    let last = crate::marelle::last_played_ms(game).unwrap_or(0);
    let mut facts = vec![format!(
        "{} {}",
        crate::marelle::hours(game.displayed_play_time()),
        say("played", "jouées")
    )];
    let total = game.number("achievementCount").unwrap_or(0.);
    if total > 0. {
        let unlocked = game.number("unlockedAchievementCount").unwrap_or(0.);
        facts.push(if marelle::french() {
            format!("{unlocked} succès sur {total}")
        } else {
            format!("{unlocked} of {total} achievements")
        });
    }
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(18. * k))
        .child(
            div()
                .flex()
                .gap(px(12. * k))
                .child(marelle::tag(
                    kind.label(),
                    kind.color(),
                    hex(marelle::ON_ACCENT),
                    size,
                ))
                .child(marelle::tag(
                    marelle::when_played(last),
                    theme::with_alpha(hex(marelle::SINK), 0.8),
                    hex(marelle::INK),
                    size,
                )),
        )
        .child(
            marelle::title(game.title().to_string(), (100. * k).max(44.))
                .line_height(gpui::relative(1.04))
                .max_w_full()
                .line_clamp(2),
        )
        .child(
            div()
                .text_size(px((26. * k).max(15.)))
                .line_height(gpui::relative(1.3))
                .font_weight(FontWeight::MEDIUM)
                .text_color(hex(marelle::INK))
                .child(facts.join(", ")),
        )
}

/// The citron ring of the focused cell, outside its edge.
fn ring(
    d: gpui::Stateful<gpui::Div>,
    radii: gpui::Corners<Pixels>,
    k: f32,
) -> gpui::Stateful<gpui::Div> {
    let (line, out) = (px((6. * k).max(3.)), px((13. * k).max(7.)));
    let mut ring = div()
        .absolute()
        .top(-out)
        .left(-out)
        .right(-out)
        .bottom(-out)
        .border(line)
        .border_color(theme::ring());
    ring = ring
        .rounded_tl(radii.top_left + out)
        .rounded_tr(radii.top_right + out)
        .rounded_bl(radii.bottom_left + out)
        .rounded_br(radii.bottom_right + out);
    d.child(ring)
}

fn cell(
    index: usize,
    game: &LibraryGame,
    actions: Actions,
    overrides: FocusOverrides,
    (w, h, k): (f32, f32, f32),
    window: &mut Window,
) -> AnyElement {
    let id = cell_id(index);
    let radius = px(24. * k);
    let focused = nav::is_focus_visible(&id);
    let wide = w > h * 0.9 && index == 0;
    let url = if wide {
        marelle::wide_url(game)
    } else {
        marelle::portrait_url(game)
    };
    let at = nav::item_bounds(&id).map(|b| (f32::from(b.origin.x), f32::from(b.origin.y)));
    let mut art_of = |url: &str| -> Option<Arc<gpui::RenderImage>> {
        match cover_art_at(url, w, h, window, at) {
            art::Art::Ready { image, .. } => Some(image),
            _ => None,
        }
    };
    let picture = url.and_then(|url| {
        let image = art_of(&url)?;
        if wide
            && crate::empty_art::empty_cell(&url, &image)
            && let Some(cover) = marelle::portrait_url(game).filter(|cover| *cover != url)
        {
            return art_of(&cover);
        }
        Some(image)
    });
    let mut item = ItemActions {
        primary: hydra_bp_nav::item_actions::FocusItemPrimaryAction::Handler(actions.play.clone()),
        ..Default::default()
    };
    item.press.x = Some(actions.open.clone());
    item.press.y = Some({
        let (menu, id) = (actions.menu.clone(), id.clone());
        Handler::new(move |window, cx| {
            if let Some(bounds) = nav::item_bounds(&id) {
                let center = bounds.center();
                menu((f32::from(center.x), f32::from(center.y)), window, cx);
            }
        })
    });
    let menu = actions.menu;
    let caption = (index > 0).then(|| {
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .px(px(20. * k))
            .pt(px(60. * k))
            .pb(px(16. * k))
            .rounded_b(radius)
            .bg(linear_gradient(
                0.,
                linear_color_stop(theme::with_alpha(hex(marelle::SINK), 0.9), 0.),
                linear_color_stop(theme::with_alpha(hex(marelle::SINK), 0.), 1.),
            ))
            .text_size(px((21. * k).max(13.)))
            .line_height(gpui::relative(1.25))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(hex(marelle::INK))
            .child(div().w_full().truncate().child(game.title().to_string()))
    });
    FocusItem::new(id.clone())
        .label(game.title().to_string())
        .actions(item)
        .on_click(actions.play)
        .navigation_overrides(overrides)
        .steal_focus_on_appear(index == 0)
        .suppress_auto_scroll(true)
        .wrap(
            div()
                .id(SharedString::from(id))
                .relative()
                .flex_none()
                .w(px(w))
                .h(px(h))
                .rounded(radius)
                .bg(hex(marelle::PANEL))
                .cursor_pointer()
                .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                    cx.stop_propagation();
                    menu(
                        (f32::from(event.position.x), f32::from(event.position.y)),
                        window,
                        cx,
                    );
                })
                .map(|d| match picture {
                    Some(image) => d.child(
                        img(gpui::ImageSource::Render(image))
                            .absolute()
                            .inset_0()
                            .size_full()
                            .rounded(radius)
                            .object_fit(ObjectFit::Fill),
                    ),
                    None => d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(marelle::mark(72. * k, hex(marelle::RAISED))),
                    ),
                })
                .children(caption)
                .when(focused, |d| ring(d, gpui::Corners::all(radius), k)),
        )
        .into_any_element()
}

/// The sky: a game at random.
fn sky(overrides: FocusOverrides, (w, h, k): (f32, f32, f32)) -> AnyElement {
    let go = Handler::new(|_, _| {
        crate::pages::home::next_random_game(|game, cx| {
            if let Some((id, title)) = game {
                crate::big_picture::navigate(
                    &hydra_bp_data::helpers::game::game_details_path("steam", &id, Some(&title)),
                    cx,
                );
            }
        })
    });
    let ink = hex(marelle::ON_ACCENT);
    let (top, bottom) = (px(w / 2.), px(24. * k));
    FocusItem::new(SKY_ID)
        .label(say("A random game", "Un jeu au hasard"))
        .primary(go.clone())
        .on_click(go)
        .navigation_overrides(overrides)
        .suppress_auto_scroll(true)
        .wrap(
            div()
                .id(SKY_ID)
                .relative()
                .flex_none()
                .w(px(w))
                .h(px(h))
                .rounded_t(top)
                .rounded_b(bottom)
                .bg(hex(marelle::CITRON))
                .cursor_pointer()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(14. * k))
                .child(icon("sparkle-fill", 52. * k, ink))
                .child(marelle::title(say("Sky", "Ciel"), 38. * k).text_color(ink))
                .child(
                    div()
                        .px(px(12. * k))
                        .text_center()
                        .text_size(px((21. * k).max(13.)))
                        .line_height(gpui::relative(1.25))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(ink)
                        .child(say("A random game", "Un jeu au hasard")),
                )
                .when(nav::is_focus_visible(SKY_ID), |d| {
                    ring(
                        d,
                        gpui::Corners {
                            top_left: top,
                            top_right: top,
                            bottom_left: bottom,
                            bottom_right: bottom,
                        },
                        k,
                    )
                }),
        )
        .into_any_element()
}
