//! Dev-OS fork: Marelle's home page: the path of the last games
//! (home_path.rs), then "Discover", one grid of covers at a time (the
//! catalogue's three lists and the new recomps). Upstream's page still draws
//! while a custom theme is on.

use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    RenderImage, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div,
    prelude::*, px,
};

use super::{CATEGORIES, HomePage};
use crate::marelle::{self, Kind, say};
use crate::nav::{GameRoute, NavEvent};
use crate::shell;
use crate::theme::{self, hex, rgba8};

/// The "category" of the recomps' chip.
pub const RECOMPS: &str = "recomps";
/// How many games a list asks for: three full rows at most.
pub const TAKE: usize = 24;
const SIDE: f32 = 28.0;
const GAP: f32 = 18.0;
const MIN_COVER: f32 = 156.0;
const COVER_RADIUS: f32 = 14.0;

/// The covers' columns and width in the page's grid.
pub fn columns() -> (usize, f32) {
    // the page's scrollbar gutter
    marelle::tiles(shell::container_width() - 9. - 2. * SIDE, MIN_COVER, GAP)
}

/// The width of `least` wide cards that fill the page's rows.
pub fn tile_width(least: f32, gap: f32) -> f32 {
    marelle::tiles(shell::container_width() - 9. - 2. * SIDE, least, gap).1
}

/// A 3:4 cover with its name and a line under it. `images` stack, the last
/// loaded on top.
pub fn cover_tile(
    id: impl Into<gpui::ElementId>,
    width: f32,
    images: [Option<Arc<RenderImage>>; 2],
    kind: Kind,
    title: SharedString,
    line: SharedString,
) -> Stateful<Div> {
    let empty = images.iter().all(Option::is_none);
    div()
        .id(id)
        .w(px(width))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(10.))
        .cursor_pointer()
        .map(crate::components::focus::keyboard_button)
        .child(
            div()
                .relative()
                .w_full()
                .h(px((width * 4. / 3.).round()))
                .rounded(px(COVER_RADIUS))
                .overflow_hidden()
                .bg(hex(theme::SURFACE_CARD))
                .children(images.into_iter().flatten().map(|image| {
                    div()
                        .absolute()
                        .inset_0()
                        .child(crate::components::cover::cover_rounded(image, COVER_RADIUS))
                }))
                .when(empty, |d| {
                    d.flex()
                        .items_center()
                        .justify_center()
                        .child(marelle::mark(48., hex(theme::SURFACE_ELEVATED)))
                })
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(COVER_RADIUS))
                        .border_3()
                        .border_color(rgba8(232, 241, 91, 0.))
                        .hover(move |s| s.border_color(kind.color())),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(15.))
                        .line_height(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(marelle::INK))
                        .truncate()
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(18.))
                        .text_color(hex(marelle::MUTE))
                        .truncate()
                        .child(line),
                ),
        )
}

/// The covers in full rows only (a lone last row stays when it is the first).
pub fn cover_grid(tiles: Vec<AnyElement>) -> Div {
    let (columns, _) = columns();
    let shown = if tiles.len() > columns {
        tiles.len() / columns * columns
    } else {
        tiles.len()
    };
    div()
        .w_full()
        .flex()
        .flex_wrap()
        .gap_x(px(GAP))
        .gap_y(px(22.))
        .children(tiles.into_iter().take(shown))
}

