//! Dev-OS fork: the look back at a month or a year in Big Picture
//! (`/bilan`), from the player's own profile.

use std::cell::Cell;

use gpui::{
    AnyElement, App, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img,
    px,
};
use hydra_bp_nav::layout::BILAN_PAGE_REGION_ID;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use super::library::art;
use crate::big_picture::components::catalogue_tile::{self, Face};
use crate::big_picture::components::filter_panel::ring;
use crate::big_picture::components::vertical_game_card::cover_art;
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group},
};
use crate::big_picture::theme;
use crate::bilan_face::{self, BIG_PICTURE, Host};
use crate::marelle::say;
use crate::services::bilan::{self, BilanGame, Load, Period};

const SCROLL_ID: &str = "bilan-page-scroll";

pub struct BilanPage {
    scroll: ScrollHandle,
}

thread_local! {
    static PERIOD: Cell<Option<Period>> = const { Cell::new(None) };
}

fn go(period: Period) -> Handler {
    Handler::new(move |_, cx| {
        PERIOD.with(|p| p.set(Some(period)));
        cx.refresh_windows();
    })
}

struct Pictures {
    scale: f32,
    /// The first game drawn: up from it, the choices
    first: Option<String>,
}

impl Host for Pictures {
    fn picture(&mut self, url: &str, width: f32, height: f32) -> Option<AnyElement> {
        match cover_art(url, width, height, self.scale) {
            art::Art::Ready { image, .. } => Some(
                img(ImageSource::Render(image))
                    .w(px(width))
                    .h(px(height))
                    .object_fit(ObjectFit::Fill)
                    .into_any_element(),
            ),
            _ => None,
        }
    }

    fn game(&mut self, id: String, game: &BilanGame, row: gpui::Div) -> AnyElement {
        let path = game.path();
        let handler = Handler::new(move |_, cx| {
            crate::big_picture::navigate(&path, cx);
        });
        let focused = nav::is_focus_visible(&id);
        let mut overrides = FocusOverrides::new();
        if self.first.is_none() || self.first.as_ref() == Some(&id) {
            self.first = Some(id.clone());
            overrides.set(
                FocusDirection::Up,
                Some(FocusOverrideTarget::item("bilan-year")),
            );
        }
        FocusItem::new(id.clone())
            .navigation_overrides(overrides)
            .label(game.title.clone())
            .primary(handler.clone())
            .on_click(handler)
            .wrap(
                row.id(SharedString::from(id))
                    .children(focused.then(|| ring(12.))),
            )
            .into_any_element()
    }
}

impl BilanPage {
    pub fn new() -> Self {
        Self {
            scroll: ScrollHandle::new(),
        }
    }

    pub fn render(&mut self, window: &mut Window, cx: &mut App) -> AnyElement {
        let period = PERIOD
            .with(|p| p.get())
            .unwrap_or_else(|| Period::current(false));
        let load = bilan::get(period, cx);
        let first = match &load {
            Load::Ready(bilan) => bilan.first_day.clone(),
            _ => None,
        };
        let side = theme::spacing(16.);
        let width = f32::from(window.viewport_size().width) - 2. * side;
        let scale = window.scale_factor();
        Group::vertical(BILAN_PAGE_REGION_ID)
            .scope(|| {
                let content = nav::elements::in_scroll(SCROLL_ID, || {
                    let below = match &load {
                        Load::Ready(b) if !b.top.is_empty() => Some("bilan-top-0"),
                        Load::Ready(b) if !b.finished.is_empty() => Some("bilan-finished-0"),
                        _ => None,
                    };
                    let choice = |id: &str, face: Face, on: bool, to: Period| {
                        let overrides = FocusOverrides::new().with(
                            FocusDirection::Down,
                            below.map_or(FocusOverrideTarget::Block, FocusOverrideTarget::item),
                        );
                        catalogue_tile::choice(id, face, on, overrides, false, go(to))
                    };
                    let monthly = period.month > 0;
                    let words = |text: &'static str| Face::Words(text.into());
                    let mut choices = vec![
                        choice(
                            "bilan-year",
                            words(say("Year", "Année")),
                            !monthly,
                            if monthly { period.switch() } else { period },
                        ),
                        choice(
                            "bilan-month",
                            words(say("Month", "Mois")),
                            monthly,
                            if monthly { period } else { period.switch() },
                        ),
                    ];
                    // both stay, so the focus never falls off the row
                    let previous = period.has_previous(first.as_deref());
                    let next = period.has_next();
                    choices.push(
                        div()
                            .opacity(if previous { 1. } else { 0.35 })
                            .child(choice(
                                "bilan-previous",
                                words(say("Before", "Avant")),
                                false,
                                if previous { period.step(-1) } else { period },
                            ))
                            .into_any_element(),
                    );
                    choices.push(
                        div()
                            .opacity(if next { 1. } else { 0.35 })
                            .child(choice(
                                "bilan-next",
                                words(say("After", "Après")),
                                false,
                                if next { period.step(1) } else { period },
                            ))
                            .into_any_element(),
                    );
                    let heading = Group::horizontal("bilan-choices").scope(|| {
                        catalogue_tile::heading(period.title(), choices).into_any_element()
                    });
                    let body = match &load {
                        Load::Loading => {
                            bilan_face::message(say("Counting…", "On compte…"), BIG_PICTURE)
                        }
                        Load::Missing(why) => bilan_face::message(why, BIG_PICTURE),
                        Load::Ready(bilan) => {
                            let card = BIG_PICTURE.text * 7.2 + BIG_PICTURE.gap;
                            let fit = ((width - 48. + BIG_PICTURE.gap) / card).floor().max(1.);
                            bilan_face::body(
                                bilan,
                                period,
                                BIG_PICTURE,
                                fit as usize,
                                false,
                                &mut Pictures { scale, first: None },
                            )
                        }
                    };
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(22.))
                        .child(heading)
                        .child(body)
                });
                div()
                    .relative()
                    .size_full()
                    .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
                    .child(
                        div()
                            .id("bilan-page")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .px(px(side))
                            .pt(px(16.))
                            .pb(px(44.))
                            .child(content),
                    )
                    .into_any_element()
            })
            .into_any_element()
    }
}
