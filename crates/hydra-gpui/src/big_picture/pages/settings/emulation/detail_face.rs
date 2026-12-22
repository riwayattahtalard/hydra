//! Dev-OS fork: Marelle's page of an emulator: who it is at the left (its
//! banner, whether it is ready, its games), what can be set at the right,
//! one row each.

use gpui::{
    AnyElement, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    Styled, div, prelude::*, px,
};
use hydra_bp_nav::FocusOverrides;
use hydra_emulators::config::EmulatorConfig;

use super::{EmulationState, face, octicon};
use crate::big_picture::components::filter_panel::ring;
use crate::big_picture::nav::{self, Handler, elements::FocusItem};
use crate::big_picture::theme;
use crate::emulator_face;
use crate::marelle::{self, say};
use crate::theme::hex;

/// The rows' corners.
pub const RADIUS: f32 = 16.;
/// The room between the two columns.
const GAP: f32 = 32.;

pub fn on() -> bool {
    crate::custom_theme::current().is_none()
}

/// The left column's width, when the page has room for two.
pub fn left_width(width: f32) -> Option<f32> {
    (width >= 860.).then(|| (width * 0.32).round())
}

/// A row's own box: Marelle's panel, or upstream's black one.
pub fn boxed(d: Div) -> Div {
    if on() {
        return d.bg(hex(marelle::PANEL)).rounded(px(RADIUS));
    }
    d.bg(theme::rgba8(0x0d, 0x0d, 0x0d, 1.))
        .border_1()
        .border_color(theme::rgba8(0x1c, 0x1c, 0x1c, 1.))
        .rounded(px(12.))
}

/// A row's title and the line under it.
pub fn words(name: impl Into<SharedString>, line: Option<SharedString>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(
            div()
                .text_size(px(18.))
                .line_height(px(25.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(marelle::INK))
                .truncate()
                .child(name.into()),
        )
        .children(line.map(|line| {
            div()
                .text_size(px(14.5))
                .line_height(px(21.))
                .text_color(hex(marelle::MUTE))
                .child(line)
        }))
}

fn panel() -> Div {
    boxed(div())
        .relative()
        .w_full()
        .min_h(px(75.))
        .py(px(12.))
        .px(px(20.))
        .flex()
        .items_center()
        .gap(px(16.))
}

/// A row to read.
pub fn note(name: impl Into<SharedString>, line: impl Into<SharedString>) -> AnyElement {
    panel()
        .child(words(name, Some(line.into())))
        .into_any_element()
}

/// The executable's row: `path` is the focus item, the ring goes round the
/// whole row.
pub fn executable(focused: bool, path: AnyElement, action: AnyElement) -> Div {
    panel()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(3.))
                .child(words(say("Executable", "Exécutable"), None))
                .child(div().flex().child(path)),
        )
        .child(action)
        .when(focused, |d| d.child(ring(RADIUS)))
}

/// A row to press.
pub struct Action<'a> {
    pub id: &'a str,
    pub name: SharedString,
    pub line: Option<SharedString>,
    pub icon: &'static str,
    pub disabled: bool,
    pub overrides: FocusOverrides,
    pub run: Handler,
}

pub fn action(row: Action) -> AnyElement {
    let id = row.id.to_string();
    let run = if row.disabled {
        Handler::new(|_, _| {})
    } else {
        row.run
    };
    FocusItem::new(id.clone())
        .label(row.name.to_string())
        .navigation_overrides(row.overrides)
        .on_click(run)
        .accept_mouse_in_gamepad_mode()
        .wrap(
            panel()
                .id(SharedString::from(id.clone()))
                .when(row.disabled, |d| d.opacity(0.55))
                .when(nav::pointer_events() && !row.disabled, |d| {
                    d.cursor_pointer().hover(|s| s.bg(hex(marelle::RAISED)))
                })
                .child(words(row.name, row.line))
                .child(octicon(row.icon, 20., hex(marelle::INK)))
                .when(nav::is_focus_visible(&id), |d| d.child(ring(RADIUS))),
        )
        .into_any_element()
}

fn figure(value: String, line: impl Into<SharedString>) -> Div {
    boxed(div())
        .flex_1()
        .min_w_0()
        .px(px(18.))
        .py(px(14.))
        .flex()
        .flex_col()
        .child(marelle::title(value, 27.).truncate())
        .child(
            div()
                .text_size(px(15.))
                .line_height(px(21.))
                .text_color(hex(marelle::MUTE))
                .truncate()
                .child(line.into()),
        )
}

/// Who the emulator is.
pub fn left(
    state: &EmulationState,
    system: &str,
    config: &EmulatorConfig,
    width: f32,
    platforms: Option<SharedString>,
) -> AnyElement {
    let (status, games) = face::status_of(state, system);
    let (name, console) = emulator_face::names(system);
    let banner_h = (width * 0.59).round().min(220.);
    let quiet = |text: SharedString| {
        div()
            .text_size(px(14.5))
            .line_height(px(21.))
            .text_color(hex(marelle::MUTE))
            .child(text)
    };
    div()
        .flex_none()
        .w(px(width))
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(emulator_face::banner(system, banner_h, 18.).rounded(px(18.)))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(marelle::title(name, 40.))
                .child(quiet(console.into()))
                .child(emulator_face::status(status, 16.)),
        )
        .child(
            div()
                .flex()
                .gap(px(13.))
                .child(figure(
                    crate::app::i18n().format_number(config.total_files),
                    if games == 1 {
                        say("game", "jeu")
                    } else {
                        say("games", "jeux")
                    },
                ))
                .child(figure(
                    crate::pages::recomp_words::size(&crate::data::format_bytes(
                        config.total_size_bytes,
                    )),
                    say("storage", "stockage"),
                )),
        )
        .children(platforms.map(quiet))
        .into_any_element()
}

/// The two columns side by side, or one under the other.
pub fn columns(left: AnyElement, rows: Vec<AnyElement>, two: bool) -> AnyElement {
    div()
        .w_full()
        .flex()
        .when(!two, |d| d.flex_col())
        .items_start()
        .gap(px(GAP))
        .child(left)
        .child(
            div()
                .when(two, |d| d.flex_1())
                .when(!two, |d| d.w_full())
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(12.))
                .children(rows),
        )
        .into_any_element()
}
