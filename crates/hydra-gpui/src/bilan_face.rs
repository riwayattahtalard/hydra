//! Dev-OS fork: how the bilan looks in both modes: the figures in tiles, one
//! bar a day or a month, the games by time, and the ones finished.

use gpui::{
    AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
    div, prelude::*, px,
};

use crate::marelle::{self, say};
use crate::services::bilan::{Bilan, BilanGame, Period, month_name};
use crate::theme::hex;

/// The sizes of a mode.
#[derive(Clone, Copy)]
pub struct Sizes {
    pub text: f32,
    pub small: f32,
    pub figure: f32,
    pub title: f32,
    pub gap: f32,
    pub chart: f32,
}

pub const WINDOW: Sizes = Sizes {
    text: 15.,
    small: 13.,
    figure: 28.,
    title: 22.,
    gap: 14.,
    chart: 170.,
};
pub const BIG_PICTURE: Sizes = Sizes {
    text: 18.,
    small: 15.,
    figure: 34.,
    title: 26.,
    gap: 18.,
    chart: 210.,
};

/// How a mode draws a picture and makes a game's row answer.
pub trait Host {
    fn picture(&mut self, url: &str, width: f32, height: f32) -> Option<AnyElement>;
    fn game(&mut self, id: String, game: &BilanGame, row: gpui::Div) -> AnyElement;
}

fn hours(seconds: f64) -> String {
    marelle::hours(seconds * 1000.)
}

/// "2026-08-15" as "15 August".
fn day_words(day: &str) -> String {
    let part = |range| day.get(range).and_then(|p: &str| p.parse::<u32>().ok());
    match (part(5..7), part(8..10)) {
        (Some(month), Some(1)) if marelle::french() => format!("1er {}", month_name(month)),
        (Some(month), Some(day)) => format!("{day} {}", month_name(month)),
        _ => day.to_string(),
    }
}

fn tile(value: String, line: String, s: Sizes) -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .px(px(s.gap + 4.))
        .py(px(s.gap))
        .rounded(px(16.))
        .bg(hex(marelle::PANEL))
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(marelle::title(value, s.figure).truncate())
        .child(
            div()
                .text_size(px(s.small + 1.))
                .line_height(px(s.small + 8.))
                .text_color(hex(marelle::MUTE))
                .truncate()
                .child(line),
        )
        .into_any_element()
}

fn figures(bilan: &Bilan, s: Sizes) -> AnyElement {
    let plural = |n: u32, one: &'static str, more: &'static str| {
        String::from(if n > 1 { more } else { one })
    };
    let mut tiles = vec![
        tile(hours(bilan.seconds), say("played", "de jeu").into(), s),
        tile(
            bilan.days.to_string(),
            plural(
                bilan.days,
                say("day with a game", "jour joué"),
                say("days with a game", "jours joués"),
            ),
            s,
        ),
        tile(
            bilan.games.to_string(),
            plural(
                bilan.games,
                say("game", "jeu lancé"),
                say("games", "jeux lancés"),
            ),
            s,
        ),
        tile(
            bilan.achievements.to_string(),
            plural(
                bilan.achievements,
                say("achievement", "succès"),
                say("achievements", "succès"),
            ),
            s,
        ),
        tile(
            bilan.streak.to_string(),
            plural(
                bilan.streak,
                say("day in a row", "jour de suite"),
                say("days in a row", "jours de suite"),
            ),
            s,
        ),
    ];
    if let Some(longest) = &bilan.longest_day {
        tiles.push(tile(
            hours(longest.seconds),
            format!("{} {}", say("on", "le"), day_words(&longest.day)),
            s,
        ));
    }
    div()
        .w_full()
        .flex()
        .gap(px(s.gap))
        .children(tiles)
        .into_any_element()
}

/// A bar's name: "March", "9 March".
fn bar_name(period: Period, index: usize) -> String {
    let n = index as u32 + 1;
    if period.month == 0 {
        month_name(n).into()
    } else {
        day_words(&format!("{:04}-{:02}-{n:02}", period.year, period.month))
    }
}

