//! Dev-OS fork: Marelle's Downloads: the running download in one panel with
//! its speed, then the lists as compact rows.

use std::sync::Arc;

use gpui::{
    AnyElement, FontWeight, IntoElement, ObjectFit, ParentElement, RenderImage, SharedString,
    Styled, StyledImage, div, img, px, relative,
};

use crate::downloads_face as face;
use crate::marelle;
use crate::theme::hex;

/// What the hero shows.
pub(super) struct Hero {
    pub title: String,
    pub note: String,
    pub art: Option<Arc<RenderImage>>,
    pub fraction: f32,
    pub percent: String,
    pub transfer: String,
    pub speed: String,
    pub peers: Option<String>,
    pub history: Vec<f64>,
    pub open: AnyElement,
    pub buttons: Vec<AnyElement>,
}

pub(super) fn heading(running: usize, waiting: usize, done: usize) -> AnyElement {
    let fr = marelle::french();
    let mut parts: Vec<String> = Vec::new();
    if running > 0 {
        parts.push(if fr {
            format!("{running} en cours")
        } else {
            format!("{running} running")
        });
    }
    if waiting > 0 {
        parts.push(if fr {
            format!("{waiting} en attente")
        } else {
            format!("{waiting} waiting")
        });
    }
    if parts.is_empty() && done > 0 {
        parts.push(match (fr, done) {
            (true, 1) => "1 terminé".into(),
            (true, n) => format!("{n} terminés"),
            (false, n) => format!("{n} completed"),
        });
    }
    div()
        .px(px(28.))
        .pt(px(18.))
        .pb(px(20.))
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(marelle::title(
            marelle::say("Downloads", "Téléchargements"),
            34.,
        ))
        .child(
            div()
                .text_size(px(14.))
                .text_color(hex(marelle::MUTE))
                .child(parts.join(", ")),
        )
        .into_any_element()
}

pub(super) fn hero(hero: Hero, page_w: f32) -> AnyElement {
    let art_w = (page_w * 0.27).clamp(180., 380.);
    let small = |text: String| div().whitespace_nowrap().child(text);
    let panel = div()
        .flex()
        .gap(px(24.))
        .p(px(22.))
        .rounded(px(20.))
        .bg(hex(marelle::PANEL))
        .child(
            div()
                .relative()
                .flex_none()
                .w(px(art_w))
                .min_h(px(210.))
                .rounded(px(14.))
                .overflow_hidden()
                .bg(hex(marelle::RAISED))
                .children(hero.art.map(|art| {
                    img(art)
                        .absolute()
                        .inset_0()
                        .size_full()
                        .rounded(px(14.))
                        .object_fit(ObjectFit::Cover)
                }))
                .child(hero.open),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    marelle::title(hero.title, 28.)
                                        .line_height(relative(1.25))
                                        .truncate(),
                                )
                                .child(
                                    div()
                                        .h(px(20.))
                                        .text_size(px(14.))
                                        .text_color(hex(marelle::MUTE))
                                        .child(hero.note),
                                ),
                        )
                        .children(hero.buttons),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_end()
                        .pt(px(16.))
                        .pb(px(18.))
                        .child(face::bars(hero.history, 84.)),
                )
                .child(face::progress(hero.fraction, 8.))
                .child(
                    div()
                        .pt(px(10.))
                        .flex()
                        .justify_between()
                        .gap(px(12.))
                        .text_size(px(14.))
                        .text_color(hex(marelle::MUTE))
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(marelle::INK))
                                .child(hero.percent),
                        )
                        .child(small(hero.transfer))
                        .child(small(hero.speed))
                        .children(hero.peers.map(small)),
                ),
        );
    div().px(px(28.)).child(panel).into_any_element()
}

/// A list's row: the art, the name over a note, what stands at the end.
pub(super) fn row(
    thumb: AnyElement,
    title: AnyElement,
    note: String,
    progress: Option<(f64, f32, Option<SharedString>)>,
    actions: Vec<AnyElement>,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(16.))
        .h(px(80.))
        .px(px(14.))
        .rounded(px(18.))
        .bg(hex(marelle::PANEL))
        .child(thumb)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(title)
                .child(
                    div()
                        .truncate()
                        .text_size(px(14.))
                        .text_color(hex(marelle::MUTE))
                        .child(note),
                ),
        )
        .children(progress.map(|(value, bar, wait)| {
            div()
                .flex_none()
                .w(px(170.))
                .flex()
                .items_center()
                .gap(px(12.))
                .child(div().flex_1().child(face::progress(bar, 6.)))
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(marelle::INK))
                        .child(wait.unwrap_or_else(|| face::percent(value).into())),
                )
        }))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .children(actions),
        )
        .into_any_element()
}
