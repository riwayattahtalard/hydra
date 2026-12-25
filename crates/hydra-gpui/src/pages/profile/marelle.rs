//! Dev-OS fork: Marelle's profile: the banner in a rounded panel with the
//! dome portrait and a large name, the player's figures in a row of tiles,
//! the tabs as chips, and the games' names under their covers.

use gpui::{
    AnyElement, Background, Context, Corners, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, linear_color_stop, linear_gradient, prelude::*, px,
};
use hydra_core::profile::Tab;
use serde_json::Value;

use super::{ProfilePage, format_number, num, text};
use crate::app::{self, tr};
use crate::marelle::{self, say};
use crate::theme::{self, hex};

/// Whether the page wears Marelle's layout (a custom CSS theme keeps
/// upstream's).
pub(super) fn on() -> bool {
    crate::custom_theme::current().is_none()
}

/// The page's side margins, the same as the title bar's.
pub(super) const MARGIN: f32 = 28.;
/// A cover's corners.
pub(super) const COVER_RADIUS: f32 = 14.;
/// The name and the hours under a cover.
const CAPTION: f32 = 46.;
const RADIUS: f32 = 22.;
const FACE: f32 = 120.;

/// From one cover's bottom to the next one's top.
pub(super) fn row_gap() -> f32 {
    if on() { 16. + CAPTION } else { 16. }
}

/// A game's corners, upstream's or Marelle's.
pub(super) fn cover_radius() -> f32 {
    if on() { COVER_RADIUS } else { 4. }
}

pub(super) struct Hero {
    pub banner: Option<crate::anim_image::Picture>,
    pub colors: Background,
    pub face: AnyElement,
    pub has_face: bool,
    pub identity: AnyElement,
    /// The banner's own button, or the gift.
    pub corner: Option<AnyElement>,
    pub actions: Vec<AnyElement>,
}

/// The portrait's size.
pub(super) fn face_size() -> f32 {
    if on() { FACE } else { 96. }
}

pub(super) fn hero(hero: Hero) -> AnyElement {
    let ground = |a: f32| theme::with_alpha(hex(marelle::GROUND), a);
    let has_banner = hero.banner.is_some();
    div()
        .relative()
        .mx(px(MARGIN))
        .mt(px(8.))
        .h(px(268.))
        .rounded(px(RADIUS))
        .map(|d| match hero.banner {
            Some(image) => d.child(div().absolute().inset_0().child(
                crate::components::cover::cover_corners(image, Corners::all(px(RADIUS))),
            )),
            // without a portrait the colors are the ground's own
            None if !hero.has_face => d.bg(hex(marelle::PANEL)),
            None => d.bg(hero.colors),
        })
        // the ground rises under the name and the actions
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(190.))
                .rounded_b(px(RADIUS))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(ground(0.), 0.),
                    linear_color_stop(
                        ground(match (has_banner, hero.has_face) {
                            (true, _) => 0.9,
                            (false, true) => 0.55,
                            _ => 0.,
                        }),
                        1.,
                    ),
                )),
        )
        .children(
            hero.corner
                .map(|button| div().absolute().top(px(18.)).right(px(18.)).child(button)),
        )
        .child(
            div()
                .absolute()
                .left(px(26.))
                .right(px(22.))
                .bottom(px(24.))
                .flex()
                .items_end()
                .gap(px(22.))
                .child(hero.face)
                .child(hero.identity)
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .children(hero.actions),
                ),
        )
        .into_any_element()
}

/// One figure: its value, what it counts and the player's percentile.
fn tile(
    id: &'static str,
    value: String,
    line: SharedString,
    place: Option<String>,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_1()
        .min_w_0()
        .px(px(20.))
        .py(px(16.))
        .rounded(px(18.))
        .bg(hex(marelle::PANEL))
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .child(marelle::title(value, 30.).min_w_0().truncate())
                .children(place.map(|place| {
                    crate::components::title_tip::title(
                        marelle::tag(place, hex(marelle::RAISED), hex(marelle::INK), 12.)
                            .flex_none()
                            .id((id, 1usize)),
                        tr("user_profile.ranking_updated_weekly"),
                    )
                })),
        )
        .child(
            div()
                .text_size(px(15.))
                .line_height(px(21.))
                .text_color(hex(marelle::MUTE))
                .truncate()
                .child(line),
        )
}