/// The name under a bar; most days of a month go without.
fn tick(period: Period, index: usize) -> Option<String> {
    if period.month == 0 {
        const SHORT: [(&str, &str); 12] = [
            ("Jan", "janv"),
            ("Feb", "févr"),
            ("Mar", "mars"),
            ("Apr", "avr"),
            ("May", "mai"),
            ("Jun", "juin"),
            ("Jul", "juil"),
            ("Aug", "août"),
            ("Sep", "sept"),
            ("Oct", "oct"),
            ("Nov", "nov"),
            ("Dec", "déc"),
        ];
        return SHORT.get(index).map(|(en, fr)| say(en, fr).into());
    }
    let day = index + 1;
    (day == 1 || day.is_multiple_of(5)).then(|| day.to_string())
}

/// One series, so no legend: the title names it. The highest bar carries its
/// value; the others say theirs under the pointer.
fn chart(bilan: &Bilan, period: Period, s: Sizes, tips: bool) -> AnyElement {
    let most = bilan.bars.iter().copied().fold(0., f64::max);
    let peak = bilan.bars.iter().position(|v| *v == most && most > 0.);
    let label_h = s.small + 8.;
    let columns = bilan.bars.iter().enumerate().map(|(i, &seconds)| {
        let share = if most > 0. { seconds / most } else { 0. } as f32;
        let height = (share * s.chart).max(if seconds > 0. { 3. } else { 0. });
        let name = bar_name(period, i);
        let label = |text: String, ink: u32| {
            div()
                .w_full()
                .h(px(label_h))
                .flex()
                .justify_center()
                .text_size(px(s.small))
                .line_height(px(label_h))
                .text_color(hex(ink))
                .whitespace_nowrap()
                .child(text)
        };
        let column = div()
            .id(("bilan-bar", i))
            .group("bilan-bar")
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .justify_end()
            .items_center()
            .child(label(
                if peak == Some(i) {
                    hours(seconds)
                } else {
                    String::new()
                },
                marelle::INK,
            ))
            .child(
                div()
                    .w_full()
                    .max_w(px(46.))
                    .h(px(height))
                    .rounded_t(px(4.))
                    .bg(hex(marelle::CITRON))
                    .group_hover("bilan-bar", |d| d.bg(hex(marelle::CITRON_LIGHT))),
            )
            .child(div().w_full().h(px(1.)).bg(hex(marelle::RAISED)))
            .child(label(tick(period, i).unwrap_or_default(), marelle::MUTE));
        if tips {
            crate::components::tooltip::attach(
                column,
                SharedString::from(format!("bilan-bar-{i}")),
                format!("{name} : {}", hours(seconds)),
                crate::components::tooltip::Place::Top,
            )
            .into_any_element()
        } else {
            column.into_any_element()
        }
    });
    panel(
        if period.month == 0 {
            say("Time played, month by month", "Temps de jeu, mois par mois")
        } else {
            say("Time played, day by day", "Temps de jeu, jour par jour")
        },
        s,
    )
    .child(
        div()
            .w_full()
            .h(px(s.chart + 2. * label_h + 1.))
            .flex()
            .gap(px(if period.month == 0 { 12. } else { 3. }))
            .children(columns),
    )
    .into_any_element()
}

fn panel(title: &'static str, s: Sizes) -> gpui::Div {
    div()
        .w_full()
        .p(px(s.gap + 6.))
        .rounded(px(18.))
        .bg(hex(marelle::PANEL))
        .flex()
        .flex_col()
        .gap(px(s.gap))
        .child(marelle::title(title, s.title))
}

