//! Full-width portrait cover grid for the Desktop Catalogue (matching the
//! Recompilations portrait card layout).

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient, prelude::*, px,
    svg,
};

use super::{CataloguePage, Mode};
use crate::app;
use crate::assets::icon;
use crate::nav::{GameRoute, NavEvent};
use crate::theme::{self, hex, rgba8, white};

fn is_fr() -> bool {
    app::i18n().language().starts_with("fr")
}

pub(super) fn render(
    page: &mut CataloguePage,
    pagination: AnyElement,
    cx: &mut Context<CataloguePage>,
) -> AnyElement {
    let library = app::library_keys();
    let fr = is_fr();
    let card_w = crate::marelle::page_tile();
    let cover_h = (card_w * 1.4).round();

    let tiles = page.results.iter().enumerate().map(|(i, it)| {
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
        let subtitle = if !genres.is_empty() {
            genres.into_iter().take(2).collect::<Vec<_>>().join(" · ")
        } else if classics {
            if fr {
                "Classique".to_string()
            } else {
                "Classic".to_string()
            }
        } else {
            "PC".to_string()
        };
        let mut unique_sources = Vec::new();
        for src in &it.sources {
            if !unique_sources.contains(&src) {
                unique_sources.push(src);
            }
        }
        let sources_count = unique_sources.len();

        div()
            .id(("catalogue-tile", i))
            .w(px(card_w))
            .flex()
            .flex_col()
            .gap(px(8.))
            .cursor_pointer()
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(NavEvent::game(route.clone()));
            }))
            .child(
                div()
                    .relative()
                    .w(px(card_w))
                    .h(px(cover_h))
                    .rounded(px(14.))
                    .overflow_hidden()
                    .bg(hex(theme::SURFACE_CARD))
                    .border_1()
                    .border_color(white(0.08))
                    .hover(|s| s.border_color(hex(theme::BRAND_TEAL)))
                    .when_some(it.backdrop.clone(), |d, backdrop| {
                        d.child(crate::components::cover::cover_rounded(backdrop, 14.))
                    })
                    .when_some(it.cover.clone(), |d, c| {
                        // over the blurred backdrop, not after it
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .child(crate::components::cover::cover_rounded(c, 14.)),
                        )
                    })
                    .when(it.cover.is_none(), |d| {
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    svg()
                                        .path(icon("book"))
                                        .size(px(28.))
                                        .text_color(white(0.28)),
                                ),
                        )
                    })
                    // Subtle bottom gradient for badge legibility
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .h(px(52.))
                            .bg(linear_gradient(
                                180.,
                                linear_color_stop(rgba8(11, 17, 25, 0.0), 0.),
                                linear_color_stop(rgba8(11, 17, 25, 0.88), 1.),
                            )),
                    )
                    // Top-right quick add-to-library button
                    .child(
                        div()
                            .id(("catalogue-tile-add", i))
                            .absolute()
                            .top(px(8.))
                            .right(px(8.))
                            .w(px(28.))
                            .h(px(28.))
                            .rounded_full()
                            .bg(if added {
                                hex(theme::BRAND_TEAL)
                            } else {
                                rgba8(15, 23, 34, 0.82)
                            })
                            .border_1()
                            .border_color(if added {
                                hex(theme::BRAND_TEAL)
                            } else {
                                white(0.18)
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.9))
                            .on_click(cx.listener(move |page: &mut CataloguePage, _, _, cx| {
                                cx.stop_propagation();
                                if !added && !adding {
                                    page.add_to_library(i, cx);
                                }
                            }))
                            .child(
                                svg()
                                    .path(icon(if added { "check" } else { "plus" }))
                                    .size(px(13.))
                                    .text_color(if added {
                                        hex(theme::BACKGROUND)
                                    } else {
                                        white(0.92)
                                    }),
                            ),
                    )
                    // Bottom-left platform dot + bottom-right sources count
                    .child(
                        div()
                            .absolute()
                            .left(px(8.))
                            .right(px(8.))
                            .bottom(px(8.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(6.))
                            .child(
                                div()
                                    .px(px(7.))
                                    .py(px(3.))
                                    .rounded(px(8.))
                                    .bg(rgba8(15, 23, 34, 0.84))
                                    .border_1()
                                    .border_color(white(0.12))
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .child(div().w(px(6.)).h(px(6.)).rounded_full().bg(
                                        if classics {
                                            crate::marelle::Kind::Emulation.color()
                                        } else {
                                            crate::marelle::Kind::Pc.color()
                                        },
                                    ))
                                    .child(
                                        div()
                                            .text_size(px(10.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(white(0.92))
                                            .child(if classics { "Retro" } else { "PC" }),
                                    ),
                            )
                            .when(sources_count > 0, |d| {
                                d.child(
                                    div()
                                        .px(px(7.))
                                        .py(px(3.))
                                        .rounded(px(8.))
                                        .bg(rgba8(15, 23, 34, 0.84))
                                        .border_1()
                                        .border_color(white(0.12))
                                        .text_size(px(10.))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(white(0.92))
                                        .child(format!("{sources_count} src")),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .px(px(2.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(theme::MUTED))
                            .truncate()
                            .child(it.title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(hex(theme::SUBTLE))
                            .truncate()
                            .child(SharedString::from(subtitle)),
                    ),
            )
    });

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.))
        .child(div().flex().flex_wrap().gap(px(16.)).children(tiles))
        .child(pagination)
        .into_any_element()
}
