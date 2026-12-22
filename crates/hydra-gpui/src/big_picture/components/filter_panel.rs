//! Dev-OS fork: the "Sort and filter" panel that slides over the right of a
//! catalogue, and what it holds: rows that open a list, on/off rows and its
//! buttons. The focus ring sits just outside what it surrounds.

use std::cell::{Cell, RefCell};

use gpui::{
    AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Window, deferred, div, prelude::*, px,
};
use hydra_bp_nav::FocusOverrides;

use super::icon;
use crate::big_picture::nav::{self, Handler, elements::FocusItem};
use crate::big_picture::theme;
use crate::marelle;

const WIDTH: f32 = 412.;

thread_local! {
    static ORDER: Cell<f64> = const { Cell::new(0.) };
    static WANTED: RefCell<Option<(String, u8)>> = const { RefCell::new(None) };
}

/// Starts a list: what is built next is walked in the order it is built,
/// whenever each item first appeared.
pub fn start_order() {
    ORDER.with(|order| order.set(0.));
}

fn next_order() -> f64 {
    ORDER.with(|order| {
        order.set(order.get() + 1.);
        order.get()
    })
}

/// Focuses `id` once the panel has drawn it.
pub fn focus_when_drawn(id: impl Into<String>) {
    WANTED.with(|wanted| *wanted.borrow_mut() = Some((id.into(), 0)));
}

/// Gives the focus [`focus_when_drawn`] asked for; every open panel calls it.
pub fn settle_focus(window: &mut Window) {
    let Some((id, frames)) = WANTED.with(|wanted| wanted.borrow_mut().take()) else {
        return;
    };
    if nav::set_focus(&id, window).is_none() && frames < 10 {
        // drawn by this frame, there for the next one
        WANTED.with(|wanted| *wanted.borrow_mut() = Some((id, frames + 1)));
        window.request_animation_frame();
    }
}

/// The focus ring, 2px off a box whose corners are `radius`.
pub fn ring(radius: f32) -> gpui::Div {
    div()
        .absolute()
        .top(px(-5.))
        .bottom(px(-5.))
        .left(px(-5.))
        .right(px(-5.))
        .rounded(px(radius + 4.))
        .border_3()
        .border_color(theme::ring())
}

/// What darkens the page behind a panel or a dialog, the header included.
/// A press on it runs `close`.
pub fn veil(id: &'static str, close: Handler, child: impl IntoElement) -> AnyElement {
    deferred(
        div()
            .id(id)
            .absolute()
            .top(px(-theme::HEADER_HEIGHT))
            .left_0()
            .right_0()
            .bottom_0()
            .bg(theme::with_alpha(theme::black(1.), 0.62))
            .flex()
            .occlude()
            .on_click(move |_, window, cx| (close.0)(window, cx))
            .child(child),
    )
    .priority(1)
    .into_any_element()
}

