//! Dev-OS fork: the side panel beside the catalogue grid (Playnite-like):
//! the focused game's title, genres and download sources.

use std::cell::RefCell;

use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px};

use super::data::Edge;
use crate::big_picture::theme;

/// The panel's width and its gap to the grid.
pub const WIDTH: f32 = 400.;
pub const GAP: f32 = 32.;
/// Windows narrower than this keep the full-width grid.
pub const MIN_VIEWPORT: f32 = 1200.;

thread_local! {
    static LAST: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn fr() -> bool {
    crate::app::i18n().language().starts_with("fr")
}

pub fn render(edges: &[Edge], focus_id: impl Fn(&str) -> String) -> Option<AnyElement> {
    if let Some(e) = edges
        .iter()
        .find(|e| crate::big_picture::nav::is_focused(&focus_id(&e.id)))
    {
        LAST.with(|l| *l.borrow_mut() = Some(e.id.clone()));
    }
    let last = LAST.with(|l| l.borrow().clone());
    let edge = last
        .and_then(|id| edges.iter().find(|e| e.id == id))
        .or(edges.first())?;
    let label = |s: &str| {
        div()
            .text_size(px(13.))
            .text_color(theme::text_secondary())
            .child(s.to_string())
    };
    let chip = |s: String| {
        div()
            .px(px(10.))
            .py(px(3.))
            .rounded(px(8.))
            .bg(theme::secondary_border())
            .text_size(px(14.))
            .text_color(theme::text())
            .child(s)
    };
    Some(
        div()
            .w(px(WIDTH))
            .flex()
            .flex_col()
            .gap(px(14.))
            .p(px(24.))
            .rounded(px(22.))
            .bg(theme::surface())
            .child(
                div()
                    .text_size(px(26.))
                    .font_family(crate::marelle::title_font())
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::text())
                    .child(edge.title.clone()),
            )
            .when(!edge.genres.is_empty(), |d| {
                d.child(label(if fr() { "Genres" } else { "Genres" }))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(6.))
                            .children(edge.genres.iter().cloned().map(chip)),
                    )
            })
            .child(label(if fr() {
                "Sources de téléchargement"
            } else {
                "Download sources"
            }))
            .child(if edge.download_sources.is_empty() {
                div()
                    .text_color(theme::text_secondary())
                    .child(if fr() { "Aucune" } else { "None" })
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .children(edge.download_sources.iter().cloned().map(chip))
                    .into_any_element()
            })
            .child(
                div()
                    .mt(px(8.))
                    .px(px(16.))
                    .py(px(10.))
                    .rounded(px(12.))
                    .bg(theme::primary())
                    .text_color(gpui::rgb(0x121316))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(if fr() {
                        "A : Voir la fiche"
                    } else {
                        "A: Open game"
                    }),
            )
            .into_any_element(),
    )
}
