//! Dev-OS fork: what a game changes on the machine while it runs, in Big
//! Picture (`/performance/<shop>/<id>`), from the game's menu.

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, ScrollHandle,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use hydra_bp_nav::layout::PERFORMANCE_PAGE_REGION_ID;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use crate::big_picture::components::catalogue_tile::{self, Face};
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::big_picture::theme;
use crate::bilan_face::{self, BIG_PICTURE};
use crate::marelle::{self, say};
use crate::pages::performance::{dial_words, explain};
use crate::services::device_profile::{self, Dial};
use crate::theme::hex;

const SCROLL_ID: &str = "performance-page-scroll";

pub struct PerformancePage {
    scroll: ScrollHandle,
}

fn choice_id(dial: &str, value: Option<u32>) -> String {
    format!("performance-{dial}-{}", value.unwrap_or(0))
}

impl PerformancePage {
    pub fn new() -> Self {
        Self {
            scroll: ScrollHandle::new(),
        }
    }

    pub fn render(
        &mut self,
        shop: &str,
        object_id: &str,
        _: &mut Window,
        _: &mut App,
    ) -> AnyElement {
        let group = crate::app::find_library_game(shop, object_id);
        let title = group
            .as_ref()
            .map(|g| g.game.title().to_string())
            .unwrap_or_default();
        Group::vertical(PERFORMANCE_PAGE_REGION_ID)
            .scope(|| {
                let content = nav::elements::in_scroll(SCROLL_ID, || {
                    let body = match &group {
                        None => vec![bilan_face::message(
                            say(
                                "This game isn’t in the library.",
                                "Ce jeu n’est pas dans la bibliothèque.",
                            ),
                            BIG_PICTURE,
                        )],
                        Some(group) => {
                            let dials = device_profile::dials(&group.game);
                            (0..dials.len()).map(|i| panel(group, &dials, i)).collect()
                        }
                    };
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(18.))
                        .child(marelle::title(title.clone(), 36.).truncate())
                        .child(
                            div()
                                .text_size(px(BIG_PICTURE.small + 1.))
                                .text_color(hex(marelle::MUTE))
                                .child(explain()),
                        )
                        .children(body)
                });
                div()
                    .relative()
                    .size_full()
                    .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
                    .child(
                        div()
                            .id("performance-page")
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

fn panel(group: &hydra_core::library::Presentation, dials: &[Dial], index: usize) -> AnyElement {
    let dial = &dials[index];
    // up and down reach the choice that is on in the next row
    let beside =
        |other: Option<&Dial>| other.map(|d| FocusOverrideTarget::item(choice_id(d.id, d.now)));
    let up = index.checked_sub(1).and_then(|i| beside(dials.get(i)));
    let down = beside(dials.get(index + 1));
    let row = Group::horizontal(format!("performance-{}", dial.id)).scope(|| {
        div()
            .flex()
            .flex_wrap()
            .gap(px(10.))
            .children(dial.choices.iter().map(|(value, words)| {
                let mut overrides = FocusOverrides::new().with(
                    FocusDirection::Down,
                    down.clone().unwrap_or(FocusOverrideTarget::Block),
                );
                if let Some(up) = &up {
                    overrides = overrides.with(FocusDirection::Up, up.clone());
                }
                let (group, id, value) = (group.clone(), dial.id, *value);
                catalogue_tile::choice(
                    &choice_id(id, value),
                    Face::Words(words.clone().into()),
                    dial.now == value,
                    overrides,
                    false,
                    Handler::new(move |_, cx| device_profile::turn(&group, id, value, cx)),
                )
            }))
            .into_any_element()
    });
    div()
        .p(px(26.))
        .rounded(px(18.))
        .bg(hex(marelle::SINK))
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(dial_words(dial, BIG_PICTURE))
        .child(row)
        .into_any_element()
}
