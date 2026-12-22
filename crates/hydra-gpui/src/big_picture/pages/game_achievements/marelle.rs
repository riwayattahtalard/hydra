//! Dev-OS fork: Marelle's achievements in Big Picture: the game's art under
//! a dome with how many are done on the left, the list on the right.

use gpui::{
    AnyElement, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    ScrollHandle, StatefulInteractiveElement, Styled, StyledImage, Window, div, img, prelude::*,
    px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use super::super::library::art::{self, Made};
use super::{SCROLL_ID, SEARCH_ID, SUMMARY_ID, bar};
use crate::big_picture::nav::{self, elements::FocusItem};
use crate::big_picture::theme;
use crate::marelle::{self, say};
use crate::theme::hex;

/// The left column, and where the list starts.
const SIDE: f32 = 64.;
const ART: (f32, f32) = (320., 270.);
const LIST_LEFT: f32 = SIDE + ART.0 + 40.;
/// Between two rows.
const ROW_GAP: f32 = 10.;

pub(super) fn on() -> bool {
    crate::custom_theme::current().is_none()
}

pub(super) fn row_gap() -> f32 {
    if on() { ROW_GAP } else { super::GAP }
}

/// The game's art, "32 sur 50", the bar and what is left. The page opens on
/// it; its ring waits for a direction.
pub(super) fn summary(
    art_src: &str,
    title: &str,
    unlocked: usize,
    total: usize,
    progress: f32,
    has_navigated: bool,
    window: &mut Window,
) -> AnyElement {
    let scale = window.scale_factor();
    let (w, h) = (
        (ART.0 * scale).round() as u32,
        (ART.1 * scale).round() as u32,
    );
    let picture = (!art_src.is_empty()).then(|| {
        art::picture(
            &format!("bp-ach-dome:{w}x{h}:{art_src}"),
            art_src,
            move |image| Made::from(art::cover_fill(&image, w, h)),
        )
    });
    let left = total.saturating_sub(unlocked);
    let line = match (marelle::french(), total, left) {
        (true, 0, _) => "Aucun succès connu pour ce jeu".to_string(),
        (true, _, 0) => "Tout est débloqué".to_string(),
        (true, _, n) => format!("Encore {n} pour tout débloquer"),
        (false, 0, _) => "No known achievements for this game".to_string(),
        (false, _, 0) => "Everything is unlocked".to_string(),
        (false, _, n) => format!("{n} left to unlock"),
    };
    let dome = |d: gpui::Div| marelle::dome(d, ART.0, 22.);
    let search = || FocusOverrideTarget::item(SEARCH_ID);
    let focused = nav::is_focus_visible(SUMMARY_ID) && has_navigated;
    FocusItem::new(SUMMARY_ID)
        .steal_focus_on_appear(true)
        .suppress_auto_scroll(true)
        .actions(nav::ItemActions {
            primary: hydra_bp_nav::item_actions::FocusItemPrimaryAction::Off,
            ..Default::default()
        })
        .navigation_overrides(
            FocusOverrides::new()
                .with(FocusDirection::Up, FocusOverrideTarget::Block)
                .with(FocusDirection::Right, search())
                .with(FocusDirection::Down, search()),
        )
        .wrap(
            div()
                .id(SUMMARY_ID)
                .absolute()
                .left(px(SIDE))
                .top(px(theme::HEADER_HEIGHT + 24.))
                .w(px(ART.0))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    dome(div())
                        .relative()
                        .w(px(ART.0))
                        .h(px(ART.1))
                        .flex_none()
                        .bg(hex(marelle::PANEL))
                        .children(picture.and_then(|p| p.image()).map(|image| {
                            marelle::dome(
                                img(ImageSource::Render(image))
                                    .size_full()
                                    .object_fit(ObjectFit::Fill),
                                ART.0,
                                22.,
                            )
                        }))
                        .when(focused, |d| {
                            d.child(
                                marelle::dome(div(), ART.0 + 12., 28.)
                                    .absolute()
                                    .left(px(-6.))
                                    .top(px(-6.))
                                    .w(px(ART.0 + 12.))
                                    .h(px(ART.1 + 12.))
                                    .border_3()
                                    .border_color(theme::ring()),
                            )
                        }),
                )
                .child(
                    div()
                        .mt(px(6.))
                        .truncate()
                        .text_size(px(16.))
                        .line_height(px(22.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(marelle::MUTE))
                        .child(title.to_string()),
                )
                .child(marelle::title(
                    format!("{unlocked} {} {total}", say("of", "sur")),
                    38.,
                ))
                .child(bar(None, progress))
                .child(
                    div()
                        .text_size(px(15.))
                        .line_height(px(20.))
                        .text_color(hex(marelle::MUTE))
                        .child(line),
                ),
        )
        .into_any_element()
}

/// The page: `summary` standing still, `list` scrolling beside it.
pub(super) fn page(summary: AnyElement, list: AnyElement, scroll: &ScrollHandle) -> AnyElement {
    div()
        .absolute()
        .top(px(-theme::HEADER_HEIGHT))
        .left_0()
        .right_0()
        .bottom_0()
        .bg(theme::background())
        .child(summary)
        .child(
            div()
                .id("scroll-area-page")
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(LIST_LEFT - 12.))
                .right_0()
                .child(nav::elements::scroll_probe(SCROLL_ID, scroll))
                .child(
                    div()
                        .id("game-achievements-scroll")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(scroll)
                        .child(
                            div()
                                .pl(px(12.))
                                .pr(px(SIDE))
                                .pt(px(theme::HEADER_HEIGHT + 24.))
                                .pb(px(64.))
                                .child(list),
                        ),
                ),
        )
        .into_any_element()
}
