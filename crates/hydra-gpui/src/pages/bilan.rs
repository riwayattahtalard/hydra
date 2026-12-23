//! Dev-OS fork: the look back at a month or a year (`/bilan`), from the
//! profile menu. The figures are services/bilan.rs, the drawing bilan_face.rs.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    Render, RenderImage, ScrollWheelEvent, SharedString, StatefulInteractiveElement, Styled,
    StyledImage, Window, div, img, prelude::*, px, svg,
};

use super::home::marelle_view::chip;
use crate::bilan_face::{self, Host, WINDOW};
use crate::components::scroll_area::ScrollArea;
use crate::marelle::{self, say};
use crate::services::bilan::{self, BilanGame, Load, Period};
use crate::theme::hex;

const MARGIN: f32 = 28.;
const WIDEST: f32 = 1280.;

pub struct BilanPage {
    period: Period,
    scroll: ScrollArea,
    images: HashMap<String, Option<Arc<RenderImage>>>,
}

struct Pictures<'a, 'b> {
    page: &'a mut BilanPage,
    cx: &'a mut Context<'b, BilanPage>,
}

impl Host for Pictures<'_, '_> {
    fn picture(&mut self, url: &str, width: f32, height: f32) -> Option<AnyElement> {
        let image = self.page.image(url, self.cx)?;
        Some(
            img(ImageSource::Render(image))
                .w(px(width))
                .h(px(height))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
        )
    }

    fn game(&mut self, id: String, game: &BilanGame, row: gpui::Div) -> AnyElement {
        let path = game.path();
        row.id(SharedString::from(id))
            .cursor_pointer()
            .hover(|s| s.bg(hex(marelle::RAISED)))
            .map(crate::components::focus::keyboard_button)
            .on_click(move |_, _, cx| crate::shell::navigate(&path, cx))
            .into_any_element()
    }
}

impl BilanPage {
    pub fn new(_: &mut Context<Self>) -> Self {
        BilanPage {
            period: Period::current(false),
            scroll: ScrollArea::new(),
            images: HashMap::new(),
        }
    }

    /// The page is shown again: this year, from the top.
    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.go(Period::current(false), cx);
    }

    fn go(&mut self, period: Period, cx: &mut Context<Self>) {
        self.period = period;
        self.scroll.reset();
        cx.notify();
    }

    fn image(&mut self, url: &str, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        if let Some(image) = self.images.get(url) {
            return image.clone();
        }
        self.images.insert(url.to_string(), None);
        let (this, key) = (cx.entity().downgrade(), url.to_string());
        let device = (WINDOW.text * 7.2 * crate::app::scale()).ceil() as u32;
        crate::images::load_max_width(url.to_string(), device, move |image, cx| {
            let _ = this.update(cx, |page, cx| {
                page.images.insert(key, Some(image));
                cx.notify();
            });
        });
        None
    }

    fn header(&self, load: &Load, cx: &mut Context<Self>) -> AnyElement {
        let period = self.period;
        let first = match load {
            Load::Ready(bilan) => bilan.first_day.clone(),
            _ => None,
        };
        let step = |id: &'static str, glyph: &'static str, by: i32, on: bool| {
            div()
                .id(id)
                .size(px(36.))
                .rounded(px(10.))
                .flex()
                .items_center()
                .justify_center()
                .bg(hex(marelle::PANEL))
                .child(
                    svg()
                        .path(crate::assets::icon(glyph))
                        .size(px(16.))
                        .text_color(hex(marelle::INK)),
                )
                .map(|d| {
                    if !on {
                        return d.opacity(0.35);
                    }
                    d.cursor_pointer()
                        .hover(|s| s.bg(hex(marelle::RAISED)))
                        .map(crate::components::focus::keyboard_button)
                        .on_click(cx.listener(move |page: &mut Self, _, _, cx| {
                            page.go(period.step(by), cx)
                        }))
                })
        };
        let previous = step(
            "bilan-previous",
            "chevron-left",
            -1,
            period.has_previous(first.as_deref()),
        );
        let next = step("bilan-next", "chevron-right", 1, period.has_next());
        let scale = |id: &'static str, label: &'static str, monthly: bool| {
            let on = (period.month > 0) == monthly;
            chip(id, label.into(), on).when(!on, |d| {
                d.on_click(
                    cx.listener(move |page: &mut Self, _, _, cx| page.go(period.switch(), cx)),
                )
            })
        };
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(marelle::title(period.title(), 36.).truncate()),
            )
            .child(scale("bilan-year", say("Year", "Année"), false))
            .child(scale("bilan-month", say("Month", "Mois"), true))
            .child(div().w(px(8.)))
            .child(previous)
            .child(next)
            .into_any_element()
    }
}

impl Render for BilanPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let load = bilan::get(self.period, cx);
        let width = (self.scroll.viewport_width() - 2. * MARGIN).clamp(300., WIDEST);
        let header = self.header(&load, cx);
        let period = self.period;
        let body = match &load {
            Load::Loading => bilan_face::message(say("Counting…", "On compte…"), WINDOW),
            Load::Missing(why) => bilan_face::message(why, WINDOW),
            Load::Ready(bilan) => {
                let card = WINDOW.text * 7.2 + WINDOW.gap;
                let fit = ((width - 40. + WINDOW.gap) / card).floor().max(1.) as usize;
                let mut host = Pictures { page: self, cx };
                bilan_face::body(bilan, period, WINDOW, fit, true, &mut host)
            }
        };
        let column = div()
            .w_full()
            .px(px(MARGIN))
            .pt(px(14.))
            .pb(px(MARGIN))
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .w_full()
                    .max_w(px(WIDEST))
                    .flex()
                    .flex_col()
                    .gap(px(20.))
                    .child(header)
                    .child(body),
            );
        if self.scroll.viewport_width() <= 0. {
            window.request_animation_frame();
        }
        let body = self.scroll.render(Instant::now(), window, column);
        div()
            .id("bilan-page")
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
