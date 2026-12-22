//! Dev-OS fork: Marelle's settings: a panel for each group, its rows
//! parted by a line, and a switch at their end. A CSS theme keeps
//! upstream's boxes.

use gpui::{
    AnyElement, Context, Div, ElementId, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled,
    div, millis, prelude::*, px,
};

use super::SettingsPage;
use crate::emulator_face::{self, Status};
use crate::marelle::{self, say};
use crate::theme::{self, ease, hex, white};

/// Whether Marelle's settings show.
pub fn on() -> bool {
    crate::custom_theme::current().is_none()
}

/// The switch alone.
pub fn switch(checked: bool) -> Stateful<Div> {
    div()
        .id("switch")
        .flex_none()
        .w(px(44.))
        .h(px(26.))
        .p(px(3.))
        .rounded(px(11.))
        .bg(hex(if checked {
            marelle::CITRON
        } else {
            marelle::RAISED
        }))
        .transitions(|t| t.bg(millis(150).with_easing(ease)))
        .flex()
        .when(checked, |d| d.justify_end())
        .child(div().size(px(20.)).rounded(px(8.)).bg(hex(if checked {
            marelle::GROUND
        } else {
            marelle::MUTE
        })))
}

/// `components::checkbox::checkbox`, as a row with its switch at the end.
/// Without a label, the switch alone.
pub fn checkbox(
    id: impl Into<ElementId>,
    checked: bool,
    label: impl Into<SharedString>,
    disabled: bool,
) -> Stateful<Div> {
    if !on() {
        return crate::components::checkbox::checkbox(id, checked, label, disabled);
    }
    let label: SharedString = label.into();
    let alone = label.is_empty();
    div()
        .id(id.into())
        .flex()
        .items_center()
        .gap(px(18.))
        .when(disabled, |d| {
            d.opacity(theme::DISABLED_OPACITY)
                .cursor(gpui::CursorStyle::OperationNotAllowed)
        })
        .when(!disabled, |d| {
            d.cursor_pointer()
                .tab_index(0)
                // as on a checkbox: Space toggles, Enter doesn't
                .capture_key_down(|ev, window, _| {
                    if ev.keystroke.key == "enter" {
                        window.prevent_default();
                    }
                })
        })
        .when(!alone, |d| {
            d.w_full().child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(15.))
                    .line_height(px(21.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hex(marelle::INK))
                    .child(label),
            )
        })
        .child(switch(checked))
}

/// A row whose control comes first in the tree: at the end here.
pub fn turned<E: Styled>(el: E) -> E {
    el.w_full()
        .flex_row_reverse()
        .items_center()
        .justify_between()
        .gap(px(18.))
}

/// The panel of a group.
pub fn panel(title: SharedString) -> Div {
    div()
        .w_full()
        .p(px(20.))
        .rounded(px(18.))
        .bg(hex(marelle::PANEL))
        .flex()
        .flex_col()
        .child(marelle::title(title, 18.).pb(px(12.)))
}

/// The panel's look on an upstream group.
pub fn boxed(d: Div) -> Div {
    d.p(px(20.)).rounded(px(18.)).bg(hex(marelle::PANEL))
}

/// A setting's name.
pub fn label(d: Div) -> Div {
    if !on() {
        return d;
    }
    d.text_size(px(15.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(hex(marelle::INK))
}

/// What a setting does, under its name.
pub fn hint(d: Div) -> Div {
    if !on() {
        return d;
    }
    d.text_size(px(13.5)).text_color(hex(marelle::MUTE))
}

/// A setting with its control at the end of the line.
pub fn field(name: SharedString, about: Option<Div>, control: Div) -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(18.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(label(div()).child(name))
                .children(about.map(hint)),
        )
        .child(control.flex_none())
}

/// How a source is doing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Waiting,
    Bad,
}

/// A download source, as its row shows it.
pub struct Source {
    pub name: SharedString,
    pub count: SharedString,
    pub url: SharedString,
    pub status: SharedString,
    pub tone: Tone,
}

