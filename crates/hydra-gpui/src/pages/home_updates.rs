//! Dev-OS fork: the home page's "Updates ready": the ports and emulators
//! that have a newer release (services/port_updates.rs). Nothing is drawn
//! while everything is up to date.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    RenderImage, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::*, px,
};

use crate::components::{ButtonTheme, button};
use crate::marelle::{self, Kind, say};
use crate::services::port_updates::{self, State, Update};
use crate::theme::{self, hex};

/// The cards shown before "and more".
const SHOWN: usize = 6;
const ICON: f32 = 52.;

pub struct HomeUpdates {
    images: HashMap<String, Option<Arc<RenderImage>>>,
    _observe: Option<Subscription>,
}

impl HomeUpdates {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut section = HomeUpdates {
            images: HashMap::new(),
            _observe: port_updates::entity(cx).map(|updates| {
                cx.observe(&updates, |section: &mut Self, _, cx| {
                    section.request_images(cx);
                    cx.notify();
                })
            }),
        };
        section.request_images(cx);
        section
    }

    fn request_images(&mut self, cx: &mut Context<Self>) {
        let Some(updates) = port_updates::entity(cx) else {
            return;
        };
        let urls: Vec<String> = updates
            .read(cx)
            .items
            .iter()
            .take(SHOWN)
            .filter_map(|i| i.icon.clone())
            .filter(|url| !self.images.contains_key(url))
            .collect();
        for url in urls {
            self.images.insert(url.clone(), None);
            let this = cx.entity().downgrade();
            let key = url.clone();
            let width = (ICON * crate::app::scale()).ceil() as u32;
            crate::images::load_max_width(url, width, move |image, cx| {
                let _ = this.update(cx, |section, cx| {
                    section.images.insert(key, Some(image));
                    cx.notify();
                });
            });
        }
    }

    fn card(&self, update: &Update) -> AnyElement {
        let image = update
            .icon
            .as_ref()
            .and_then(|url| self.images.get(url).cloned().flatten());
        let kind = if update.is_emulator() {
            Kind::Emulation
        } else {
            Kind::Recomp
        };
        let line = update.line();
        let failed = matches!(update.state, State::Failed(_));
        let busy = matches!(update.state, State::Waiting | State::Working(_));
        let (slug, path) = (update.slug.clone(), update.path());
        let open = path.clone();
        let state = update.state.clone();
        div()
            .id(SharedString::from(format!("home-update-{}", update.slug)))
            .w(px(super::home::marelle_view::tile_width(300., 12.)))
            .p(px(12.))
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded(px(14.))
            .bg(hex(marelle::PANEL))
            .cursor_pointer()
            .hover(|s| s.bg(hex(marelle::RAISED)))
            .on_click(move |_, _, cx| crate::shell::navigate(&open, cx))
            .child(
                div()
                    .size(px(ICON))
                    .flex_none()
                    .rounded(px(11.))
                    .overflow_hidden()
                    .bg(hex(theme::SURFACE_ELEVATED))
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|d| match image {
                        Some(image) => d.child(crate::components::cover::cover_rounded(image, 11.)),
                        None => d.child(marelle::mark(26., kind.color())),
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(15.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(marelle::INK))
                            .truncate()
                            .child(SharedString::from(update.name.clone())),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(18.))
                            .text_color(hex(if failed {
                                marelle::CORAL
                            } else {
                                marelle::MUTE
                            }))
                            .truncate()
                            .child(SharedString::from(line)),
                    ),
            )
            .child(
                button(
                    SharedString::from(format!("home-update-go-{}", update.slug)),
                    ButtonTheme::Outline,
                )
                .small(true)
                .label(port_updates::action_label(&update.state))
                .disabled(busy)
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    match state {
                        State::Elsewhere => crate::shell::navigate(&path, cx),
                        State::Launcher => port_updates::open_launcher(&slug, cx),
                        State::Copy(_) => port_updates::pick_copy(&slug, cx),
                        State::Building(_) => port_updates::stop_build(&slug),
                        _ => port_updates::start(&slug, cx),
                    }
                }),
            )
            .into_any_element()
    }
}

impl Render for HomeUpdates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(updates) = port_updates::entity(cx) else {
            return div();
        };
        let updates = updates.read(cx);
        if updates.items.is_empty() {
            return div();
        }
        let (ready, more) = (updates.ready(), updates.items.len().saturating_sub(SHOWN));
        let cards: Vec<AnyElement> = updates
            .items
            .iter()
            .take(SHOWN)
            .map(|item| self.card(item))
            .collect();
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(marelle::title(
                        say("Updates ready", "Mises à jour prêtes"),
                        24.,
                    ))
                    .when(ready > 1, |d| {
                        d.child(
                            button("home-update-all", ButtonTheme::Primary)
                                .small(true)
                                .label(say("Update all", "Tout mettre à jour"))
                                .on_click(|_, _, cx| port_updates::start_all(cx)),
                        )
                    }),
            )
            .child(div().flex().flex_wrap().gap(px(12.)).children(cards))
            .when(more > 0, |d| {
                d.child(
                    div()
                        .id("home-update-more")
                        .cursor_pointer()
                        .text_size(px(14.))
                        .text_color(hex(marelle::MUTE))
                        .hover(|s| s.text_color(hex(marelle::INK)))
                        .on_click(|_, _, cx| crate::shell::navigate("/recomp-catalog", cx))
                        .child(SharedString::from(if marelle::french() {
                            format!("et {more} de plus dans les recomps")
                        } else {
                            format!("and {more} more in the recomps")
                        })),
                )
            })
    }
}
