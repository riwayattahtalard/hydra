//! Dev-OS fork: how the disk cleanup looks in both modes
//! (services/disk_cleanup.rs): the drives with what is left on them, and a
//! game's row.

use gpui::{
    AnyElement, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px, relative,
};

use crate::bilan_face::Sizes;
use crate::downloads_face::size;
use crate::marelle::{self, french, say};
use crate::services::disk_cleanup::{self, Row};
use crate::theme::hex;

/// "12 jeux, 340 Go"
pub fn summary(rows: &[Row]) -> String {
    let total: f64 = rows.iter().map(|r| r.place.size).sum();
    let games = match (rows.len(), french()) {
        (0, _) => return say("No game", "Aucun jeu").into(),
        (1, true) => "1 jeu".to_string(),
        (n, true) => format!("{n} jeux"),
        (1, false) => "1 game".to_string(),
        (n, false) => format!("{n} games"),
    };
    format!("{games}, {}", size(total))
}

/// A meter per drive; one nearly full turns coral.
pub fn drives(s: Sizes) -> Option<AnyElement> {
    let drives = disk_cleanup::drives();
    if drives.is_empty() {
        return None;
    }
    let cells = drives.into_iter().map(|drive| {
        let used = 1. - drive.free as f32 / drive.total.max(1) as f32;
        let full = used > 0.9;
        let left = size(drive.free as f64);
        let whole = size(drive.total as f64);
        div()
            .flex_1()
            .min_w(px(220.))
            .p(px(s.gap + 4.))
            .rounded(px(16.))
            .bg(hex(marelle::PANEL))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(10.))
                    .child(marelle::title(drive.label, s.title))
                    .child(
                        div()
                            .text_size(px(s.small + 1.))
                            .text_color(hex(marelle::MUTE))
                            .truncate()
                            .child(if french() {
                                format!("{left} libres sur {whole}")
                            } else {
                                format!("{left} free of {whole}")
                            }),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(8.))
                    .rounded(px(4.))
                    .bg(hex(marelle::RAISED))
                    .child(
                        div()
                            .h_full()
                            .w(relative(used.clamp(0.01, 1.)))
                            .rounded(px(4.))
                            .bg(hex(if full {
                                marelle::CORAL
                            } else {
                                marelle::CITRON
                            })),
                    ),
            )
    });
    Some(
        div()
            .w_full()
            .flex()
            .flex_wrap()
            .gap(px(s.gap))
            .children(cells)
            .into_any_element(),
    )
}

/// A game: its cover, its name over how long it was left alone, its size,
/// then what can be done.
pub fn row(row: &Row, picture: Option<AnyElement>, s: Sizes, end: AnyElement) -> gpui::Div {
    let (w, h) = cover_size(s);
    div()
        .relative()
        .w_full()
        .p(px(10.))
        .rounded(px(14.))
        .bg(hex(marelle::PANEL))
        .flex()
        .items_center()
        .gap(px(s.gap + 2.))
        .child(
            div()
                .w(px(w))
                .h(px(h))
                .flex_none()
                .rounded(px(8.))
                .overflow_hidden()
                .bg(hex(marelle::RAISED))
                .flex()
                .items_center()
                .justify_center()
                .map(|d| match picture {
                    Some(picture) => d.child(picture),
                    None => d.child(marelle::mark(s.text * 1.6, hex(marelle::MUTE))),
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .text_size(px(s.text + 1.))
                        .line_height(px(s.text + 8.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(marelle::INK))
                        .child(row.group.game.title().to_string()),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(s.small + 1.))
                        .line_height(px(s.small + 8.))
                        .text_color(hex(marelle::MUTE))
                        .child(row.line()),
                ),
        )
        .child(
            div()
                .flex_none()
                .text_size(px(s.text + 1.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(marelle::INK))
                .child(size(row.place.size)),
        )
        .child(end)
}

pub fn cover_size(s: Sizes) -> (f32, f32) {
    (s.text * 2.8, s.text * 3.7)
}

/// The move under way: "42 %, encore 3 min".
pub fn moving(state: crate::services::game_transfer::State) -> String {
    let percent = crate::downloads_face::percent(state.progress);
    if state.eta == 0 {
        return percent;
    }
    let minutes = state.eta.div_ceil(60);
    if french() {
        format!("{percent}, encore {minutes} min")
    } else {
        format!("{percent}, {minutes} min left")
    }
}

/// What the list says when it is empty.
pub fn nothing(since: i64) -> &'static str {
    if disk_cleanup::looking() {
        say("Weighing your games…", "On pèse vos jeux…")
    } else if since > 0 {
        say(
            "No game was left alone that long.",
            "Aucun jeu délaissé depuis si longtemps.",
        )
    } else {
        say(
            "No game is installed on this PC.",
            "Aucun jeu installé sur ce PC.",
        )
    }
}
