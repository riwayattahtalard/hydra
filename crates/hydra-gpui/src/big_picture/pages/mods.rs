//! Dev-OS fork: a port's mods and texture packs in Big Picture
//! (`/mods/<slug>`), from the port's page: A installs or turns one on and
//! off, X takes one out.

use gpui::{
    AnyElement, App, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img,
    prelude::*, px,
};
use hydra_bp_nav::layout::MODS_PAGE_REGION_ID;
use hydra_bp_nav::{FocusOverrideTarget, FocusOverrides};
use hydra_recomp::mod_stores::Found;
use hydra_recomp::mods::Installed;

use super::library::art;
use crate::big_picture::components::catalogue_tile::{self, Face};
use crate::big_picture::components::filter_panel::{focus_when_drawn, ring, settle_focus};
use crate::big_picture::components::vertical_game_card::cover_art;
use crate::big_picture::nav::{
    self, Handler, ItemActions,
    elements::{FocusItem, Group},
};
use crate::big_picture::theme;
use crate::bilan_face::{self, BIG_PICTURE};
use crate::marelle::{self, say};
use crate::mods_face as face;
use crate::services::port_mods::{self as mods, State};
use crate::theme::hex;

const SCROLL_ID: &str = "mods-page-scroll";

#[derive(Default)]
pub struct ModsPage {
    scroll: ScrollHandle,
    slug: Option<String>,
    /// The mod whose files were last offered: the focus goes to them once
    choosing: Option<String>,
}

fn picture(url: Option<&String>, scale: f32) -> Option<AnyElement> {
    let (w, h) = face::picture_size(BIG_PICTURE);
    match cover_art(url?, w, h, scale) {
        art::Art::Ready { image, .. } => Some(
            img(ImageSource::Render(image))
                .w(px(w))
                .h(px(h))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
        ),
        _ => None,
    }
}

fn end(text: impl Into<SharedString>) -> AnyElement {
    div()
        .flex_none()
        .w(px(210.))
        .pr(px(8.))
        .text_right()
        .text_size(px(BIG_PICTURE.small + 1.))
        .text_color(hex(marelle::MUTE))
        .child(text.into())
        .into_any_element()
}

fn focusable(
    id: String,
    label: String,
    act: Handler,
    more: Option<Handler>,
    row: gpui::Div,
) -> AnyElement {
    focusable_with(id, label, act, more, FocusOverrides::new(), row)
}

fn focusable_with(
    id: String,
    label: String,
    act: Handler,
    more: Option<Handler>,
    overrides: FocusOverrides,
    row: gpui::Div,
) -> AnyElement {
    let mut actions = ItemActions::default();
    actions.press.x = more;
    let focused = nav::is_focus_visible(&id);
    FocusItem::new(id.clone())
        .label(label)
        .actions(actions)
        .navigation_overrides(overrides)
        .primary(act.clone())
        .on_click(act)
        .wrap(
            row.id(SharedString::from(id))
                .children(focused.then(|| ring(14.))),
        )
        .into_any_element()
}

fn installed_row(m: &Installed, scale: f32) -> AnyElement {
    let (id, on) = (m.note.id.clone(), m.on);
    let gone = m.note.id.clone();
    let words = if on {
        say("On", "Activé")
    } else {
        say("Off", "Désactivé")
    };
    // what the player put there by hand is only taken out with a question,
    // in the main window
    let remove = (!m.own).then(|| Handler::new(move |_, _| mods::remove(gone.clone())));
    focusable(
        format!("mods-in-{}", m.note.id),
        m.note.name.clone(),
        Handler::new(move |_, _| mods::turn(id.clone(), !on)),
        remove,
        face::row(
            m.note.name.clone(),
            face::installed_line(m),
            picture(m.note.picture.as_ref(), scale),
            !on,
            None,
            BIG_PICTURE,
            end(words),
        ),
    )
}

fn found_rows(state: &State, m: &Found, scale: f32) -> Vec<AnyElement> {
    let job = state.jobs.get(&m.id).copied();
    let words = match job {
        Some(part) => crate::downloads_face::percent(f64::from(part)),
        None if state.has(m) => say("Installed", "Installé").into(),
        None => String::new(),
    };
    let wanted = m.clone();
    // the files are narrower than the mods, which the pad would go to first
    let picking = |id: &String| state.choosing.as_ref().is_some_and(|(at, _)| at == id);
    let above = state
        .found
        .iter()
        .position(|f| f.id == m.id)
        .and_then(|at| state.found.get(at.checked_sub(1)?))
        .filter(|before| picking(&before.id));
    let overrides = FocusOverrides {
        down: picking(&m.id).then(|| FocusOverrideTarget::item("mods-file-0")),
        up: above
            .and(state.choosing.as_ref())
            .and_then(|(_, files)| files.len().checked_sub(1))
            .map(|last| FocusOverrideTarget::item(format!("mods-file-{last}"))),
        ..FocusOverrides::new()
    };
    let mut rows = vec![focusable_with(
        format!("mods-get-{}", m.id),
        m.name.clone(),
        Handler::new(move |_, cx| mods::install(wanted.clone(), None, cx)),
        None,
        overrides,
        face::row(
            m.name.clone(),
            face::found_line(m),
            picture(m.picture.as_ref(), scale),
            false,
            job,
            BIG_PICTURE,
            end(words),
        ),
    )];
    if let Some((_, files)) = state.choosing.as_ref().filter(|(id, _)| id == &m.id) {
        rows.extend(files.iter().enumerate().map(|(i, file)| {
            let (found, wanted) = (m.clone(), file.clone());
            focusable(
                format!("mods-file-{i}"),
                face::file_name(file),
                Handler::new(move |_, cx| mods::install(found.clone(), Some(wanted.clone()), cx)),
                None,
                face::file_row(file, BIG_PICTURE, end(say("Pick", "Choisir"))),
            )
        }));
    }
    rows
}

