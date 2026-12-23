//! Dev-OS fork: a port's mods and texture packs (`/mods/<slug>`), from the
//! port's page.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, Entity, ImageSource, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, Render, RenderImage, ScrollWheelEvent, SharedString, StatefulInteractiveElement,
    Styled, StyledImage, Window, div, img, prelude::*, px,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_recomp::mod_stores::Found;
use hydra_recomp::mods::Installed;

use super::home::marelle_view::chip;
use crate::bilan_face::{self, WINDOW};
use crate::components::modal::{self, Confirm};
use crate::components::scroll_area::ScrollArea;
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::{ButtonTheme, button};
use crate::marelle::{self, say};
use crate::mods_face as face;
use crate::services::port_mods::{self as mods, State};
use crate::theme::hex;

pub struct ModsPage {
    scroll: ScrollArea,
    images: HashMap<String, Option<Arc<RenderImage>>>,
    search: Entity<EditableTextState>,
    _typed: gpui::Subscription,
}

fn note(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_size(px(15.))
        .line_height(px(20.))
        .text_color(hex(marelle::MUTE))
        .child(text.into())
}

impl ModsPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let search = text_state(cx);
        let typed = cx.subscribe(&search, |_, state, _: &TextChanged, cx| {
            let text = state.read(cx).as_str().to_string();
            mods::search(&text, cx);
        });
        ModsPage {
            scroll: ScrollArea::new(),
            images: HashMap::new(),
            search,
            _typed: typed,
        }
    }

    pub fn open(&mut self, slug: &str, cx: &mut Context<Self>) {
        self.scroll.reset();
        if mods::state().slug != slug {
            self.images.clear();
            self.search = text_state(cx);
            self._typed = cx.subscribe(&self.search, |_, state, _: &TextChanged, cx| {
                let text = state.read(cx).as_str().to_string();
                mods::search(&text, cx);
            });
        }
        mods::open(slug, cx);
        cx.notify();
    }

    fn image(&mut self, url: Option<&String>, cx: &mut Context<Self>) -> Option<AnyElement> {
        let url = url?;
        let (w, h) = face::picture_size(WINDOW);
        if !self.images.contains_key(url) {
            self.images.insert(url.clone(), None);
            let (this, key) = (cx.entity().downgrade(), url.clone());
            let device = (w * 1.5 * crate::app::scale()).ceil() as u32;
            crate::images::load_max_width(url.clone(), device, move |image, cx| {
                let _ = this.update(cx, |page, cx| {
                    page.images.insert(key, Some(image));
                    cx.notify();
                });
            });
        }
        let image = self.images.get(url)?.clone()?;
        Some(
            img(ImageSource::Render(image))
                .w(px(w))
                .h(px(h))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
        )
    }

    fn installed_row(&mut self, m: &Installed, cx: &mut Context<Self>) -> AnyElement {
        let picture = self.image(m.note.picture.as_ref(), cx);
        let id = |what: &str| SharedString::from(format!("mod-{what}-{}", m.note.id));
        let (key, on) = (m.note.id.clone(), m.on);
        let (gone, name, own) = (m.note.id.clone(), m.note.name.clone(), m.own);
        let end = div()
            .flex_none()
            .flex()
            .gap(px(8.))
            .when_some(m.note.page.clone(), |d, page| {
                d.child(
                    button(id("page"), ButtonTheme::Outline)
                        .label(say("Its page", "Sa page"))
                        .on_click(move |_, _, _| crate::services::checkout::open_external(&page)),
                )
            })
            .child(
                button(id("turn"), ButtonTheme::Outline)
                    .label(if on {
                        say("Turn off", "Désactiver")
                    } else {
                        say("Turn on", "Activer")
                    })
                    .on_click(move |_, _, _| mods::turn(key.clone(), !on)),
            )
            .child(
                button(id("remove"), ButtonTheme::Danger)
                    .label(say("Remove", "Retirer"))
                    .on_click(move |_, _, cx| ask_remove(gone.clone(), &name, own, cx)),
            )
            .into_any_element();
        face::row(
            m.note.name.clone(),
            face::installed_line(m),
            picture,
            !m.on,
            None,
            WINDOW,
            end,
        )
        .into_any_element()
    }

    fn found_row(&mut self, state: &State, m: &Found, cx: &mut Context<Self>) -> AnyElement {
        let picture = self.image(m.picture.as_ref(), cx);
        let id = |what: &str| SharedString::from(format!("mod-{what}-{}", m.id));
        let job = state.jobs.get(&m.id).copied();
        let page = m.page.clone();
        let wanted = m.clone();
        let there = state.has(m);
        let end = div()
            .flex_none()
            .flex()
            .gap(px(8.))
            .child(
                button(id("see"), ButtonTheme::Outline)
                    .label(say("See", "Voir"))
                    .on_click(move |_, _, _| crate::services::checkout::open_external(&page)),
            )
            .child(
                button(
                    id("get"),
                    if there {
                        ButtonTheme::Outline
                    } else {
                        ButtonTheme::Primary
                    },
                )
                .label(match job {
                    Some(part) => crate::downloads_face::percent(f64::from(part)),
                    None if there => say("Install again", "Réinstaller").into(),
                    None => say("Install", "Installer").to_string(),
                })
                .disabled(job.is_some())
                .on_click(move |_, _, cx| mods::install(wanted.clone(), None, cx)),
            )
            .into_any_element();
        let row = face::row(
            m.name.clone(),
            face::found_line(m),
            picture,
            false,
            job,
            WINDOW,
            end,
        );
        let files = state
            .choosing
            .as_ref()
            .filter(|(id, _)| id == &m.id)
            .map(|(_, files)| {
                files.iter().enumerate().map(|(i, file)| {
                    let (found, wanted) = (m.clone(), file.clone());
                    let end = button(("mod-file", i), ButtonTheme::Primary)
                        .label(say("Install", "Installer"))
                        .on_click(move |_, _, cx| {
                            mods::install(found.clone(), Some(wanted.clone()), cx)
                        })
                        .into_any_element();
                    face::file_row(file, WINDOW, end)
                })
            });
        let choosing = files.is_some();
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(row)
            .when(choosing, |d| {
                d.child(
                    note(say(
                        "This mod has several files. Pick the one you want:",
                        "Ce mod a plusieurs fichiers. Choisissez celui que vous voulez :",
                    ))
                    .ml(px(face::picture_size(WINDOW).0 + WINDOW.gap + 12.)),
                )
            })
            .children(files.into_iter().flatten())
            .into_any_element()
    }

    fn browse(&mut self, state: &State, cx: &mut Context<Self>) -> gpui::Div {
        let stores = state.stores();
        let several = stores.len() > 1;
        let head = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(200.))
                    .child(face::heading(say("To discover", "À découvrir"), WINDOW)),
            )
            .children(several.then(|| {
                div()
                    .flex()
                    .gap(px(8.))
                    .children(stores.into_iter().map(|store| {
                        chip(
                            SharedString::from(format!("mods-store-{store:?}")),
                            face::store_name(store).into(),
                            state.store == Some(store),
                        )
                        .on_click(move |_, _, cx| mods::pick_store(store, cx))
                    }))
            }))
            .children([false, true].map(|newest| {
                chip(
                    ("mods-sort", usize::from(newest)),
                    face::sort_name(newest).into(),
                    state.newest == newest,
                )
                .on_click(move |_, _, cx| mods::pick_sort(newest, cx))
            }))
            .child(div().w(px(240.)).child(text_field(
                "mods-search",
                &self.search,
                say("Search a mod", "Chercher un mod"),
                FieldTheme::Primary,
            )));
        let rows: Vec<AnyElement> = state
            .found
            .iter()
            .map(|m| self.found_row(state, m, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(head)
            .when_some(face::nothing_found(state), |d, text| d.child(note(text)))
            .child(div().flex().flex_col().gap(px(8.)).children(rows))
            .when(state.failed || (state.more && !state.loading), |d| {
                let failed = state.failed;
                d.child(
                    div().flex().justify_center().child(
                        button("mods-more", ButtonTheme::Outline)
                            .label(if failed {
                                say("Try again", "Réessayer")
                            } else {
                                say("Show more", "Afficher la suite")
                            })
                            .on_click(move |_, _, cx| {
                                if failed {
                                    mods::retry(cx)
                                } else {
                                    mods::show_more(cx)
                                }
                            }),
                    ),
                )
            })
    }
}

