//! Dev-OS fork: the disk cleanup (`/cleanup`), from the library's header.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Bounds, Context, ImageSource, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, Pixels, Render, RenderImage, ScrollWheelEvent, SharedString,
    StatefulInteractiveElement, Styled, StyledImage, Window, canvas, div, img, prelude::*, px,
};

use super::home::marelle_view::chip;
use crate::bilan_face::{self, WINDOW};
use crate::cleanup_face as face;
use crate::components::dropdown::{self, Align, Item};
use crate::components::scroll_area::ScrollArea;
use crate::components::{ButtonTheme, button};
use crate::marelle::{self, say};
use crate::services::disk_cleanup::{self, Row, SINCE};
use crate::services::game_transfer;
use crate::theme::hex;

const MARGIN: f32 = 28.;
/// Rows drawn at once; the rest comes with "show more".
const PAGE: usize = 40;

type Anchor = Rc<Cell<Option<Bounds<Pixels>>>>;

pub struct CleanupPage {
    since: i64,
    shown: usize,
    scroll: ScrollArea,
    images: HashMap<String, Option<Arc<RenderImage>>>,
    anchors: HashMap<String, Anchor>,
}

/// The menu's ids are static.
const LETTERS: [&str; 26] = [
    "A:\\", "B:\\", "C:\\", "D:\\", "E:\\", "F:\\", "G:\\", "H:\\", "I:\\", "J:\\", "K:\\", "L:\\",
    "M:\\", "N:\\", "O:\\", "P:\\", "Q:\\", "R:\\", "S:\\", "T:\\", "U:\\", "V:\\", "W:\\", "X:\\",
    "Y:\\", "Z:\\",
];

impl CleanupPage {
    pub fn new(_: &mut Context<Self>) -> Self {
        CleanupPage {
            since: 90,
            shown: PAGE,
            scroll: ScrollArea::new(),
            images: HashMap::new(),
            anchors: HashMap::new(),
        }
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.scroll.reset();
        self.shown = PAGE;
        disk_cleanup::look(cx);
        cx.notify();
    }

    fn image(&mut self, url: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (w, h) = face::cover_size(WINDOW);
        if !self.images.contains_key(url) {
            self.images.insert(url.to_string(), None);
            let (this, key) = (cx.entity().downgrade(), url.to_string());
            // wide art is cropped to the cover: loaded larger than the box
            let device = (w * 3. * crate::app::scale()).ceil() as u32;
            crate::images::load_max_width(url.to_string(), device, move |image, cx| {
                let _ = this.update(cx, |page, cx| {
                    page.images.insert(key, Some(image));
                    cx.notify();
                });
            });
        }
        let image = self.images.get(url)?.clone()?;
        Some(
            img(ImageSource::Render(image))
                .w(px(w))
                .h(px(h))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
        )
    }

