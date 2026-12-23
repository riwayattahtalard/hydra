//! Dev-OS fork: the daily copies of this PC's own server, and putting one
//! back, under "My server" in General settings.

use gpui::{Context, ParentElement, SharedString, Styled, div, px};
use hydra_core::local_server::{self, Backup};

use super::SettingsPage;
use crate::app::tr;
use crate::components::modal::{self, Confirm};
use crate::components::{ButtonTheme, button, toast};
use crate::marelle::say;
use crate::theme::{self, hex};
use crate::ui_thread;

#[derive(Default)]
pub struct Copies {
    /// None until the worker read the folder
    found: Option<Vec<Backup>>,
    asked: bool,
    /// The one being put back
    restoring: bool,
}

/// `2026-12-23` as the language writes it.
fn day_label(backup: &Backup) -> String {
    let Some(day) = &backup.day else {
        return say("Before the last restore", "Avant la dernière restauration").into();
    };
    chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").map_or_else(
        |_| day.clone(),
        |date| {
            date.format(if crate::marelle::french() {
                "%d/%m/%Y"
            } else {
                "%Y-%m-%d"
            })
            .to_string()
        },
    )
}

fn size_label(bytes: u64) -> String {
    let mb = bytes as f64 / (1024. * 1024.);
    if crate::marelle::french() {
        format!("{mb:.1} Mo").replace('.', ",")
    } else {
        format!("{mb:.1} MB")
    }
}

fn error_text(error: &str) -> &'static str {
    if error.contains("restore/damaged") {
        say(
            "This copy is damaged. Nothing changed: try another day.",
            "Cette copie est abîmée. Rien n'a changé : essayez un autre jour.",
        )
    } else {
        say(
            "The copy couldn't be restored. Nothing changed.",
            "La copie n'a pas pu être restaurée. Rien n'a changé.",
        )
    }
}

impl SettingsPage {
    fn read_copies(&mut self, cx: &mut Context<Self>) {
        self.copies.asked = true;
        let weak = cx.entity().downgrade();
        let dir = crate::app::core().native_dir.clone();
        ui_thread::spawn(
            "server-backups",
            move || local_server::backups(&dir),
            move |found, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.copies.found = Some(found);
                    cx.notify();
                });
            },
        );
    }

    /// The settings open again: a new day may have its copy.
    pub(super) fn forget_copies(&mut self) {
        self.copies.asked = false;
    }

    fn ask_restore(&mut self, backup: Backup, cx: &mut Context<Self>) {
        let page = cx.entity().downgrade();
        let confirm = Confirm::new(
            SharedString::from(format!(
                "{} {} ?",
                say("Restore the copy:", "Restaurer la copie :"),
                day_label(&backup)
            )),
            SharedString::from(say(
                "Accounts, play time, collections and saves go back to that day. What was done since is kept in one more copy, \"Before the last restore\". You stay signed in.",
                "Les comptes, le temps de jeu, les collections et les sauvegardes reviennent à ce jour-là. Ce qui a été fait depuis est gardé dans une copie de plus, « Avant la dernière restauration ». Vous restez connecté.",
            )),
            SharedString::from(say("Restore", "Restaurer")),
            tr("settings.cancel"),
            false,
            move |_, cx| {
                let _ = page.update(cx, |page, cx| page.restore_copy(backup.clone(), cx));
            },
        );
        modal::confirm(confirm, cx);
    }

    fn restore_copy(&mut self, backup: Backup, cx: &mut Context<Self>) {
        if self.copies.restoring {
            return;
        }
        self.copies.restoring = true;
        cx.notify();
        let weak = cx.entity().downgrade();
        let dir = crate::app::core().native_dir.clone();
        ui_thread::spawn(
            "server-restore",
            move || local_server::restore(&dir, &backup.file),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.copies.restoring = false;
                    page.read_copies(cx);
                    cx.notify();
                });
                match result {
                    Ok(()) => toast::success(
                        say("The copy is back in place", "La copie est restaurée"),
                        cx,
                    ),
                    Err(error) => toast::error(error_text(&error), cx),
                }
            },
        );
    }

    /// The copies, when this PC is the server.
    pub(super) fn copies_section(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        if !self.copies.asked {
            self.read_copies(cx);
        }
        let restoring = self.copies.restoring;
        let found = self.copies.found.clone().unwrap_or_default();
        let note = if found.is_empty() {
            say(
                "Backup copies: one a day while Marelle is open, the last 7 are kept. The first comes a few seconds after the start.",
                "Copies de secours : une par jour quand Marelle est ouverte, les 7 dernières sont gardées. La première arrive quelques secondes après le démarrage.",
            )
        } else {
            say(
                "Backup copies: one a day while Marelle is open, the last 7 are kept. They are on this disk: copy the folder elsewhere from time to time.",
                "Copies de secours : une par jour quand Marelle est ouverte, les 7 dernières sont gardées. Elles sont sur ce disque : copiez le dossier ailleurs de temps en temps.",
            )
        };
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().text_color(hex(theme::MUTED)).child(note))
            .children(found.into_iter().enumerate().map(|(index, backup)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(SharedString::from(day_label(&backup))),
                    )
                    .child(
                        div()
                            .text_color(hex(theme::MUTED))
                            .child(SharedString::from(size_label(backup.bytes))),
                    )
                    .child(
                        button(("server-copy", index), ButtonTheme::Outline)
                            .label(if restoring {
                                say("Restoring…", "Restauration…")
                            } else {
                                say("Restore", "Restaurer")
                            })
                            .disabled(restoring)
                            .on_click(cx.listener(move |page: &mut SettingsPage, _, _, cx| {
                                page.ask_restore(backup.clone(), cx)
                            })),
                    )
            }))
    }
}
