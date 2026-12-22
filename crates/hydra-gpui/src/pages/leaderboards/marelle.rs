//! Dev-OS fork: Marelle's leaderboards: the week's title with the scope as
//! chips, the boards in a rounded panel, the first three players on a
//! podium, what the viewer's race asks for, then everyone else with a bar.

use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*, px, relative,
};
use hydra_core::rival;

use super::board::{RowLook, report_button, you_pill};
use super::{LeaderboardsPage, Pic, SCOPES, rival_value};
use crate::app::{self, tr};
use crate::marelle::{self, say};
use crate::nav::NavEvent;
use crate::theme::hex;

/// Whether the page wears Marelle's layout (a custom CSS theme keeps
/// upstream's).
pub(super) fn on() -> bool {
    crate::custom_theme::current().is_none()
}

/// The podium's places.
pub(super) const STEPS: usize = 3;
/// A podium column at its widest.
const STEP_WIDTH: f32 = 230.;
const FACE: f32 = 76.;

/// A text's color, on the citron row or not.
pub(super) fn ink(chosen: bool, color: u32) -> Rgba {
    hex(if chosen { marelle::ON_ACCENT } else { color })
}

/// The race picture's corners.
pub(super) fn art_radius() -> f32 {
    if on() { 18. } else { 4. }
}

/// The boards' list.
pub(super) fn rail(d: Div) -> Div {
    d.ml(px(28.))
        .mb(px(28.))
        .w(px(super::RAIL_WIDTH - 28.))
        .self_start()
        .px(px(12.))
        .pt(px(16.))
        .pb(px(12.))
        .rounded(px(18.))
        .bg(hex(marelle::PANEL))
}

pub(super) fn panel(d: Div) -> Div {
    d.px(px(22.))
        .py(px(14.))
        .rounded(px(18.))
        .bg(hex(marelle::PANEL))
}

/// Whether the list opens with a whole podium.
pub(super) fn podium_ready(rows: &[rival::Row]) -> bool {
    on() && rows.len() >= STEPS && rows[STEPS - 1].entry.rank <= STEPS as u32
}

pub(super) fn board(
    steps: AnyElement,
    race: AnyElement,
    ranking: Option<AnyElement>,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(18.))
        .child(steps)
        .child(div().rounded(px(18.)).bg(hex(marelle::PANEL)).child(race))
        .children(ranking)
        .into_any_element()
}

/// The viewer's race in a line: how far, what it takes, who follows.
pub(super) fn race_card(
    gap: String,
    side: String,
    callout: Option<Div>,
    chaser: Option<gpui::StyledText>,
) -> AnyElement {
    div()
        .px(px(22.))
        .py(px(16.))
        .flex()
        .items_center()
        .gap(px(24.))
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .child(marelle::title(gap, 28.).whitespace_nowrap())
                .child(
                    div()
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .text_color(hex(marelle::MUTE))
                        .child(side),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.))
                .children(callout)
                .children(chaser.map(|line| {
                    div()
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .text_color(hex(marelle::MUTE))
                        .child(line)
                })),
        )
        .into_any_element()
}

