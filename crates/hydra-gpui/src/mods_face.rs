//! Dev-OS fork: how a port's mods look in both modes (services/port_mods.rs):
//! a row for each, its picture, its name over a line about it, then what can
//! be done.

use gpui::{AnyElement, FontWeight, ParentElement, Styled, div, prelude::*, px, relative};
use hydra_recomp::mod_stores::{File, Found, Store};
use hydra_recomp::mods::Installed;

use crate::bilan_face::Sizes;
use crate::marelle::{self, french, say};
use crate::pages::recomp_words as words;
use crate::services::port_mods::State;
use crate::theme::hex;

pub fn picture_size(s: Sizes) -> (f32, f32) {
    (s.text * 6.4, s.text * 3.6)
}

pub fn store_name(store: Store) -> &'static str {
    match store {
        Store::Thunderstore => "Thunderstore",
        Store::GameBanana => "GameBanana",
    }
}

pub fn sort_name(newest: bool) -> &'static str {
    if newest {
        say("Newest", "Récents")
    } else {
        say("Popular", "Populaires")
    }
}

pub fn title(state: &State) -> String {
    if state.title.is_empty() {
        "Mods".into()
    } else {
        format!("Mods, {}", state.title)
    }
}

/// Said under the title.
pub fn explain() -> &'static str {
    say(
        "A change is read when the game starts next. Some games have a mods menu of their own to order them.",
        "Un changement est lu au prochain lancement du jeu. Certains jeux ont leur propre menu pour les ordonner.",
    )
}

/// What stands in the place of the lists, when there are none to show.
pub fn absent(state: &State) -> Option<&'static str> {
    if !state.known {
        return Some(say("Looking…", "Recherche…"));
    }
    (!state.reads_mods()).then(|| {
        say(
            "Install this port first: its mods then go here.",
            "Installez d’abord ce portage : ses mods iront ensuite ici.",
        )
    })
}

pub fn nothing_found(state: &State) -> Option<&'static str> {
    if !state.found.is_empty() {
        return None;
    }
    Some(if state.loading {
        say("Looking…", "Recherche…")
    } else if state.failed {
        say("The site didn’t answer.", "Le site n’a pas répondu.")
    } else if state.search.is_empty() {
        say(
            "Nothing for this game here yet.",
            "Rien pour ce jeu ici pour l’instant.",
        )
    } else {
        say("No mod by that name.", "Aucun mod de ce nom.")
    })
}

pub fn installed_line(m: &Installed) -> String {
    if m.own {
        return say("Added by hand", "Ajouté à la main").into();
    }
    let mut parts = Vec::new();
    if !m.note.author.is_empty() {
        parts.push(m.note.author.clone());
    }
    if !m.note.version.is_empty() {
        parts.push(format!("v{}", m.note.version.trim_start_matches('v')));
    }
    if parts.is_empty() {
        parts.push(say("From a file", "Depuis un fichier").into());
    }
    parts.join(", ")
}

pub fn found_line(m: &Found) -> String {
    let mut parts = Vec::new();
    if !m.author.is_empty() {
        parts.push(m.author.clone());
    }
    if let Some(n) = m.downloads {
        parts.push(format!(
            "{} {}",
            words::count(n),
            say("downloads", "téléchargements")
        ));
    } else if let Some(n) = m.likes.filter(|n| *n > 0) {
        parts.push(format!(
            "{} {}",
            words::count(n),
            if french() {
                "j’aime"
            } else if n == 1 {
                "like"
            } else {
                "likes"
            }
        ));
    }
    if let Some(date) = words::date(&m.updated) {
        parts.push(date);
    }
    parts.join(", ")
}

pub fn file_line(file: &File) -> String {
    let size = crate::downloads_face::size(file.size as f64);
    if file.words.is_empty() {
        size
    } else {
        format!("{}, {size}", file.name)
    }
}

pub fn file_name(file: &File) -> String {
    if file.words.is_empty() {
        file.name.clone()
    } else {
        file.words.clone()
    }
}

pub fn heading(text: &'static str, s: Sizes) -> gpui::Div {
    marelle::title(text, s.title)
}

/// A row; `quiet` for a mod that is off.
pub fn row(
    name: String,
    line: String,
    picture: Option<AnyElement>,
    quiet: bool,
    job: Option<f32>,
    s: Sizes,
    end: AnyElement,
) -> gpui::Div {
    let (w, h) = picture_size(s);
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
                .when(quiet, |d| d.opacity(0.45))
                .map(|d| match picture {
                    Some(picture) => d.child(picture),
                    None => d.child(marelle::mark(s.text * 1.5, hex(marelle::MUTE))),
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
                        .text_color(hex(if quiet { marelle::MUTE } else { marelle::INK }))
                        .child(name),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(s.small + 1.))
                        .line_height(px(s.small + 8.))
                        .text_color(hex(marelle::MUTE))
                        .child(line),
                )
                .when_some(job, |d, part| {
                    d.child(
                        div()
                            .mt(px(4.))
                            .w_full()
                            .h(px(5.))
                            .rounded(px(3.))
                            .bg(hex(marelle::RAISED))
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(part.clamp(0.02, 1.)))
                                    .rounded(px(3.))
                                    .bg(hex(marelle::CITRON)),
                            ),
                    )
                }),
        )
        .child(end)
}

/// A file to pick, under its mod.
pub fn file_row(file: &File, s: Sizes, end: AnyElement) -> gpui::Div {
    div()
        .relative()
        .ml(px(picture_size(s).0 + s.gap + 12.))
        .p(px(10.))
        .pl(px(16.))
        .rounded(px(12.))
        .bg(hex(marelle::SINK))
        .flex()
        .items_center()
        .gap(px(s.gap))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .text_size(px(s.text))
                        .line_height(px(s.text + 7.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(hex(marelle::INK))
                        .child(file_name(file)),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(s.small))
                        .line_height(px(s.small + 7.))
                        .text_color(hex(marelle::MUTE))
                        .child(file_line(file)),
                ),
        )
        .child(end)
}