/// A download source: `open` shows its games.
pub fn source_row(
    index: usize,
    source: Source,
    open: Option<impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static>,
    remove: AnyElement,
) -> Div {
    let color = hex(match source.tone {
        Tone::Good => 0x8fe0b0,
        Tone::Waiting => marelle::MUTE,
        Tone::Bad => marelle::PEACH,
    });
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(16.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(label(div()).truncate().child(source.name))
                .child(
                    hint(div())
                        .id(("source-count", index))
                        .when_some(open, |d, open| {
                            d.cursor_pointer()
                                .hover(|s| s.text_color(hex(marelle::CITRON)))
                                .on_click(open)
                        })
                        .child(source.count),
                )
                .child(hint(div()).truncate().opacity(0.75).child(source.url)),
        )
        .child(
            div()
                .flex_none()
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .child(source.status),
        )
        .child(div().flex_none().child(remove))
}

/// A row of a group: a line parts it from the one above.
pub fn row(first: bool, child: AnyElement) -> AnyElement {
    div()
        .w_full()
        .py(px(12.))
        .when(!first, |d| d.border_t_1().border_color(white(0.07)))
        .child(child)
        .into_any_element()
}

/// An emulator's card.
fn emulator_card(
    system: &str,
    status: Status,
    games: usize,
    width: f32,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let main = !matches!(status, Status::Ready | Status::NotInstalled);
    div()
        .id(SharedString::from(format!("console-{system}")))
        .group("emulator-card")
        .w(px(width))
        .rounded(px(16.))
        .bg(hex(marelle::PANEL))
        .flex()
        .flex_col()
        .map(crate::components::focus::keyboard_button)
        .cursor_pointer()
        .on_click(on_click)
        .child(emulator_face::banner(system, 108., 16.))
        .child(
            div()
                .p(px(17.))
                .flex()
                .flex_col()
                .gap(px(13.))
                .child(emulator_face::heading(system, games, 19.))
                .child(emulator_face::status(status, 14.))
                .child(
                    div()
                        .h(px(42.))
                        .rounded(px(12.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(14.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .map(|d| {
                            if main {
                                d.bg(hex(marelle::CITRON))
                                    .text_color(hex(marelle::ON_ACCENT))
                                    .group_hover("emulator-card", |s| {
                                        s.bg(hex(marelle::CITRON_LIGHT))
                                    })
                            } else {
                                d.bg(hex(marelle::RAISED))
                                    .text_color(hex(marelle::INK))
                                    .group_hover("emulator-card", |s| {
                                        s.bg(hex(marelle::RAISED_HOVER))
                                    })
                            }
                        })
                        .child(status.action()),
                ),
        )
        .into_any_element()
}

/// What an emulator's card shows.
pub struct Emulator {
    pub system: String,
    pub status: Status,
    pub games: usize,
    pub configured: bool,
}

impl SettingsPage {
    /// The page's emulators: the title, how many are ready, the cards.
    pub(super) fn emulator_grid(
        &self,
        list: Vec<Emulator>,
        width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let set_up = list.iter().filter(|e| e.configured).count();
        let games: usize = list.iter().map(|e| e.games).sum();
        let line = match (set_up, games) {
            (0, _) => say(
                "Set one up to play your own ROMs.",
                "Configurez-en un pour jouer à vos propres ROM.",
            )
            .to_string(),
            (n, 0) => format!("{n} {}", say("set up", "configurés")),
            (n, g) => format!(
                "{n} {}, {g} {}",
                say("set up", "configurés"),
                say("games found", "jeux trouvés")
            ),
        };
        let gap = 18.;
        let (_, w) = marelle::tiles(width, 218., gap);
        let cards: Vec<AnyElement> = list
            .into_iter()
            .map(|e| {
                let system = e.system.clone();
                emulator_card(
                    &e.system,
                    e.status,
                    e.games,
                    w,
                    cx.listener(move |page, _, _, cx| {
                        page.open_emulator(&system, e.configured, cx);
                    }),
                )
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(22.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(marelle::title(
                        if self.standalone_emulation {
                            say("Emulators", "Émulateurs")
                        } else {
                            say("Emulation", "Émulation")
                        },
                        if self.standalone_emulation { 34. } else { 24. },
                    ))
                    .child(
                        div()
                            .text_size(px(14.5))
                            .text_color(hex(marelle::MUTE))
                            .child(line),
                    ),
            )
            .child(div().flex().flex_wrap().gap(px(gap)).children(cards))
            .into_any_element()
    }
}
