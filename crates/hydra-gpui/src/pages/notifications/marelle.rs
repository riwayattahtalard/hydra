//! Dev-OS fork: the notifications as Marelle draws them: a title with how
//! many are new, then full-width panels with a round-cornered icon, the
//! text, the time and what to do at the right.

use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*, px, svg,
};

use super::NotificationsPage;
use crate::app::tr;
use crate::assets::icon;
use crate::components::{ButtonTheme, button};
use crate::marelle::{self, say};
use crate::pages::home::marelle_view::chip;
use crate::theme::hex;

pub(super) const SIDE: f32 = 28.;

pub(super) fn on() -> bool {
    crate::custom_theme::current().is_none()
}

/// A row, ready to place.
pub(super) struct Entry {
    pub key: String,
    pub icon: AnyElement,
    pub title: String,
    pub line: String,
    pub time: String,
    pub unread: bool,
    pub friend_request: bool,
    /// Opening it goes somewhere.
    pub leads: bool,
    pub opacity: f32,
    pub shift: f32,
}

/// Does `action` on the notification `key`, its row left alone.
fn on_key(
    key: &str,
    action: fn(&mut NotificationsPage, &str, &mut Context<NotificationsPage>),
    cx: &mut Context<NotificationsPage>,
) -> impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + use<> {
    let (page, key) = (cx.entity().downgrade(), key.to_string());
    move |_, _, cx| {
        cx.stop_propagation();
        let _ = page.update(cx, |page, cx| action(page, &key, cx));
    }
}

impl NotificationsPage {
    pub(super) fn marelle_header(
        &self,
        unread: usize,
        mark_disabled: bool,
        clear_disabled: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let line = match (marelle::french(), unread) {
            (true, 0) => "Rien de nouveau".to_string(),
            (true, 1) => "1 nouvelle".to_string(),
            (true, n) => format!("{n} nouvelles"),
            (false, 0) => "Nothing new".to_string(),
            (false, n) => format!("{n} new"),
        };
        div()
            .flex()
            .flex_wrap()
            .items_end()
            .justify_between()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(marelle::title("Notifications", 36.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .text_color(hex(marelle::MUTE))
                            .child(line),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .children(
                        [
                            ("all", "notifications_page.filter_all"),
                            ("unread", "notifications_page.filter_unread"),
                        ]
                        .map(|(filter, key)| {
                            chip(
                                SharedString::from(format!("notifications-{filter}")),
                                tr(key),
                                self.filter == filter,
                            )
                            .on_click(
                                cx.listener(move |page, _, _, cx| page.set_filter(filter, cx)),
                            )
                        }),
                    )
                    .child(div().w(px(8.)))
                    .child(
                        button("mark-all-read", ButtonTheme::Outline)
                            .disabled(mark_disabled)
                            .label(tr("notifications_page.mark_all_as_read"))
                            .on_click(cx.listener(|page, _, _, cx| page.mark_all_read(cx))),
                    )
                    .child(
                        button("clear-all", ButtonTheme::Outline)
                            .disabled(clear_disabled)
                            .label(tr("notifications_page.clear_all"))
                            .on_click(cx.listener(|page, _, _, cx| page.clear_all(cx))),
                    ),
            )
    }

    pub(super) fn marelle_row(&self, entry: Entry, cx: &mut Context<Self>) -> AnyElement {
        let key = entry.key;
        let hover_key = key.clone();
        div()
            .id(SharedString::from(format!("notification-{key}")))
            .min_h(px(84.))
            .px(px(20.))
            .py(px(16.))
            .rounded(px(18.))
            .bg(hex(marelle::PANEL))
            .hover(|s| s.bg(hex(marelle::RAISED)))
            .when(entry.opacity < 0.999, |d| d.opacity(entry.opacity.max(0.)))
            .relative()
            .left(px(entry.shift))
            .flex()
            .items_center()
            .gap(px(16.))
            .cursor_pointer()
            .map(crate::components::focus::keyboard_button)
            .on_hover(cx.listener(move |page: &mut Self, over: &bool, _, cx| {
                if *over {
                    page.hovered = Some(hover_key.clone());
                } else if page.hovered.as_deref() == Some(hover_key.as_str()) {
                    page.hovered = None;
                }
                cx.notify();
            }))
            .on_click(on_key(&key, Self::open, cx))
            .child(entry.icon)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(16.))
                            .line_height(px(22.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(marelle::INK))
                            .child(entry.title),
                    )
                    .when(!entry.line.is_empty(), |d| {
                        d.child(
                            div()
                                .truncate()
                                .text_size(px(14.))
                                .line_height(px(19.))
                                .text_color(hex(marelle::MUTE))
                                .child(entry.line),
                        )
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(14.))
                    .text_color(hex(if entry.unread {
                        marelle::INK
                    } else {
                        marelle::MUTE
                    }))
                    .child(entry.time),
            )
            .when(entry.friend_request, |d| {
                d.child(
                    button(
                        SharedString::from(format!("accept-{key}")),
                        ButtonTheme::Primary,
                    )
                    .label(tr("notifications_page.accept"))
                    .on_click(on_key(
                        &key,
                        |page, key, cx| page.friend_request(key, "ACCEPTED", cx),
                        cx,
                    )),
                )
                .child(
                    button(
                        SharedString::from(format!("refuse-{key}")),
                        ButtonTheme::Outline,
                    )
                    .label(tr("notifications_page.refuse"))
                    .on_click(on_key(
                        &key,
                        |page, key, cx| page.friend_request(key, "REFUSED", cx),
                        cx,
                    )),
                )
            })
            .when(!entry.friend_request, |d| {
                d.when(entry.leads, |d| {
                    d.child(
                        button(
                            SharedString::from(format!("open-{key}")),
                            ButtonTheme::Outline,
                        )
                        .label(say("See", "Voir"))
                        .on_click(on_key(&key, Self::open, cx)),
                    )
                })
                .child(crate::components::title_tip::title(
                    div()
                        .id(SharedString::from(format!("dismiss-{key}")))
                        .size(px(36.))
                        .flex_none()
                        .rounded(px(10.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .hover(|s| s.bg(hex(marelle::RAISED_HOVER)))
                        .on_click(on_key(&key, Self::dismiss, cx))
                        .child(
                            svg()
                                .path(icon("x"))
                                .size(px(16.))
                                .text_color(hex(marelle::MUTE)),
                        ),
                    tr("notifications_page.dismiss"),
                ))
            })
            .into_any_element()
    }
}
