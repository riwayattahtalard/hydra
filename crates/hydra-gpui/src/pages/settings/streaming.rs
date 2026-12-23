//! Dev-OS fork: "Play on another device" in General settings: putting this
//! PC's games in Sunshine's list, and the PCs Moonlight knows on this one
//! (services/streaming.rs).

use gpui::{Context, Entity, ParentElement, SharedString, Styled, div, prelude::*, px};
use gpui_elements::editable_text::{EditableTextState, TextChanged};

use super::{Group, SettingsPage, group};
use crate::components::text_field::{FieldTheme, password_field, text_field, text_state};
use crate::components::{ButtonTheme, button, toast};
use crate::marelle::{french, say};
use crate::services::streaming::{self, Report, SignIn, Status, Trouble};
use crate::theme::{self, hex};
use crate::ui_thread;

const SUNSHINE_SITE: &str = "https://app.lizardbyte.dev/Sunshine/";
const MOONLIGHT_SITE: &str = "https://moonlight-stream.org/";

struct Fields {
    username: Entity<EditableTextState>,
    password: Entity<EditableTextState>,
    _changes: [gpui::Subscription; 2],
}

#[derive(Default)]
pub struct Form {
    fields: Option<Fields>,
    visible: bool,
    busy: bool,
    asked: bool,
    status: Option<Status>,
}

fn trouble_text(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::Off => say(
            "Sunshine doesn't answer. Start it, then try again.",
            "Sunshine ne répond pas. Démarrez-le, puis réessayez.",
        ),
        Trouble::NoAccount => say(
            "Sunshine has no account yet. Open its page and create one, then type it here.",
            "Sunshine n'a pas encore de compte. Ouvrez sa page pour en créer un, puis tapez-le ici.",
        ),
        Trouble::Password => say(
            "Wrong user name or password for Sunshine.",
            "Nom d'utilisateur ou mot de passe de Sunshine incorrect.",
        ),
        Trouble::Other => say(
            "Sunshine refused the change. Its list may be half updated: try again.",
            "Sunshine a refusé le changement. Sa liste est peut-être à moitié à jour : réessayez.",
        ),
    }
}

fn done_text(report: Report) -> String {
    let Report {
        added,
        removed,
        total,
    } = report;
    if french() {
        let s = |n: usize| if n > 1 { "s" } else { "" };
        format!(
            "Liste à jour : {total} jeu{}, {added} ajouté{}, {removed} retiré{}",
            if total > 1 { "x" } else { "" },
            s(added),
            s(removed)
        )
    } else {
        format!("List updated: {total} games, {added} added, {removed} removed")
    }
}

fn note(text: impl Into<SharedString>) -> gpui::Div {
    div().text_color(hex(theme::MUTED)).child(text.into())
}

fn site(id: &'static str, label: &'static str, url: String) -> impl IntoElement {
    button(id, ButtonTheme::Outline)
        .label(label)
        .on_click(move |_, _, _| crate::services::checkout::open_external(&url))
}

impl SettingsPage {
    fn read_streaming(&mut self, cx: &mut Context<Self>) {
        self.streaming.asked = true;
        let weak = cx.entity().downgrade();
        ui_thread::spawn("streaming-status", streaming::status, move |status, cx| {
            let _ = weak.update(cx, |page, cx| {
                page.streaming.status = Some(status);
                cx.notify();
            });
        });
    }

    /// The settings open again: Sunshine may have started since.
    pub(super) fn forget_streaming(&mut self) {
        self.streaming.asked = false;
    }

    fn streaming_fields(
        &mut self,
        cx: &mut Context<Self>,
    ) -> (Entity<EditableTextState>, Entity<EditableTextState>) {
        let fields = self.streaming.fields.get_or_insert_with(|| {
            let (username, password) = (text_state(cx), text_state(cx));
            let changes = [&username, &password]
                .map(|state| cx.subscribe(state, |_, _, _: &TextChanged, cx| cx.notify()));
            Fields {
                username,
                password,
                _changes: changes,
            }
        });
        (fields.username.clone(), fields.password.clone())
    }

    /// Runs `work` on Sunshine's list, then says how it went.
    fn change_list(
        &mut self,
        work: impl FnOnce() -> Result<Report, Trouble> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.streaming.busy {
            return;
        }
        self.streaming.busy = true;
        cx.notify();
        let weak = cx.entity().downgrade();
        ui_thread::spawn("sunshine-list", work, move |result, cx| {
            let _ = weak.update(cx, |page, cx| {
                page.streaming.busy = false;
                if result.is_ok() {
                    // the password isn't kept on screen
                    page.streaming.fields = None;
                }
                page.read_streaming(cx);
                cx.notify();
            });
            match result {
                Ok(report) => toast::success(done_text(report), cx),
                Err(trouble) => toast::error(trouble_text(trouble), cx),
            }
        });
    }