/// One choice of a row: white when it is on.
pub fn chip(id: impl Into<gpui::ElementId>, label: SharedString, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .h(px(36.))
        .px(px(14.))
        .rounded(px(10.))
        .flex()
        .items_center()
        .text_size(px(14.))
        .font_weight(if on {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .whitespace_nowrap()
        .map(|d| {
            if on {
                d.bg(hex(marelle::INK)).text_color(hex(marelle::GROUND))
            } else {
                d.bg(hex(marelle::PANEL))
                    .text_color(hex(marelle::INK))
                    .hover(|s| s.bg(hex(marelle::RAISED)))
            }
        })
        .cursor_pointer()
        .map(crate::components::focus::keyboard_button)
        .child(label)
}

impl HomePage {
    fn chips(&self, cx: &mut Context<Self>) -> Div {
        let current = self.category;
        div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .children(CATEGORIES.iter().map(|&category| {
                chip(
                    category,
                    // the locales put an emoji before some of the names
                    crate::app::tr(&format!("home.{category}"))
                        .trim_start_matches(|c: char| !c.is_alphanumeric())
                        .to_string()
                        .into(),
                    category == current,
                )
                .on_click(cx.listener(
                    move |page: &mut HomePage, _, window, cx| {
                        if page.category != category {
                            page.load_catalogue(category, window, cx);
                            cx.notify();
                        }
                    },
                ))
            }))
            .child(
                chip(
                    RECOMPS,
                    say("New recomps", "Nouvelles recomps").into(),
                    current == RECOMPS,
                )
                .on_click(cx.listener(|page: &mut HomePage, _, _, cx| {
                    page.category = RECOMPS;
                    // an answer on its way belongs to the list just left
                    page.request += 1;
                    page.loading = false;
                    cx.notify();
                })),
            )
    }

    fn discover(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.category == RECOMPS {
            return self.recomp.clone().into_any_element();
        }
        let (columns, width) = columns();
        let tiles: Vec<AnyElement> = if self.loading {
            (0..columns * 2)
                .map(|_| {
                    div()
                        .w(px(width))
                        .child(crate::components::skeleton::skeleton(
                            None,
                            (width * 4. / 3.).round(),
                            COVER_RADIUS,
                            self.started,
                            hex(theme::SURFACE_ELEVATED),
                        ))
                        .into_any_element()
                })
                .collect()
        } else {
            self.cards
                .iter()
                .enumerate()
                .map(|(i, card)| {
                    let kind = Kind::of(&card.shop, &card.object_id);
                    let route = GameRoute {
                        shop: card.shop.clone(),
                        object_id: card.object_id.clone(),
                        title: card.title.to_string(),
                    };
                    let (shop, object_id) = (card.shop.clone(), card.object_id.clone());
                    cover_tile(
                        ("home-cover", i),
                        width,
                        [card.cover.clone(), card.portrait.clone()],
                        kind,
                        card.title.clone(),
                        kind.label().into(),
                    )
                    .on_hover(move |hovered, _, _| {
                        crate::game::prefetch::hovered(&shop, &object_id, *hovered)
                    })
                    .on_click(
                        cx.listener(move |_, _, _, cx| cx.emit(NavEvent::game(route.clone()))),
                    )
                    .into_any_element()
                })
                .collect()
        };
        if tiles.is_empty() {
            return div()
                .text_color(hex(marelle::MUTE))
                .child(say(
                    "The catalogue didn’t answer. Check your connection, then pick a list again.",
                    "Le catalogue n’a pas répondu. Vérifiez votre connexion, puis choisissez à nouveau une liste.",
                ))
                .into_any_element();
        }
        cover_grid(tiles).into_any_element()
    }

    pub(super) fn marelle_view(
        &mut self,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.loading {
            window.request_animation_frame();
            shell::animating();
        }
        let content = div()
            .w_full()
            .px(px(SIDE))
            .pt(px(8.))
            .pb(px(32.))
            .flex()
            .flex_col()
            .gap(px(26.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(marelle::title(say("Resume", "Reprendre"), 24.))
                    .child(self.resume.clone()),
            )
            .when(
                crate::services::port_updates::entity(cx)
                    .is_some_and(|u| !u.read(cx).items.is_empty()),
                |d| d.child(self.updates.clone()),
            )
            .when(
                !crate::services::to_finish::list(&crate::app::library(), 1).is_empty(),
                |d| d.child(self.finish.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .child(marelle::title(say("Discover", "À découvrir"), 24.))
                            .child(self.chips(cx)),
                    )
                    .child(self.discover(cx)),
            );
        let body = self.scroll.render(now, window, content);
        div()
            .id("home")
            .size_full()
            .relative()
            .bg(hex(theme::BACKGROUND))
            .text_size(px(theme::BODY_SIZE))
            .line_height(gpui::relative(1.362))
            .on_scroll_wheel(cx.listener(|page: &mut HomePage, ev, _, cx| {
                if page.scroll.wheel(ev) {
                    cx.notify();
                }
            }))
            .child(body)
            .into_any_element()
    }
}