/// The panel itself, over its [`veil`].
pub fn panel(
    id: &'static str,
    region: &'static str,
    scroll_id: &'static str,
    scroll: &ScrollHandle,
    close: Handler,
    children: Vec<AnyElement>,
    window: &mut Window,
) -> AnyElement {
    settle_focus(window);
    veil(
        id,
        close,
        div()
            .id("filter-panel-box")
            .ml_auto()
            .relative()
            .w(px(WIDTH))
            .h_full()
            .bg(theme::background())
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(nav::elements::region_probe(region))
            .child(nav::elements::scroll_probe(scroll_id, scroll))
            .child(
                div()
                    .id("filter-panel-list")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(scroll)
                    .px(px(30.))
                    .py(px(34.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .children(children.into_iter().map(|c| div().flex_none().child(c))),
            ),
    )
}

/// A panel's title, which starts its list.
pub fn title(text: impl Into<SharedString>) -> gpui::Div {
    start_order();
    marelle::title(text, 28.).pb(px(8.))
}

fn line(
    id: &str,
    icon_name: &str,
    title: SharedString,
    value: SharedString,
    accent: bool,
    overrides: FocusOverrides,
    handler: Handler,
    trail: Option<AnyElement>,
) -> AnyElement {
    let focused = nav::is_focus_visible(id);
    let pointer = nav::pointer_events();
    FocusItem::new(id.to_string())
        .label(title.to_string())
        .primary(handler.clone())
        .on_click(handler)
        .accept_mouse_in_gamepad_mode()
        .navigation_overrides(overrides)
        .navigation_order(next_order())
        .wrap(
            div()
                .id(SharedString::from(id.to_string()))
                .relative()
                .w_full()
                .min_h(px(58.))
                .px(px(17.))
                .py(px(9.))
                .rounded(px(14.))
                .bg(theme::glass())
                .flex()
                .items_center()
                .gap(px(15.))
                .when(pointer, |d| {
                    d.cursor_pointer().hover(|s| s.bg(theme::glass_strong()))
                })
                .child(icon(
                    icon_name,
                    20.,
                    if accent {
                        theme::accent_teal()
                    } else {
                        theme::text()
                    },
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(16.))
                                .line_height(px(21.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text())
                                .truncate()
                                .child(title),
                        )
                        .when(!value.is_empty(), |d| {
                            d.child(
                                div()
                                    .text_size(px(14.))
                                    .line_height(px(19.))
                                    .text_color(if accent {
                                        theme::accent_teal()
                                    } else {
                                        theme::text_secondary()
                                    })
                                    .truncate()
                                    .child(value),
                            )
                        }),
                )
                .children(trail)
                .when(focused, |d| d.child(ring(14.))),
        )
        .into_any_element()
}

/// A row with its value; `opens` puts the arrow of a row that opens a list.
#[allow(clippy::too_many_arguments)]
pub fn row(
    id: &str,
    icon_name: &str,
    title: impl Into<SharedString>,
    value: impl Into<SharedString>,
    accent: bool,
    opens: bool,
    overrides: FocusOverrides,
    handler: Handler,
) -> AnyElement {
    let arrow =
        opens.then(|| icon("caret-right-bold", 15., theme::text_secondary()).into_any_element());
    line(
        id,
        icon_name,
        title.into(),
        value.into(),
        accent,
        overrides,
        handler,
        arrow,
    )
}

/// An on/off row.
pub fn toggle(
    id: &str,
    icon_name: &str,
    title: impl Into<SharedString>,
    on: bool,
    handler: Handler,
) -> AnyElement {
    let switch = div()
        .w(px(50.))
        .h(px(28.))
        .p(px(3.))
        .flex_none()
        .rounded(px(12.))
        .flex()
        .when(on, |d| d.justify_end().bg(theme::accent_teal()))
        .when(!on, |d| d.bg(crate::theme::hex(marelle::RAISED)))
        .child(div().size(px(22.)).rounded(px(9.)).bg(if on {
            theme::background()
        } else {
            theme::text_secondary()
        }));
    line(
        id,
        icon_name,
        title.into(),
        SharedString::default(),
        false,
        FocusOverrides::new(),
        handler,
        Some(switch.into_any_element()),
    )
}

/// How a [`button`] looks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// The one to press.
    Main,
    Quiet,
    /// Deletes something.
    Danger,
}

/// A 50px button; `wide` fills the width it is given.
pub fn button(
    id: &str,
    label: impl Into<SharedString>,
    icon_name: Option<&str>,
    tone: Tone,
    wide: bool,
    overrides: FocusOverrides,
    handler: Handler,
) -> AnyElement {
    let label: SharedString = label.into();
    let focused = nav::is_focus_visible(id);
    let pointer = nav::pointer_events();
    let (bg, ink) = match tone {
        Tone::Main => (theme::accent_teal(), crate::theme::hex(marelle::ON_ACCENT)),
        Tone::Quiet => (crate::theme::hex(marelle::RAISED), theme::text()),
        Tone::Danger => (
            crate::theme::hex(marelle::RAISED),
            crate::theme::hex(marelle::CORAL),
        ),
    };
    FocusItem::new(id.to_string())
        .label(label.to_string())
        .primary(handler.clone())
        .on_click(handler)
        .accept_mouse_in_gamepad_mode()
        .navigation_overrides(overrides)
        .navigation_order(next_order())
        .wrap(
            div()
                .id(SharedString::from(id.to_string()))
                .relative()
                .h(px(50.))
                .px(px(22.))
                .rounded(px(14.))
                .bg(bg)
                .text_color(ink)
                .flex()
                .items_center()
                .gap(px(11.))
                .whitespace_nowrap()
                .map(|d| {
                    if wide {
                        d.w_full().justify_center()
                    } else {
                        d.flex_none()
                    }
                })
                .when(pointer, |d| d.cursor_pointer().hover(|s| s.opacity(0.92)))
                .children(icon_name.map(|name| icon(name, 19., ink)))
                .child(
                    div()
                        .text_size(px(16.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(label),
                )
                .when(focused, |d| d.child(ring(14.))),
        )
        .into_any_element()
}