    fn sign_in_row(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let (username, password) = self.streaming_fields(cx);
        let len = password.read(cx).as_str().chars().count();
        let ready = !username.read(cx).as_str().trim().is_empty() && len > 0;
        let (visible, busy) = (self.streaming.visible, self.streaming.busy);
        let weak = cx.entity().downgrade();
        div()
            .flex()
            .items_end()
            .gap(px(8.))
            .child(div().w(px(200.)).child(text_field(
                "sunshine-user",
                &username,
                say("Sunshine user name", "Utilisateur Sunshine"),
                FieldTheme::Primary,
            )))
            .child(div().w(px(220.)).child(password_field(
                "sunshine-password",
                &password,
                len,
                visible,
                say("Sunshine password", "Mot de passe Sunshine"),
                FieldTheme::Primary,
                move |_, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        page.streaming.visible = !page.streaming.visible;
                        cx.notify();
                    });
                },
            )))
            .child(
                button("sunshine-add", ButtonTheme::Primary)
                    .label(if busy {
                        say("Adding…", "Ajout en cours…")
                    } else {
                        say("Add my games", "Ajouter mes jeux")
                    })
                    .disabled(!ready || busy)
                    .on_click(cx.listener(move |page: &mut SettingsPage, _, _, cx| {
                        let sign_in = SignIn {
                            username: username.read(cx).as_str().trim().to_string(),
                            password: password.read(cx).as_str().to_string(),
                        };
                        let wanted = streaming::entries();
                        page.change_list(move || streaming::sync(Some(sign_in), &wanted), cx)
                    })),
            )
    }

    fn signed_in_row(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let busy = self.streaming.busy;
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                button("sunshine-update", ButtonTheme::Primary)
                    .label(if busy {
                        say("Updating…", "Mise à jour…")
                    } else {
                        say("Update the list", "Mettre la liste à jour")
                    })
                    .disabled(busy)
                    .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                        let wanted = streaming::entries();
                        page.change_list(move || streaming::sync(None, &wanted), cx)
                    })),
            )
            .child(
                button("sunshine-leave", ButtonTheme::Outline)
                    .label(say("Take my games out", "Retirer mes jeux"))
                    .disabled(busy)
                    .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                        page.change_list(streaming::leave, cx)
                    })),
            )
    }

    pub(super) fn streaming_section(&mut self, cx: &mut Context<Self>) -> Option<Group> {
        if !cfg!(windows) {
            return None;
        }
        if !self.streaming.asked {
            self.read_streaming(cx);
        }
        let status = self.streaming.status.clone().unwrap_or_default();
        let known = self.streaming.status.is_some();
        let section = group(say("Play on another device", "Jouer sur un autre appareil").into())
            .child(note(say(
                "This PC runs the game, the other device shows it: a ROG Ally on the couch, for example. Sunshine sends the picture from this PC, Moonlight receives it. Both are free.",
                "Ce PC fait tourner le jeu, l'autre appareil l'affiche : une ROG Ally sur le canapé, par exemple. Sunshine envoie l'image depuis ce PC, Moonlight la reçoit. Les deux sont gratuits.",
            )));
        if !known {
            return Some(section);
        }
        let section = if !(status.installed || status.running) {
            section
                .child(note(say(
                    "Sunshine isn't on this PC. Install it here to send games, and Moonlight on the other device.",
                    "Sunshine n'est pas sur ce PC. Installez-le ici pour envoyer des jeux, et Moonlight sur l'autre appareil.",
                )))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(site("sunshine-site", say("Get Sunshine", "Obtenir Sunshine"), SUNSHINE_SITE.into()))
                        .child(site("moonlight-site", say("Get Moonlight", "Obtenir Moonlight"), MOONLIGHT_SITE.into())),
                )
        } else if !status.running {
            section.child(note(say(
                "Sunshine is installed, but isn't running. Start it, then come back here.",
                "Sunshine est installé, mais ne tourne pas. Démarrez-le, puis revenez ici.",
            )))
        } else if status.username.is_some() {
            section
                .child(note(say(
                    "Your installed games are in Sunshine's list. It follows each time Marelle starts; your own entries there are left alone.",
                    "Vos jeux installés sont dans la liste de Sunshine. Elle suit à chaque démarrage de Marelle ; vos propres entrées ne sont pas touchées.",
                )))
                .child(self.signed_in_row(cx))
        } else {
            section
                .child(note(say(
                    "Sunshine is ready. Type the account of its own page to put your installed games in its list. The password stays on this PC, encrypted by Windows.",
                    "Sunshine est prêt. Tapez le compte de sa propre page pour mettre vos jeux installés dans sa liste. Le mot de passe reste sur ce PC, chiffré par Windows.",
                )))
                .child(self.sign_in_row(cx))
                .child(div().flex().child(site(
                    "sunshine-page",
                    say("Open Sunshine's page", "Ouvrir la page de Sunshine"),
                    streaming::page_url(),
                )))
        };
        let from = status.hosts.iter().map(|host| {
            let count = host.apps.len();
            format!(
                "{} ({count} {})",
                host.name,
                if french() {
                    if count > 1 { "jeux" } else { "jeu" }
                } else if count == 1 {
                    "game"
                } else {
                    "games"
                }
            )
        });
        let from: Vec<String> = from.collect();
        Some(section.when(status.moonlight, |d| {
            d.child(note(if from.is_empty() {
                say(
                    "Moonlight is on this device. Open it once to pair it with your PC: its games then get a \"Play from\" button here.",
                    "Moonlight est sur cet appareil. Ouvrez-le une fois pour l'associer à votre PC : ses jeux auront alors un bouton « Jouer depuis » ici.",
                )
                .to_string()
            } else {
                format!(
                    "{} {}. {}",
                    say("Moonlight knows", "Moonlight connaît"),
                    from.join(", "),
                    say(
                        "New games show up after opening Moonlight once.",
                        "Les nouveaux jeux apparaissent après avoir ouvert Moonlight une fois.",
                    )
                )
            }))
        }))
    }
}
