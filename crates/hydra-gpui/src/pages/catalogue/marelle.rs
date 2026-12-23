//! Dev-OS fork: the catalogue as drawn for Marelle. PC games have their
//! filters in a panel on the left; the consoles are a row of cells above
//! the emulation games. A custom CSS theme gets upstream's header and rail.

use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};

use super::{CataloguePage, Mode, data};
use crate::app;
use crate::marelle::{self, say};
use crate::pages::home::marelle_view::chip;
use crate::theme::hex;

/// The page's sides, the gap between covers, and the filter panel.
pub(super) const SIDE: f32 = 28.;
pub(super) const GAP: f32 = 18.;
pub(super) const PANEL: f32 = 236.;
pub(super) const PANEL_GAP: f32 = 24.;
/// A console's cell is at least this wide ("PlayStation 3" fits).
const CONSOLE: f32 = 124.;

const SORTS: [(&str, &str, &str, &str); 4] = [
    ("popularity", "desc", "Popular", "Populaires"),
    ("releaseDate", "desc", "Recent", "Récents"),
    ("alphabetical", "asc", "A to Z", "A à Z"),
    ("hydraScore", "desc", "Best rated", "Mieux notés"),
];

/// The consoles people look for first, by the platform's label.
const FIRST: [&str; 8] = [
    "PlayStation",
    "PlayStation 2",
    "PlayStation 3",
    "PSP",
    "GameCube",
    "Wii",
    "Nintendo 64",
    "Super Nintendo",
];

pub(super) fn on() -> bool {
    crate::custom_theme::current().is_none()
}

impl CataloguePage {
    /// Whether the filters show beside the covers: always for PC games when
    /// there is room, else once « Filtres » is pressed.
    pub(super) fn panel_shown(&self, narrow: bool) -> bool {
        self.filters_open || (on() && self.mode == Mode::Modern && !narrow)
    }

    /// The title and how many games, then the sorts.
    pub(super) fn heading(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let classics = self.mode == Mode::Classics;
        let count = app::i18n().format_number(self.count as f64);
        let line = match (marelle::french(), classics) {
            (true, false) => format!("{count} jeux, avec vos sources de téléchargement"),
            (false, false) => format!("{count} games, with your download sources"),
            (true, true) => format!("{count} classiques, par console"),
            (false, true) => format!("{count} classics, by console"),
        };
        let marked = self.chips().len();
        div()
            .flex()
            .flex_wrap()
            .items_end()
            .justify_between()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(marelle::title(
                        if classics {
                            say("Emulation", "Émulation")
                        } else {
                            say("PC Games", "Jeux PC")
                        },
                        36.,
                    ))
                    .child(
                        div()
                            .text_size(px(15.))
                            .text_color(hex(marelle::MUTE))
                            .child(line),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .children(SORTS.iter().map(|&(by, order, en, fr)| {
                        let on = self.filters.sort_by == by && self.filters.sort_order == order;
                        chip(by, say(en, fr).into(), on).on_click(cx.listener(
                            move |page, _, _, cx| {
                                page.filters.sort_by = by.into();
                                page.filters.sort_order = order.into();
                                page.page = 1;
                                page.refresh(cx);
                            },
                        ))
                    }))
                    .when(classics || narrow, |d| {
                        let label = say("Filters", "Filtres");
                        d.child(
                            chip(
                                "catalogue-toggle-filters",
                                if marked > 0 {
                                    format!("{label} ({marked})").into()
                                } else {
                                    label.into()
                                },
                                self.filters_open,
                            )
                            .on_click(cx.listener(|page, _, _, cx| {
                                page.filters_open = !page.filters_open;
                                cx.notify();
                            })),
                        )
                    }),
            )
    }

