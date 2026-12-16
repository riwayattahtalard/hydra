//! Dev-OS fork: the modern results as a cover grid grouped by genre, with
//! a side panel for the selected game (Playnite-like), instead of rows.

use std::cell::RefCell;
use std::collections::HashSet;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};

use super::CataloguePage;
use crate::app;
use crate::components::{ButtonTheme, button};
use crate::nav::{GameRoute, NavEvent};
use crate::theme::{self, hex};

thread_local! {
    /// The selected game (shop:id) and the folded groups.
    static SELECTED: RefCell<Option<String>> = const { RefCell::new(None) };
    static FOLDED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

fn key(page: &CataloguePage, i: usize) -> String {
    let it = &page.results[i];
    format!("{}:{}", it.shop, it.object_id)
}

fn is_fr() -> bool {
    crate::app::i18n().language().starts_with("fr")
}

pub(super) fn render(
    page: &mut CataloguePage,
    pagination: AnyElement,
    cx: &mut Context<CataloguePage>,
) -> AnyElement {
    let other = if is_fr() { "Autres" } else { "Other" };
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for i in 0..page.results.len() {
        let g = super::items::localized_genres(page, &page.results[i].genres)
            .into_iter()
            .next()
            .unwrap_or_else(|| other.to_string());
        match groups.iter_mut().find(|(n, _)| *n == g) {
            Some((_, v)) => v.push(i),
            None => groups.push((g, vec![i])),
        }
    }
    let selected = SELECTED
        .with(|s| s.borrow().clone())
        .and_then(|k| (0..page.results.len()).find(|&i| key(page, i) == k))
        .unwrap_or(0);
    let library = app::library_keys();

    let mut column = div().flex_1().min_w_0().flex().flex_col().gap(px(18.));
    for (name, idx) in groups {
        let folded = FOLDED.with(|f| f.borrow().contains(&name));
        let k = name.clone();
        column = column.child(
            div()
                .id(SharedString::from(format!("catalogue-group-{name}")))
                .flex()
                .items_center()
                .gap(px(8.))
                .cursor_pointer()
                .text_color(hex(theme::MUTED))
                .font_weight(FontWeight::SEMIBOLD)
                .child(if folded { "▸" } else { "▾" })
                .child(format!("{name} ({})", idx.len()))
                .on_click(cx.listener(move |_, _, _, cx| {
                    FOLDED.with(|f| {
                        let mut f = f.borrow_mut();
                        if !f.remove(&k) {
                            f.insert(k.clone());
                        }
                    });
                    cx.notify();
                })),
        );
        if folded {
            continue;
        }
        let tiles = idx.into_iter().map(|i| {
            let it = &page.results[i];
            let k = key(page, i);
            let on = i == selected;
            div()
                .id(("catalogue-tile", i))
                .w(px(230.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .cursor_pointer()
                .on_click(cx.listener(move |_, _, _, cx| {
                    SELECTED.with(|s| *s.borrow_mut() = Some(k.clone()));
                    cx.notify();
                }))
                .child(
                    div()
                        .w(px(230.))
                        .h(px(108.))
                        .rounded(px(14.))
                        .overflow_hidden()
                        .bg(hex(theme::SURFACE_ELEVATED))
                        .border_2()
                        .border_color(theme::white(if on { 0.95 } else { 0.0 }))
                        .hover(|s| s.border_color(theme::white(0.5)))
                        .when_some(it.cover.clone(), |d, c| {
                            d.child(crate::components::cover::cover_rounded(c, 12.))
                        }),
                )
                .child(
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::BODY))
                        .truncate()
                        .child(it.title.clone()),
                )
        });
        column = column.child(div().flex().flex_wrap().gap(px(14.)).children(tiles));
    }
    column = column.child(pagination);

    let panel = page.results.get(selected).map(|it| {
        let k = format!("{}:{}", it.shop, it.object_id);
        let added = library.contains(&k);
        let route = GameRoute {
            shop: it.shop.clone(),
            object_id: it.object_id.clone(),
            title: it.title.to_string(),
        };
        let genres = super::items::localized_genres(page, &it.genres).join(" · ");
        let fr = is_fr();
        div()
            .flex_none()
            .w(px(340.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .p(px(18.))
            .rounded(px(18.))
            .bg(hex(theme::SURFACE_CARD))
            .border_1()
            .border_color(theme::white(0.06))
            .child(
                div()
                    .w_full()
                    .h(px(150.))
                    .rounded(px(14.))
                    .overflow_hidden()
                    .bg(hex(theme::SURFACE_ELEVATED))
                    .when_some(it.cover.clone(), |d, c| {
                        d.child(crate::components::cover::cover_rounded(c, 14.))
                    }),
            )
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(theme::MUTED))
                    .child(it.title.clone()),
            )
            .when(!genres.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::SUBTLE))
                        .child(genres),
                )
            })
            .when(!it.sources.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(px(theme::SMALL_SIZE))
                        .text_color(hex(theme::BODY))
                        .child(format!(
                            "{} : {}",
                            if fr { "Sources" } else { "Sources" },
                            it.sources
                                .iter()
                                .map(|s| s.to_string())
                                .collect::<Vec<_>>()
                                .join(", ")
                        )),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(
                        button("catalogue-panel-open", ButtonTheme::Primary)
                            .label(if fr { "Voir la fiche" } else { "Open game" })
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(NavEvent::game(route.clone()))
                            })),
                    )
                    .child(
                        button("catalogue-panel-add", ButtonTheme::Outline)
                            .disabled(added)
                            .label(match (added, fr) {
                                (true, true) => "Dans la bibliothèque",
                                (true, false) => "In library",
                                (false, true) => "Ajouter",
                                (false, false) => "Add to library",
                            })
                            .on_click(cx.listener(move |page: &mut CataloguePage, _, _, cx| {
                                page.add_to_library(selected, cx)
                            })),
                    ),
            )
    });

    div()
        .flex()
        .items_start()
        .gap(px(20.))
        .child(column)
        .children(panel)
        .into_any_element()
}
