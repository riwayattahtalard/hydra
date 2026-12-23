//! Dev-OS fork: what the three catalogues (PC games, emulation, recomps)
//! share: a choice of the line at the top, and a cover with its two lines.

use std::sync::Arc;

use gpui::{
    AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderImage, Rgba,
    SharedString, Styled, div, prelude::*, px,
};
use hydra_bp_nav::FocusOverrides;

use super::filter_panel::ring;
use super::icon;
use crate::big_picture::nav::{self, Handler, elements::FocusItem};
use crate::big_picture::theme;
use crate::marelle;

/// How many covers a row holds in a window `width` wide.
pub fn columns(width: f32) -> usize {
    match width {
        w if w >= 1160. => 7,
        w if w >= 920. => 5,
        w if w >= 680. => 4,
        _ => 3,
    }
}

/// The gap between two covers of a row.
pub const GAP: f32 = 18.;

/// A cover's size, `columns` of them filling `width`: a whole number of
/// device pixels, or rounding pushes the last one down.
pub fn cover_size(width: f32, columns: usize, scale: f32) -> (f32, f32) {
    let exact = (width - (columns.saturating_sub(1) as f32) * GAP) / columns as f32;
    let w = (exact * scale).floor() / scale;
    (w, (w * 4. / 3.).round())
}

/// What a choice shows.
pub enum Face {
    Words(SharedString),
    /// An icon alone; the words are for screen readers.
    Icon(&'static str, SharedString),
}

/// A choice of the line at the top: white when on, plum otherwise.
pub fn choice(
    id: &str,
    face: Face,
    active: bool,
    overrides: FocusOverrides,
    suppress_auto_scroll: bool,
    handler: Handler,
) -> AnyElement {
    let focused = nav::is_focus_visible(id);
    let pointer = nav::pointer_events();
    let ink = if active {
        theme::background()
    } else {
        theme::text()
    };
    let body = div()
        .id(SharedString::from(id.to_string()))
        .relative()
        .h(px(40.))
        .rounded(px(11.))
        .bg(if active {
            theme::primary()
        } else {
            theme::glass()
        })
        .text_color(ink)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .whitespace_nowrap()
        .when(pointer, |d| d.cursor_pointer().hover(|s| s.opacity(0.92)));
    let (label, body) = match face {
        Face::Words(words) => (
            words.clone(),
            body.px(px(15.)).child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(words),
            ),
        ),
        Face::Icon(glyph, words) => (words, body.w(px(44.)).child(icon(glyph, 19., ink))),
    };
    FocusItem::new(id.to_string())
        .label(label.to_string())
        .primary(handler.clone())
        .on_click(handler)
        .accept_mouse_in_gamepad_mode()
        .suppress_auto_scroll(suppress_auto_scroll)
        .navigation_overrides(overrides)
        .wrap(body.when(focused, |d| d.child(ring(11.))))
        .into_any_element()
}

/// The title of a catalogue, its choices at the other end of the line.
pub fn heading(title: impl Into<SharedString>, choices: Vec<AnyElement>) -> gpui::Div {
    div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(14.))
        .child(marelle::title(title, 36.))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(10.))
                .children(choices),
        )
}

/// A cover, its badge, and the two lines under it.
pub fn cover(
    id: &str,
    (width, height): (f32, f32),
    image: Option<Arc<RenderImage>>,
    badge: Option<(&'static str, Rgba, Rgba)>,
    name: impl Into<SharedString>,
    line: impl Into<SharedString>,
) -> gpui::Stateful<gpui::Div> {
    cover_or(id, (width, height), image, None, badge, name, line)
}

/// [`cover`], with `art` drawn in place of the picture (an emulator's).
pub fn cover_or(
    id: &str,
    (width, height): (f32, f32),
    image: Option<Arc<RenderImage>>,
    art: Option<gpui::Div>,
    badge: Option<(&'static str, Rgba, Rgba)>,
    name: impl Into<SharedString>,
    line: impl Into<SharedString>,
) -> gpui::Stateful<gpui::Div> {
    let focused = nav::is_focus_visible(id);
    let empty = image.is_none() && art.is_none();
    div()
        .id(SharedString::from(id.to_string()))
        .w(px(width))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(8.))
        .when(nav::pointer_events(), |d| d.cursor_pointer())
        .child(
            div()
                .relative()
                .w(px(width))
                .h(px(height))
                .child(
                    div()
                        .size_full()
                        .rounded(px(14.))
                        .overflow_hidden()
                        .bg(theme::glass())
                        .flex()
                        .items_center()
                        .justify_center()
                        .children(
                            image.map(|image| crate::components::cover::cover_rounded(image, 14.)),
                        )
                        .children(art)
                        .when(empty, |d| {
                            d.child(marelle::mark(44., crate::theme::hex(marelle::RAISED)))
                        }),
                )
                .children(badge.map(|(label, color, ink)| {
                    div()
                        .absolute()
                        .top(px(9.))
                        .left(px(9.))
                        .child(marelle::tag(label, color, ink, 12.))
                }))
                .when(focused, |d| d.child(ring(14.))),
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
                        .text_color(theme::text())
                        .truncate()
                        .child(name.into()),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(18.))
                        .text_color(theme::text_secondary())
                        .truncate()
                        .child(line.into()),
                ),
        )
}
