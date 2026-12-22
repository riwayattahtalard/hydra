//! Dev-OS fork: the catalogue's covers, in portrait, the same tile as the
//! home and the Recomps.

use gpui::{
    AnyElement, Context, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled,
    div, prelude::*, px, svg,
};

use super::marelle::{GAP, PANEL, PANEL_GAP, SIDE};
use super::{CataloguePage, Mode};
use crate::app;
use crate::assets::icon;
use crate::marelle::{self, say};
use crate::nav::{GameRoute, NavEvent};
use crate::pages::home::marelle_view::cover_tile;
use crate::theme::{hex, rgba8};

/// A cover's width: the page's, less its sides, the scrollbar's gutter and
/// the filters when they show.
fn tile_width(page: &CataloguePage) -> f32 {
    let measured = page.results_w.get();
    let width = if super::marelle::on() || measured <= 0. {
        let container = crate::shell::container_width();
        let narrow = container <= 768.;
        let beside = if page.panel_shown(narrow) && !narrow {
            PANEL + PANEL_GAP
        } else {
            0.
        };
        container - 9. - 2. * SIDE - beside
    } else {
        measured
    };
    marelle::tiles(width, 144., GAP).1
}

fn covers(tiles: impl IntoIterator<Item = AnyElement>) -> gpui::Div {
    div()
        .flex()
        .flex_wrap()
        .gap_x(px(GAP))
        .gap_y(px(22.))
        .children(tiles)
}

/// The covers' places while the first search runs.
pub(super) fn waiting(page: &CataloguePage) -> AnyElement {
    let width = tile_width(page);
    covers((0..super::data::PAGE_SIZE).map(|_| {
        div()
            .w(px(width))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(crate::components::skeleton::skeleton(
                None,
                (width * 4. / 3.).round(),
                14.,
                page.started,
                hex(marelle::RAISED),
            ))
            .child(div().h(px(38.)))
            .into_any_element()
    }))
    .into_any_element()
}

pub(super) fn render(
    page: &mut CataloguePage,
    pagination: AnyElement,
    cx: &mut Context<CataloguePage>,
) -> AnyElement {
    let library = app::library_keys();
    let width = tile_width(page);
    let tiles: Vec<AnyElement> = page
        .results
        .iter()
        .enumerate()
        .map(|(i, it)| {
            let classics = page.results_mode == Mode::Classics || it.shop == "launchbox";
            let key = format!("{}:{}", it.shop, it.object_id);
            let added = library.contains(&key);
            let adding = page.adding.contains(&key);
            let route = GameRoute {
                shop: it.shop.clone(),
                object_id: it.object_id.clone(),
                title: it.title.to_string(),
            };
            let genres = super::items::localized_genres(page, &it.genres);
            let console = it.platform.as_deref().map(super::data::platform_label);
            let line = match console {
                Some(console) if classics && page.filters.platforms.len() != 1 => {
                    console.to_string()
                }
                _ if !genres.is_empty() => super::marelle::genres(&genres),
                _ if classics => say("Classic", "Classique").into(),
                _ => "PC".into(),
            };
            let kind = if classics {
                marelle::Kind::Emulation
            } else {
                marelle::Kind::Pc
            };
            cover_tile(
                ("catalogue-tile", i),
                width,
                [it.backdrop.clone(), it.cover.clone()],
                kind,
                it.title.clone(),
                line.into(),
            )
            .relative()
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(NavEvent::game(route.clone()));
            }))
            .child(
                // add to the library
                div()
                    .id(("catalogue-tile-add", i))
                    .absolute()
                    .top(px(10.))
                    .right(px(10.))
                    .size(px(30.))
                    .rounded(px(10.))
                    .bg(if added {
                        hex(marelle::CITRON)
                    } else {
                        rgba8(27, 17, 32, 0.86)
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .when(!added, |d| d.hover(|s| s.bg(hex(marelle::RAISED_HOVER))))
                    .when(adding, |d| d.opacity(0.6))
                    .on_click(cx.listener(move |page: &mut CataloguePage, _, _, cx| {
                        cx.stop_propagation();
                        if !added && !adding {
                            page.add_to_library(i, cx);
                        }
                    }))
                    .child(
                        svg()
                            .path(icon(if added { "check" } else { "plus" }))
                            .size(px(14.))
                            .text_color(hex(if added {
                                marelle::ON_ACCENT
                            } else {
                                marelle::INK
                            })),
                    ),
            )
            .into_any_element()
        })
        .collect();
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.))
        .child(covers(tiles))
        .child(pagination)
        .into_any_element()
}