impl LeaderboardsPage {
    pub(super) fn marelle_header(
        &mut self,
        week: String,
        resets: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scope = self.scope.clone();
        div()
            .px(px(28.))
            .pt(px(14.))
            .pb(px(22.))
            .flex()
            .items_center()
            .gap(px(16.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(marelle::title(
                        say("The race of the week", "La course de la semaine"),
                        36.,
                    ))
                    .child(
                        div()
                            .text_size(px(15.))
                            .line_height(px(21.))
                            .text_color(hex(marelle::MUTE))
                            .child(format!("{week} · {resets}")),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .gap(px(8.))
                    .children(SCOPES.iter().enumerate().map(|(i, id)| {
                        crate::pages::home::marelle_view::chip(
                            ("lb-scope", i),
                            tr(&format!("leaderboards.scope_{id}")),
                            *id == scope,
                        )
                        .when(*id != scope, |d| {
                            d.on_click(cx.listener(move |page, _, _, cx| page.set_scope(id, cx)))
                        })
                    })),
            )
            .into_any_element()
    }

    /// The first three: second, first, third, each on their step.
    pub(super) fn podium(
        &mut self,
        rows: &[rival::Row],
        look: &RowLook,
        width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let step_w = ((width - 28.) / 3.).clamp(90., STEP_WIDTH);
        // (the player, the step's height, its color, its text)
        let steps = [
            (1usize, 132., marelle::RAISED, marelle::INK),
            (0, 178., marelle::CITRON, marelle::ON_ACCENT),
            (2, 100., marelle::PANEL, marelle::INK),
        ];
        let mut columns = Vec::new();
        for (index, height, ground, text) in steps {
            let Some(row) = rows.get(index) else {
                continue;
            };
            let entry = &row.entry;
            let picture = self.image(entry.user.profile_image_url.as_deref(), Pic::Face, cx);
            let user_id = entry.user.id.clone();
            let group: SharedString = format!("lb-step-{}", entry.user.id).into();
            let name: SharedString = if row.is_viewer {
                tr("leaderboard.you")
            } else {
                app::collapse_spaces(&entry.user.display_name).into()
            };
            columns.push(
                div()
                    .id(group.clone())
                    .group(group.clone())
                    .relative()
                    .w(px(step_w))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_center()
                    .cursor_pointer()
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(NavEvent::Navigate(format!("/profile/{user_id}")))
                    }))
                    .child(marelle::face(picture, FACE))
                    .child(
                        div()
                            .max_w_full()
                            .pt(px(10.))
                            .pb(px(12.))
                            .text_size(px(16.))
                            .line_height(px(22.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(marelle::INK))
                            .truncate()
                            .child(name),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(height))
                            .rounded_t(px(18.))
                            .rounded_b(px(6.))
                            .bg(hex(ground))
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .child(
                                marelle::title(entry.rank.to_string(), 38.).text_color(hex(text)),
                            )
                            .child(
                                div()
                                    .text_size(px(15.))
                                    .line_height(px(21.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(hex(text))
                                    .child(rival_value(&look.metric, entry.value)),
                            ),
                    )
                    .when(look.can_report && !row.is_viewer, |d| {
                        d.child(div().absolute().top_0().right(px(8.)).child(report_button(
                            entry,
                            look,
                            group.clone(),
                            cx,
                        )))
                    }),
            );
        }
        div()
            .flex()
            .items_end()
            .justify_center()
            .gap(px(14.))
            .children(columns)
            .into_any_element()
    }

    /// One player of the ranking: the place, the face, the name, a bar
    /// against the first player's value, and the value.
    pub(super) fn marelle_row(
        &mut self,
        row: &rival::Row,
        look: &RowLook,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let entry = &row.entry;
        let picture = self.image(entry.user.profile_image_url.as_deref(), Pic::Avatar, cx);
        let user_id = entry.user.id.clone();
        let group: SharedString = format!("lb-row-{}", entry.user.id).into();
        let share = if look.best > 0. {
            (entry.value / look.best).clamp(0.02, 1.) as f32
        } else {
            0.
        };
        let accent = if row.is_viewer {
            marelle::CITRON
        } else {
            marelle::MUTE
        };
        div()
            .id(group.clone())
            .group(group.clone())
            .relative()
            .h(px(56.))
            .flex()
            .items_center()
            .gap(px(14.))
            .pr(px(if look.can_report { 32. } else { 0. }))
            .border_b_1()
            .border_color(hex(marelle::RAISED))
            .cursor_pointer()
            .text_size(px(15.))
            .text_color(hex(marelle::INK))
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(NavEvent::Navigate(format!("/profile/{user_id}")))
            }))
            .child(
                div()
                    .flex_none()
                    .min_w(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .child(entry.rank.to_string()),
            )
            .child(marelle::face(picture, 40.))
            .child(
                div()
                    .w(relative(0.26))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .font_weight(FontWeight::BOLD)
                    .group_hover(group.clone(), |s| s.text_color(hex(marelle::CITRON)))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .child(app::collapse_spaces(&entry.user.display_name)),
                    )
                    .when(row.is_viewer, |d| d.child(you_pill())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(8.))
                    .rounded(px(4.))
                    .bg(hex(marelle::RAISED))
                    .child(
                        div()
                            .h_full()
                            .w(relative(share))
                            .rounded(px(4.))
                            .bg(hex(accent)),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .min_w(px(84.))
                    .text_right()
                    .whitespace_nowrap()
                    .child(rival_value(&look.metric, entry.value)),
            )
            .when(look.can_report && !row.is_viewer, |d| {
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .right_0()
                        .flex()
                        .items_center()
                        .child(report_button(entry, look, group.clone(), cx)),
                )
            })
            .into_any_element()
    }
}