/// A figure the player keeps for Hydra Cloud: the tile opens it.
fn locked(id: &'static str, line: SharedString, feature: &'static str) -> AnyElement {
    tile(id, "–".into(), line, None)
        .cursor_pointer()
        .hover(|s| s.bg(hex(marelle::RAISED)))
        .on_click(move |_, _, _| crate::hydra_cloud::show(feature))
        .into_any_element()
}

/// The name and the hours under a cover.
pub(super) fn caption(game: &Value, x: f32, y: f32, width: f32) -> Option<AnyElement> {
    on().then(|| {
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(width))
            .h(px(CAPTION))
            .pt(px(8.))
            .flex()
            .flex_col()
            .child(
                div()
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(hex(marelle::INK))
                    .truncate()
                    .child(text(game, "title")),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(18.))
                    .text_color(hex(marelle::MUTE))
                    .truncate()
                    .child(super::play_time(num(game, "playTimeInSeconds"), false)),
            )
            .into_any_element()
    })
}

impl ProfilePage {
    /// The figures: hours, achievements, games, points, karma.
    pub(super) fn figures(&self) -> Option<AnyElement> {
        let stats = self.stats.as_ref()?;
        let me = self.is_me();
        let place = |value: &Value| {
            value
                .get("topPercentile")
                .and_then(Value::as_f64)
                // "Top 100%" is everybody: alone on a server, or last
                .filter(|percent| *percent < 100.)
                .map(|_| super::rail::percentile(value))
        };
        let mut tiles: Vec<AnyElement> = Vec::new();
        let played = stats
            .get("totalPlayTimeInSeconds")
            .cloned()
            .unwrap_or_default();
        tiles.push(
            tile(
                "figure-hours",
                marelle::hours(num(&played, "value") * 1000.),
                say("played", "de jeu").into(),
                place(&played),
            )
            .into_any_element(),
        );
        match stats.get("unlockedAchievementSum").and_then(Value::as_f64) {
            Some(n) => tiles.push(
                tile(
                    "figure-achievements",
                    format_number(n),
                    say("achievements unlocked", "succès débloqués").into(),
                    None,
                )
                .into_any_element(),
            ),
            None if me => tiles.push(locked(
                "figure-achievements",
                tr("user_profile.show_achievements_on_profile"),
                "achievements",
            )),
            None => {}
        }
        if let Some(n) = stats.get("libraryCount").and_then(Value::as_f64) {
            tiles.push(
                tile(
                    "figure-games",
                    format_number(n),
                    say("games", "jeux").into(),
                    None,
                )
                .into_any_element(),
            );
        }
        match stats
            .get("achievementsPointsEarnedSum")
            .filter(|v| !v.is_null())
        {
            Some(points) => tiles.push(
                tile(
                    "figure-points",
                    format_number(num(points, "value")),
                    say("points earned", "points gagnés").into(),
                    place(points),
                )
                .into_any_element(),
            ),
            None if me => tiles.push(locked(
                "figure-points",
                tr("user_profile.show_points_on_profile"),
                "achievements-points",
            )),
            None => {}
        }
        let karma = if me {
            app::user_details().and_then(|u| u.get("karma").and_then(Value::as_f64))
        } else {
            self.profile
                .as_ref()
                .and_then(|p| p.get("karma").and_then(Value::as_f64))
        };
        if let Some(karma) = karma {
            tiles.push(
                tile("figure-karma", format_number(karma), "karma".into(), None).into_any_element(),
            );
        }
        Some(
            div()
                .px(px(MARGIN))
                .pt(px(20.))
                .flex()
                .gap(px(14.))
                .children(tiles)
                .into_any_element(),
        )
    }

    /// The tabs as chips.
    pub(super) fn tab_chips(
        &self,
        tabs: Vec<(Tab, SharedString, i64)>,
        shown: Tab,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .children(
                tabs.into_iter()
                    .enumerate()
                    .map(|(i, (tab, label, count))| {
                        let label = if count > 0 {
                            format!("{label}  {count}").into()
                        } else {
                            label
                        };
                        crate::pages::home::marelle_view::chip(
                            ("profile-tab", i),
                            label,
                            tab == shown,
                        )
                        .on_click(cx.listener(move |page, _, _, cx| page.set_tab(tab, cx)))
                    }),
            )
            .into_any_element()
    }
}
