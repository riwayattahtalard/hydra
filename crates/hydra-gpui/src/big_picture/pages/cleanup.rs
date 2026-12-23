//! Dev-OS fork: the disk cleanup in Big Picture (`/cleanup`), from the
//! library: A uninstalls (after a question), X moves to the roomiest drive.

use std::cell::Cell;

use gpui::{
    AnyElement, App, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img,
    prelude::*, px,
};
use hydra_bp_nav::layout::CLEANUP_PAGE_REGION_ID;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use super::library::art;
use crate::big_picture::components::catalogue_tile::{self, Face};
use crate::big_picture::components::filter_panel::ring;
use crate::big_picture::components::vertical_game_card::cover_art;
use crate::big_picture::nav::{
    self, Handler, ItemActions,
    elements::{FocusItem, Group},
};
use crate::big_picture::theme;
use crate::bilan_face::{self, BIG_PICTURE};
use crate::cleanup_face as face;
use crate::marelle::{self, say};
use crate::services::disk_cleanup::{self, Row, SINCE};
use crate::services::game_transfer;
use crate::theme::hex;

const SCROLL_ID: &str = "cleanup-page-scroll";
/// Rows drawn at once: the games that weigh.
const MOST: usize = 60;

pub struct CleanupPage {
    scroll: ScrollHandle,
    looked: bool,
}

thread_local! {
    static SINCE_DAYS: Cell<i64> = const { Cell::new(90) };
}

impl CleanupPage {
    pub fn new() -> Self {
        Self {
            scroll: ScrollHandle::new(),
            looked: false,
        }
    }

    /// The page was left: the next visit looks again.
    pub fn left(&mut self) {
        self.looked = false;
    }

    pub fn render(&mut self, window: &mut Window, cx: &mut App) -> AnyElement {
        if !self.looked {
            self.looked = true;
            disk_cleanup::look(cx);
        }
        let since = SINCE_DAYS.with(Cell::get);
        let rows = disk_cleanup::rows(since);
        let scale = window.scale_factor();
        Group::vertical(CLEANUP_PAGE_REGION_ID)
            .scope(|| {
                let content = nav::elements::in_scroll(SCROLL_ID, || {
                    let choices = SINCE
                        .map(|days| {
                            catalogue_tile::choice(
                                &format!("cleanup-since-{days}"),
                                Face::Words(disk_cleanup::since_label(days).into()),
                                days == since,
                                FocusOverrides::new().with(
                                    FocusDirection::Down,
                                    rows.first().map_or(FocusOverrideTarget::Block, |row| {
                                        FocusOverrideTarget::item(focus_id(row))
                                    }),
                                ),
                                false,
                                Handler::new(move |_, cx| {
                                    SINCE_DAYS.with(|s| s.set(days));
                                    cx.refresh_windows();
                                }),
                            )
                        })
                        .into_iter()
                        .collect();
                    let heading = Group::horizontal("cleanup-choices").scope(|| {
                        catalogue_tile::heading(say("Disk cleanup", "Ménage du disque"), choices)
                            .into_any_element()
                    });
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(18.))
                        .child(heading)
                        .children(face::drives(BIG_PICTURE))
                        .map(|d| {
                            if rows.is_empty() {
                                return d
                                    .child(bilan_face::message(face::nothing(since), BIG_PICTURE));
                            }
                            d.child(
                                div()
                                    .text_size(px(BIG_PICTURE.small + 1.))
                                    .text_color(hex(marelle::MUTE))
                                    .child(face::summary(&rows)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(10.))
                                    .children(rows.iter().take(MOST).map(|r| draw(r, scale))),
                            )
                        })
                });
                div()
                    .relative()
                    .size_full()
                    .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
                    .child(
                        div()
                            .id("cleanup-page")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .px(px(theme::spacing(16.)))
                            .pt(px(16.))
                            .pb(px(44.))
                            .child(content),
                    )
                    .into_any_element()
            })
            .into_any_element()
    }
}

fn focus_id(row: &Row) -> String {
    format!("cleanup-{}", row.key())
}

fn draw(row: &Row, scale: f32) -> AnyElement {
    let id = focus_id(row);
    let game = row.group.game.clone();
    let (w, h) = face::cover_size(BIG_PICTURE);
    let picture = marelle::portrait_url(&game).and_then(|url| match cover_art(&url, w, h, scale) {
        art::Art::Ready { image, .. } => Some(
            img(ImageSource::Render(image))
                .w(px(w))
                .h(px(h))
                .object_fit(ObjectFit::Fill)
                .into_any_element(),
        ),
        _ => None,
    });
    let moving = game_transfer::state(game.shop(), game.object_id());
    let drive = disk_cleanup::destinations(&row.place).into_iter().next();
    let words = match (&moving, &drive) {
        (Some(state), _) => face::moving(*state),
        (None, Some(drive)) => format!("X  {} {}", say("Move to", "Déplacer vers"), drive.label),
        (None, None) => String::new(),
    };
    let end = div()
        .flex_none()
        .w(px(220.))
        .text_right()
        .text_size(px(BIG_PICTURE.small + 1.))
        .text_color(hex(marelle::MUTE))
        .child(words)
        .into_any_element();
    let steam = row.place.steam;
    let busy = moving.is_some();
    let remove = {
        let (game, id) = (game.clone(), id.clone());
        Handler::new(move |_, cx| {
            if busy {
                return;
            }
            if steam {
                // Steam asks by itself
                crate::game::option_actions::request_steam_uninstall(game.object_id(), cx);
                return;
            }
            if let Some(root) = crate::big_picture::root() {
                root.update(cx, |root, cx| root.ask_uninstall(&game, &id, cx));
            }
        })
    };
    let mut actions = ItemActions::default();
    actions.press.x = Some(Handler::new(move |_, cx| {
        if busy {
            game_transfer::cancel(game.shop(), game.object_id());
        } else if let Some(drive) = &drive {
            let title = game.title().to_string();
            disk_cleanup::move_to(&game, &drive.root, cx, move |result, cx| {
                crate::game::transfer_done(&title, result, cx)
            });
        }
    }));
    let focused = nav::is_focus_visible(&id);
    FocusItem::new(id.clone())
        .label(row.group.game.title().to_string())
        .actions(actions)
        .primary(remove.clone())
        .on_click(remove)
        .wrap(
            face::row(row, picture, BIG_PICTURE, end)
                .id(SharedString::from(id))
                .children(focused.then(|| ring(14.))),
        )
        .into_any_element()
}