    fn buttons(&mut self, row: &Row) -> AnyElement {
        let key = row.key();
        let game = row.group.game.clone();
        let line = div().flex_none().flex().items_center().gap(px(8.));
        let id = |what: &str| SharedString::from(format!("cleanup-{what}-{key}"));
        if let Some(state) = game_transfer::state(game.shop(), game.object_id()) {
            return line
                .child(
                    div()
                        .text_size(px(WINDOW.small + 1.))
                        .text_color(hex(marelle::MUTE))
                        .child(face::moving(state)),
                )
                .child(
                    button(id("cancel"), ButtonTheme::Outline)
                        .label(say("Cancel", "Annuler"))
                        .on_click(move |_, _, _| {
                            game_transfer::cancel(game.shop(), game.object_id())
                        }),
                )
                .into_any_element();
        }
        if crate::services::deleting::is_deleting(&key) {
            return line
                .child(say("Removing…", "Suppression…"))
                .text_color(hex(marelle::MUTE))
                .into_any_element();
        }
        let drives = disk_cleanup::destinations(&row.place);
        let group = row.group.clone();
        let anchor = self.anchors.entry(key.clone()).or_default().clone();
        let measured = anchor.clone();
        line.when(!drives.is_empty(), |d| {
            d.child(
                div()
                    .relative()
                    .child(
                        canvas(move |b, _, _| measured.set(Some(b)), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .child(
                        button(id("move"), ButtonTheme::Outline)
                            .label(say("Move", "Déplacer"))
                            .on_click(move |_, _, cx| {
                                let Some(anchor) = anchor.get() else { return };
                                let items = drives
                                    .iter()
                                    .filter_map(|drive| {
                                        let letter = LETTERS.iter().find(|l| **l == drive.root)?;
                                        let free = crate::downloads_face::size(drive.free as f64);
                                        Some(Item::new(
                                            letter,
                                            format!(
                                                "{} ({free} {})",
                                                drive.label,
                                                say("free", "libres")
                                            ),
                                            "folder",
                                        ))
                                    })
                                    .collect();
                                let game = game.clone();
                                dropdown::show(
                                    items,
                                    anchor,
                                    Align::End,
                                    move |root, _, cx| move_to(&game, root, cx),
                                    cx,
                                );
                            }),
                    ),
            )
        })
        .child(
            button(id("remove"), ButtonTheme::Danger)
                .label(say("Uninstall", "Désinstaller"))
                .on_click(move |_, _, cx| crate::services::game_menu::ask_remove_files(&group, cx)),
        )
        .into_any_element()
    }

    fn header(&self, rows: &[Row], cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(260.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(marelle::title(say("Disk cleanup", "Ménage du disque"), 36.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .line_height(px(20.))
                            .text_color(hex(marelle::MUTE))
                            .child(face::summary(rows)),
                    ),
            )
            .children(SINCE.map(|days| {
                chip(
                    ("cleanup-since", days as usize),
                    disk_cleanup::since_label(days).into(),
                    self.since == days,
                )
                .on_click(cx.listener(move |page: &mut Self, _, _, cx| {
                    page.since = days;
                    page.shown = PAGE;
                    cx.notify();
                }))
            }))
            .into_any_element()
    }
}

fn move_to(game: &hydra_core::library::LibraryGame, root: &str, cx: &mut gpui::App) {
    let title = game.title().to_string();
    disk_cleanup::move_to(game, root, cx, move |result, cx| {
        crate::game::transfer_done(&title, result, cx)
    });
}

impl Render for CleanupPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = disk_cleanup::rows(self.since);
        let header = self.header(&rows, cx);
        let more = rows.len() > self.shown;
        let list: Vec<AnyElement> = rows
            .iter()
            .take(self.shown)
            .map(|row| {
                let game = &row.group.game;
                let cover = marelle::portrait_url(game).and_then(|url| self.image(&url, cx));
                let end = self.buttons(row);
                face::row(row, cover, WINDOW, end).into_any_element()
            })
            .collect();
        let column = div()
            .w_full()
            .px(px(MARGIN))
            .pt(px(14.))
            .pb(px(MARGIN))
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(header)
            .children(face::drives(WINDOW))
            .map(|d| {
                if list.is_empty() {
                    d.child(bilan_face::message(face::nothing(self.since), WINDOW))
                } else {
                    d.child(div().flex().flex_col().gap(px(8.)).children(list))
                }
            })
            .when(more, |d| {
                d.child(
                    div().flex().justify_center().child(
                        button("cleanup-more", ButtonTheme::Outline)
                            .label(say("Show more", "Afficher la suite"))
                            .on_click(cx.listener(|page: &mut Self, _, _, cx| {
                                page.shown += PAGE;
                                cx.notify();
                            })),
                    ),
                )
            });
        let body = self.scroll.render(Instant::now(), window, column);
        div()
            .id("cleanup-page")
            .size_full()
            .on_scroll_wheel(
                cx.listener(|page: &mut Self, event: &ScrollWheelEvent, _, cx| {
                    if page.scroll.wheel(event) {
                        cx.notify();
                    }
                }),
            )
            .child(body)
    }
}