fn top_row(
    index: usize,
    game: &BilanGame,
    most: f64,
    s: Sizes,
    host: &mut impl Host,
) -> AnyElement {
    let (w, h) = (s.text * 2.6, s.text * 3.5);
    let picture = game
        .cover_image_url
        .as_deref()
        .and_then(|url| host.picture(url, w, h));
    let share = if most > 0. {
        (game.seconds / most) as f32
    } else {
        0.
    };
    let days = if game.days > 1 {
        format!("{} {}", game.days, say("days", "jours"))
    } else {
        say("1 day", "1 jour").into()
    };
    let row = div()
        .relative()
        .w_full()
        .p(px(8.))
        .rounded(px(12.))
        .flex()
        .items_center()
        .gap(px(s.gap))
        .child(
            div()
                .w(px(s.text * 1.5))
                .flex_none()
                .text_right()
                .text_size(px(s.text))
                .text_color(hex(marelle::MUTE))
                .child((index + 1).to_string()),
        )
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
                .gap(px(7.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(s.text))
                                .line_height(px(s.text + 6.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(hex(marelle::INK))
                                .child(game.title.clone()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(s.small))
                                .text_color(hex(marelle::MUTE))
                                .child(days),
                        )
                        .child(
                            div()
                                .w(px(s.text * 4.4))
                                .flex_none()
                                .text_right()
                                .text_size(px(s.text))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(hex(marelle::INK))
                                .child(hours(game.seconds)),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(6.))
                        .rounded(px(3.))
                        .bg(hex(marelle::RAISED))
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(share.clamp(0.01, 1.)))
                                .rounded(px(3.))
                                .bg(hex(marelle::CITRON)),
                        ),
                ),
        );
    host.game(format!("bilan-top-{index}"), game, row)
}

fn finished_card(index: usize, game: &BilanGame, s: Sizes, host: &mut impl Host) -> AnyElement {
    let (w, h) = (s.text * 7.2, s.text * 9.6);
    let picture = game
        .cover_image_url
        .as_deref()
        .and_then(|url| host.picture(url, w, h));
    let card = div()
        .relative()
        .w(px(w))
        .flex_none()
        .rounded(px(12.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .w_full()
                .h(px(h))
                .rounded(px(12.))
                .overflow_hidden()
                .bg(hex(marelle::RAISED))
                .flex()
                .items_center()
                .justify_center()
                .map(|d| match picture {
                    Some(picture) => d.child(picture),
                    None => d.child(marelle::mark(40., hex(marelle::MUTE))),
                }),
        )
        .child(
            div()
                .w_full()
                .truncate()
                .text_size(px(s.small + 1.))
                .line_height(px(s.small + 7.))
                .text_color(hex(marelle::INK))
                .child(game.title.clone()),
        );
    host.game(format!("bilan-finished-{index}"), game, card)
}

/// Everything under the title. `finished` fit in the row.
pub fn body(
    bilan: &Bilan,
    period: Period,
    s: Sizes,
    fit: usize,
    tips: bool,
    host: &mut impl Host,
) -> AnyElement {
    if bilan.seconds <= 0. && bilan.finished.is_empty() {
        return message(
            say(
                "Nothing was played then.",
                "Aucune partie sur cette période.",
            ),
            s,
        );
    }
    let most = bilan.top.first().map_or(0., |g| g.seconds);
    let top: Vec<AnyElement> = bilan
        .top
        .iter()
        .enumerate()
        .map(|(i, game)| top_row(i, game, most, s, host))
        .collect();
    let finished: Vec<AnyElement> = bilan
        .finished
        .iter()
        .take(fit)
        .enumerate()
        .map(|(i, game)| finished_card(i, game, s, host))
        .collect();
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(s.gap))
        .child(figures(bilan, s))
        .child(chart(bilan, period, s, tips))
        .when(!top.is_empty(), |d| {
            d.child(
                panel(say("Your games", "Vos jeux"), s)
                    .child(div().w_full().flex().flex_col().gap(px(2.)).children(top)),
            )
        })
        .when(!finished.is_empty(), |d| {
            d.child(
                panel(say("Finished", "Terminés"), s)
                    .child(div().flex().gap(px(s.gap)).children(finished)),
            )
        })
        .into_any_element()
}

pub fn message(text: &'static str, s: Sizes) -> AnyElement {
    div()
        .w_full()
        .py(px(72.))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(14.))
        .child(marelle::mark(64., hex(marelle::RAISED)))
        .child(
            div()
                .text_size(px(s.text))
                .text_color(hex(marelle::MUTE))
                .child(text),
        )
        .into_any_element()
}