    /// The consoles: all of them, the best known, then « Plus » for the
    /// others, on more lines.
    pub(super) fn consoles(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.mode != Mode::Classics {
            return None;
        }
        let platforms = &self.launchbox.as_ref()?.platforms;
        let rank = |name: &str| {
            let label = data::platform_label(name);
            FIRST
                .iter()
                .position(|f| *f == label)
                .unwrap_or(FIRST.len())
        };
        let mut order: Vec<&(String, String)> = platforms.iter().collect();
        order.sort_by_key(|(_, name)| rank(name));
        let picked = &self.filters.platforms;
        // beside « Toutes » and « Plus »
        let width = crate::shell::container_width() - 9. - 2. * SIDE;
        let columns = marelle::tiles(width, CONSOLE, 12.).0;
        let few = columns.saturating_sub(2).clamp(1, 8);
        let room = if self.consoles_open { order.len() } else { few };
        // a console picked in the filters takes the last cell
        let mut shown: Vec<&(String, String)> = order.iter().copied().take(room).collect();
        if let Some(other) = order
            .iter()
            .skip(room)
            .find(|(key, _)| picked.contains(key))
        {
            shown.pop();
            shown.push(other);
        }
        let more = platforms.len().saturating_sub(shown.len());
        let maker = |name: &str| match data::platform_group(name) {
            "sony" => "Sony",
            "nintendo" => "Nintendo",
            _ => say("Other", "Autre"),
        };
        let mut cells = vec![
            cell(
                "console-all".into(),
                say("All", "Toutes").into(),
                format!("{} consoles", platforms.len()).into(),
                picked.is_empty(),
            )
            .on_click(cx.listener(|page, _, _, cx| page.pick_console(None, cx))),
        ];
        cells.extend(shown.into_iter().map(|(key, name)| {
            let id = key.clone();
            cell(
                format!("console-{key}").into(),
                data::platform_label(name).to_string().into(),
                maker(name).into(),
                picked.contains(key),
            )
            .on_click(cx.listener(move |page, _, _, cx| page.pick_console(Some(id.clone()), cx)))
        }));
        if platforms.len() > few {
            let (name, line) = if self.consoles_open {
                (say("Less", "Moins"), say("Fewer consoles", "Réduire"))
            } else {
                (say("More", "Plus"), "")
            };
            let line = if line.is_empty() {
                format!("{more} consoles")
            } else {
                line.to_string()
            };
            cells.push(
                cell("console-more".into(), name.into(), line.into(), false).on_click(cx.listener(
                    |page, _, _, cx| {
                        page.consoles_open = !page.consoles_open;
                        cx.notify();
                    },
                )),
            );
        }
        // the row's own cells, repeated under it when all of them show
        let per_line = if self.consoles_open {
            columns.clamp(3, 10)
        } else {
            cells.len()
        };
        let mut lines = Vec::new();
        let mut cells = cells.into_iter().peekable();
        while cells.peek().is_some() {
            let line: Vec<_> = cells.by_ref().take(per_line).collect();
            let empty = per_line - line.len();
            lines.push(
                div()
                    .flex()
                    .gap(px(12.))
                    .children(line)
                    // as wide as a cell, its padding too
                    .children((0..empty).map(|_| div().flex_1().min_w_0().p(px(12.)))),
            );
        }
        Some(div().flex().flex_col().gap(px(12.)).children(lines))
    }

    fn pick_console(&mut self, key: Option<String>, cx: &mut Context<Self>) {
        let same = key
            .as_ref()
            .is_some_and(|key| self.filters.platforms == [key.clone()]);
        self.filters.platforms = key.filter(|_| !same).into_iter().collect();
        self.page = 1;
        self.refresh(cx);
    }
}

fn cell(id: SharedString, name: SharedString, line: SharedString, on: bool) -> gpui::Stateful<Div> {
    let (ground, over, ink, soft) = if on {
        (
            marelle::PEACH,
            marelle::PEACH,
            marelle::ON_ACCENT,
            marelle::ON_ACCENT,
        )
    } else {
        (marelle::PANEL, marelle::RAISED, marelle::INK, marelle::MUTE)
    };
    let text = |size: f32, height: f32| {
        div()
            .w_full()
            .truncate()
            .text_size(px(size))
            .line_height(px(height))
    };
    div()
        .id(id)
        .flex_1()
        .min_w_0()
        .h(px(88.))
        .p(px(12.))
        .rounded(px(14.))
        .bg(hex(ground))
        .hover(move |s| s.bg(hex(over)))
        .flex()
        .flex_col()
        .justify_between()
        .cursor_pointer()
        .map(crate::components::focus::keyboard_button)
        .child(
            text(14., 20.)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(ink))
                .child(name),
        )
        .child(text(13., 18.).text_color(hex(soft)).child(line))
}

/// A filter group of the panel: its name, how many are checked, a chevron.
pub(super) fn group_header(
    id: SharedString,
    title: SharedString,
    open: bool,
    marked: usize,
) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .cursor_pointer()
        .map(crate::components::focus::keyboard_button)
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(15.))
                .line_height(px(20.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(marelle::INK))
                .child(if marked > 0 {
                    format!("{title} ({marked})").into()
                } else {
                    title
                }),
        )
        .child(
            gpui::svg()
                .path(crate::assets::icon(if open {
                    "chevron-up"
                } else {
                    "chevron-down"
                }))
                .size(px(14.))
                .flex_none()
                .text_color(hex(marelle::MUTE)),
        )
}

/// The panel the groups sit in.
pub(super) fn panel(groups: Vec<AnyElement>) -> Div {
    div()
        .w_full()
        .p(px(18.))
        .rounded(px(18.))
        .bg(hex(marelle::PANEL))
        .flex()
        .flex_col()
        .gap(px(20.))
        .children(groups)
}

/// "Action, aventure": a game's first two genres.
pub(super) fn genres(names: &[String]) -> String {
    let small = |name: &String| {
        // "RPG" keeps its capitals
        if name.chars().nth(1).is_some_and(char::is_uppercase) {
            name.clone()
        } else {
            marelle::decapital(name)
        }
    };
    let mut line = names.first().cloned().unwrap_or_default();
    if let Some(second) = names.get(1) {
        line.push_str(", ");
        line.push_str(&small(second));
    }
    line
}

#[cfg(test)]
mod tests {
    #[test]
    fn genres_read_as_a_sentence() {
        let line = |names: &[&str]| {
            super::genres(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>())
        };
        assert_eq!(line(&["Action", "Aventure", "Tir"]), "Action, aventure");
        assert_eq!(line(&["Action", "RPG"]), "Action, RPG");
        assert_eq!(line(&["Sport"]), "Sport");
        assert_eq!(line(&[]), "");
    }
}