fn ask_remove(id: String, name: &str, own: bool, cx: &mut gpui::App) {
    let confirm = Confirm::new(
        SharedString::from(format!("{} {name} ?", say("Remove", "Retirer"))),
        SharedString::from(if own {
            say(
                "You added this file by hand: it is deleted from the mods folder, and Marelle can’t download it again.",
                "Vous avez ajouté ce fichier à la main : il est supprimé du dossier des mods, et Marelle ne pourra pas le retélécharger.",
            )
        } else {
            say(
                "Its files are deleted from the mods folder.",
                "Ses fichiers sont supprimés du dossier des mods.",
            )
        }),
        SharedString::from(say("Remove", "Retirer")),
        crate::app::tr("settings.cancel"),
        true,
        move |_, _| mods::remove(id.clone()),
    );
    modal::confirm(confirm, cx);
}

impl Render for ModsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = mods::state();
        let ready = state.reads_mods();
        let header = div()
            .flex()
            .items_end()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(marelle::title(face::title(&state), 36.).truncate())
                    .child(note(face::explain())),
            )
            .when(ready, |d| {
                d.child(
                    button("mods-folder", ButtonTheme::Outline)
                        .label(say("Open the folder", "Ouvrir le dossier"))
                        .on_click(|_, _, _| mods::open_folder()),
                )
                .child(
                    button("mods-add", ButtonTheme::Outline)
                        .label(say("Add a file", "Ajouter un fichier"))
                        .on_click(|_, _, _| mods::add_from_disk()),
                )
            });
        let column = div()
            .w_full()
            .px(px(28.))
            .pt(px(14.))
            .pb(px(28.))
            .flex()
            .flex_col()
            .gap(px(22.))
            .child(header)
            .map(|d| {
                if let Some(text) = face::absent(&state) {
                    return d.child(bilan_face::message(text, WINDOW));
                }
                let rows: Vec<AnyElement> = state
                    .installed
                    .iter()
                    .map(|m| self.installed_row(m, cx))
                    .collect();
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(14.))
                        .child(face::heading(say("Installed", "Installés"), WINDOW))
                        .when(rows.is_empty(), |d| {
                            d.child(note(say("No mod yet.", "Aucun mod pour l’instant.")))
                        })
                        .child(div().flex().flex_col().gap(px(8.)).children(rows)),
                )
                .when(state.store.is_some(), |d| d.child(self.browse(&state, cx)))
            });
        let body = self.scroll.render(Instant::now(), window, column);
        div()
            .id("mods-page")
            .size_full()
            .on_scroll_wheel(
                cx.listener(|page: &mut Self, event: &ScrollWheelEvent, _, cx| {
                    if page.scroll.wheel(event) {
                        cx.notify();
                    }
                }),
            )
            .child(body)
    }
}
