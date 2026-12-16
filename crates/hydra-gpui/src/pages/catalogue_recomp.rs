//! Dev-OS fork: while the catalogue is searched, the recompilations whose
//! name matches show in a banner (as in 4.x), each opening the
//! Recompilations page on it, with "See all".

use std::cell::RefCell;

use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Styled, div, px};
use hydra_recomp::query::Query;

use crate::theme::{self, hex};

const LIMIT: usize = 6;

#[derive(Default)]
struct Matches {
    /// The search these are for, and whether a lookup runs for it.
    search: String,
    items: Vec<(String, Option<String>)>,
}

thread_local! {
    static MATCHES: RefCell<Matches> = RefCell::new(Matches::default());
}

fn fr() -> bool {
    crate::app::i18n().language().starts_with("fr")
}

/// The banner for `search`, once its matches are known. A new search looks
/// them up on a worker and redraws.
pub fn banner(search: &str) -> Option<AnyElement> {
    let search = search.trim().to_string();
    if search.chars().count() < 2 {
        return None;
    }
    let stale = MATCHES.with(|m| m.borrow().search != search);
    if stale {
        MATCHES.with(|m| {
            let mut m = m.borrow_mut();
            m.search = search.clone();
            m.items.clear();
        });
        let wanted = search.clone();
        crate::ui_thread::spawn(
            "catalogue-recomp",
            move || {
                let dir = hydra_recomp::default_cache_dir();
                let (catalog, _) = hydra_recomp::fetch::shared_or_disk(&dir)?;
                let query = Query {
                    search: wanted,
                    limit: Some(LIMIT),
                    ..Query::default()
                };
                let result = hydra_recomp::query::run(
                    &catalog,
                    &Default::default(),
                    &query,
                    chrono::Utc::now(),
                );
                Some(
                    result
                        .items
                        .into_iter()
                        .map(|r| (r.item.name, r.item.origin_name))
                        .collect::<Vec<_>>(),
                )
            },
            move |items, cx| {
                MATCHES.with(|m| {
                    let mut m = m.borrow_mut();
                    if m.search == search {
                        m.items = items.unwrap_or_default();
                    }
                });
                cx.refresh_windows();
            },
        );
        return None;
    }
    let (search, items) = MATCHES.with(|m| {
        let m = m.borrow();
        (m.search.clone(), m.items.clone())
    });
    if items.is_empty() {
        return None;
    }
    let see_all = search.clone();
    Some(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .px(px(14.))
            .py(px(10.))
            .rounded(px(10.))
            .bg(theme::cyan(0.08))
            .border_1()
            .border_color(theme::cyan(0.28))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hex(theme::ACCENT_CYAN))
                    .child(
                        gpui::svg()
                            .path(crate::assets::icon("cpu-16"))
                            .size(px(14.))
                            .text_color(hex(theme::ACCENT_CYAN)),
                    )
                    .child("Recompilations :"),
            )
            .children(items.into_iter().enumerate().map(|(i, (name, origin))| {
                let label = match origin {
                    Some(origin) => format!("{name} ({origin})"),
                    None => name.clone(),
                };
                crate::components::button(
                    gpui::ElementId::Name(format!("catalogue-recomp-{i}").into()),
                    crate::components::ButtonTheme::Outline,
                )
                .small(true)
                .label(label)
                .on_click(move |_, _, cx| super::recomp_catalog::open_with_search(&name, cx))
            }))
            .child(
                crate::components::button(
                    "catalogue-recomp-all",
                    crate::components::ButtonTheme::Primary,
                )
                .small(true)
                .label(if fr() {
                    "Voir tout dans Recompilations"
                } else {
                    "See all in Recompilations"
                })
                .on_click(move |_, _, cx| super::recomp_catalog::open_with_search(&see_all, cx)),
            )
            .into_any_element(),
    )
}