fn choice(id: &str, words: &'static str, on: bool, act: Handler) -> AnyElement {
    catalogue_tile::choice(
        id,
        Face::Words(words.into()),
        on,
        FocusOverrides::new(),
        false,
        act,
    )
}

fn choices(state: &State) -> Vec<AnyElement> {
    let stores = state.stores();
    let mut choices = Vec::new();
    if stores.len() > 1 {
        choices.extend(stores.into_iter().map(|store| {
            choice(
                &format!("mods-store-{store:?}"),
                face::store_name(store),
                state.store == Some(store),
                Handler::new(move |_, cx| mods::pick_store(store, cx)),
            )
        }));
    }
    choices.extend([false, true].map(|newest| {
        choice(
            if newest {
                "mods-newest"
            } else {
                "mods-popular"
            },
            face::sort_name(newest),
            state.newest == newest,
            Handler::new(move |_, cx| mods::pick_sort(newest, cx)),
        )
    }));
    choices
}

fn note(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_size(px(BIG_PICTURE.small + 1.))
        .line_height(px(BIG_PICTURE.small + 8.))
        .text_color(hex(marelle::MUTE))
        .child(text.into())
}

fn list(rows: Vec<AnyElement>) -> gpui::Div {
    div().flex().flex_col().gap(px(10.)).children(rows)
}

fn content(state: &State, scale: f32) -> gpui::Div {
    let page = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(20.))
        .child(marelle::title(face::title(state), 36.).truncate())
        .child(note(face::explain()));
    if let Some(text) = face::absent(state) {
        return page.child(bilan_face::message(text, BIG_PICTURE));
    }
    let installed: Vec<AnyElement> = state
        .installed
        .iter()
        .map(|m| installed_row(m, scale))
        .collect();
    let page = page
        .child(face::heading(say("Installed", "Installés"), BIG_PICTURE))
        .map(|d| {
            if installed.is_empty() {
                d.child(note(say("No mod yet.", "Aucun mod pour l’instant.")))
            } else {
                d.child(list(installed))
            }
        });
    if state.store.is_none() {
        return page;
    }
    let head = Group::horizontal("mods-choices").scope(|| {
        catalogue_tile::heading(say("To discover", "À découvrir"), choices(state))
            .into_any_element()
    });
    let mut rows: Vec<AnyElement> = state
        .found
        .iter()
        .flat_map(|m| found_rows(state, m, scale))
        .collect();
    if state.failed || (state.more && !state.loading) {
        let failed = state.failed;
        rows.push(
            div()
                .flex()
                .justify_center()
                .child(choice(
                    "mods-more",
                    if failed {
                        say("Try again", "Réessayer")
                    } else {
                        say("Show more", "Afficher la suite")
                    },
                    false,
                    Handler::new(move |_, cx| {
                        if failed {
                            mods::retry(cx)
                        } else {
                            mods::show_more(cx)
                        }
                    }),
                ))
                .into_any_element(),
        );
    }
    page.child(head)
        .when_some(face::nothing_found(state), |d, text| d.child(note(text)))
        .child(list(rows))
}

impl ModsPage {
    /// The page was left: the next visit looks again.
    pub fn left(&mut self) {
        self.slug = None;
    }

    pub fn render(&mut self, slug: &str, window: &mut Window, cx: &mut App) -> AnyElement {
        if self.slug.as_deref() != Some(slug) {
            self.slug = Some(slug.to_string());
            mods::open(slug, cx);
        }
        let state = mods::state();
        let choosing = state.choosing.as_ref().map(|(id, _)| id.clone());
        if self.choosing != choosing {
            match (&choosing, self.choosing.take()) {
                (Some(_), _) => focus_when_drawn("mods-file-0"),
                // the files are gone: back to their mod
                (None, Some(id)) => focus_when_drawn(format!("mods-get-{id}")),
                (None, None) => {}
            }
            self.choosing = choosing;
        }
        settle_focus(window);
        let scale = window.scale_factor();
        Group::vertical(MODS_PAGE_REGION_ID)
            .scope(|| {
                let content = nav::elements::in_scroll(SCROLL_ID, || content(&state, scale));
                div()
                    .relative()
                    .size_full()
                    .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
                    .child(
                        div()
                            .id("mods-page")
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
