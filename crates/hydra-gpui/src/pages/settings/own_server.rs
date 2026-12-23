//! Dev-OS fork: "My server" in General settings: the server this PC runs
//! itself, or the address of one elsewhere (a Raspberry Pi), checked before
//! it is saved, then a restart. An empty one can take in all this PC's has.

use gpui::{Context, Entity, ParentElement, SharedString, Styled, div, prelude::*, px};
use gpui_elements::editable_text::{EditableTextState, TextChanged};
use hydra_core::local_server;
use hydra_core::own_server::{self, CheckError, Found, Server};

use super::{Group, SettingsPage, group};
use crate::app::tr;
use crate::components::modal::{self, Confirm};
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::components::{ButtonTheme, button, toast};
use crate::marelle::say;
use crate::theme::{self, hex};
use crate::ui_thread;

#[derive(Default)]
pub struct Form {
    address: Option<(Entity<EditableTextState>, gpui::Subscription)>,
    /// The invitation code of an empty server, to move there
    code: Option<Entity<EditableTextState>>,
    busy: bool,
    moving: bool,
    /// Whether this PC can run the server; asked once, on a worker
    available: Option<bool>,
}

fn save_failed(cx: &mut gpui::App) {
    toast::error(
        say(
            "The server couldn't be saved",
            "Le serveur n'a pas pu être enregistré",
        ),
        cx,
    );
}

fn restore() {
    if let Err(error) = own_server::save(own_server::saved()) {
        log::error!("own server: {error}");
    }
}

/// Saves the choice and restarts; a refused restart leaves it as it was.
fn switch_to(server: Option<Server>, cx: &mut gpui::App) {
    if let Err(error) = own_server::save(server.as_ref()) {
        log::error!("own server: {error}");
        save_failed(cx);
        return;
    }
    if !crate::services::app_update::restart_app(cx, |_| restore()) {
        restore();
    }
}

fn ask(server: Option<Server>, cx: &mut gpui::App) {
    let (title, description) = match &server {
        Some(server) if server.local => (
            say("Use this PC?", "Utiliser ce PC ?").to_string(),
            say(
                "Marelle restarts signed out, with a copy of your library, and runs its own server in the background while it is open. The catalogue downloads on its own, up to about 1 GB; the known games come first. Create an account there for the saves, friends and achievements. The day you have a Raspberry Pi, everything can move to it.",
                "Marelle redémarre déconnectée, avec une copie de votre bibliothèque, et fait tourner son propre serveur en arrière-plan tant qu'elle est ouverte. Le catalogue se télécharge tout seul, jusqu'à 1 Go environ ; les jeux connus arrivent en premier. Créez-y un compte pour les sauvegardes, les amis et les succès. Le jour où vous avez un Raspberry Pi, tout peut y être transféré.",
            )
            .to_string(),
        ),
        Some(server) => (
            say("Use this server?", "Utiliser ce serveur ?").to_string(),
            format!(
                "{}\n\n{}",
                server.address,
                say(
                    "Marelle restarts signed out, with a copy of your library. Sign in or create an account to send it to your server. What is on Hydra's servers stays there.",
                    "Marelle redémarre déconnectée, avec une copie de votre bibliothèque. Connectez-vous ou créez un compte pour l'envoyer sur votre serveur. Ce qui est sur les serveurs d'Hydra y reste.",
                )
            ),
        ),
        None => (
            say("Go back to Hydra's servers?", "Revenir aux serveurs d'Hydra ?").to_string(),
            say(
                "Marelle restarts with the library and the account you had there. Nothing is deleted from your server.",
                "Marelle redémarre avec la bibliothèque et le compte que vous aviez là-bas. Rien n'est supprimé de votre serveur.",
            )
            .to_string(),
        ),
    };
    let confirm = Confirm::new(
        SharedString::from(title),
        SharedString::from(description),
        SharedString::from(say("Restart", "Redémarrer")),
        tr("settings.cancel"),
        false,
        move |_, cx| switch_to(server.clone(), cx),
    );
    modal::confirm(confirm, cx);
}

fn ask_move(
    page: gpui::WeakEntity<SettingsPage>,
    target: Server,
    code: String,
    cx: &mut gpui::App,
) {
    let description = format!(
        "{}\n\n{}",
        target.address,
        say(
            "Your account, library, saves and pictures go there, then Marelle restarts on it, still signed in. A copy stays on this PC. The other server downloads its own catalogue.",
            "Votre compte, votre bibliothèque, vos sauvegardes et vos images y partent, puis Marelle redémarre dessus, toujours connectée. Une copie reste sur ce PC. L'autre serveur télécharge son propre catalogue.",
        )
    );
    let confirm = Confirm::new(
        SharedString::from(say(
            "Move to this server?",
            "Tout transférer sur ce serveur ?",
        )),
        SharedString::from(description),
        SharedString::from(say("Move", "Transférer")),
        tr("settings.cancel"),
        false,
        move |_, cx| start_move(page.clone(), target.clone(), code.clone(), cx),
    );
    modal::confirm(confirm, cx);
}

fn start_move(
    page: gpui::WeakEntity<SettingsPage>,
    target: Server,
    code: String,
    cx: &mut gpui::App,
) {
    let set_moving = move |moving, cx: &mut gpui::App| {
        let _ = page.update(cx, |page, cx| {
            page.own_server.moving = moving;
            cx.notify();
        });
    };
    set_moving(true, cx);
    let user_data = crate::app::core().native_dir.clone();
    let address = target.address.clone();
    ui_thread::spawn(
        "own-server-move",
        move || local_server::move_to(&user_data, &address, &code),
        move |result, cx| {
            set_moving(false, cx);
            match result {
                Ok(()) => moved(target, cx),
                Err(error) => toast::error(move_error(&error), cx),
            }
        },
    );
}

/// The other server has everything, under this PC's server's id: only the
/// address changes, and this can't be undone by refusing the restart.
fn moved(target: Server, cx: &mut gpui::App) {
    let Some(current) = own_server::saved() else {
        return;
    };
    let server = Server {
        address: target.address,
        local: false,
        ..current.clone()
    };
    if let Err(error) = own_server::save(Some(&server)) {
        log::error!("own server: {error}");
        save_failed(cx);
        return;
    }
    let later = |cx: &mut gpui::App| {
        toast::warning(
            say(
                "Everything was moved. Restart Marelle to use the new server.",
                "Tout est transféré. Redémarrez Marelle pour utiliser le nouveau serveur.",
            ),
            cx,
        )
    };
    if !crate::services::app_update::restart_app(cx, later) {
        later(cx);
    }
}

fn move_error(error: &str) -> &'static str {
    match error {
        "move/bad-code" => say(
            "Wrong invitation code. The Pi's installation shows it at the end.",
            "Code d'invitation incorrect. L'installation du Pi l'affiche à la fin.",
        ),
        "move/not-empty" => say(
            "This server already has accounts. Nothing was moved.",
            "Ce serveur a déjà des comptes. Rien n'a été transféré.",
        ),
        "move/older-server" => say(
            "That server is older than this one. Update it, then try again.",
            "Ce serveur est plus ancien que celui-ci. Mettez-le à jour, puis réessayez.",
        ),
        "move/unreachable" => say(
            "The connection to the server was lost. Nothing changed here: try again.",
            "La connexion au serveur a été perdue. Rien n'a changé ici : réessayez.",
        ),
        "request/rate-limited" => say(
            "Too many tries. Try again in half an hour.",
            "Trop d'essais. Réessayez dans une demi-heure.",
        ),
        _ => say(
            "The move failed. Nothing changed here.",
            "Le transfert a échoué. Rien n'a changé ici.",
        ),
    }
}

/// The support inbox, for an admin of the server.
fn inbox() -> Option<String> {
    crate::app::user_details()?
        .get("isAdmin")?
        .as_bool()?
        .then(own_server::inbox_url)?
}

impl SettingsPage {
    fn own_server_field(&mut self, cx: &mut Context<Self>) -> Entity<EditableTextState> {
        let (state, _) = self.own_server.address.get_or_insert_with(|| {
            let state = text_state(cx);
            let sub = cx.subscribe(&state, |_, _, _: &TextChanged, cx| cx.notify());
            (state, sub)
        });
        state.clone()
    }

    fn own_server_code(&mut self, cx: &mut Context<Self>) -> Entity<EditableTextState> {
        self.own_server
            .code
            .get_or_insert_with(|| text_state(cx))
            .clone()
    }

    /// Whether to offer this PC; false until the worker answered.
    fn this_pc_available(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(available) = self.own_server.available {
            return available;
        }
        self.own_server.available = Some(false);
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "own-server-available",
            local_server::available,
            move |available, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.own_server.available = Some(available);
                    cx.notify();
                });
            },
        );
        false
    }

    fn found(&mut self, found: Found, cx: &mut Context<Self>) {
        let from_here = own_server::saved().is_some_and(|server| server.local);
        if !(from_here && found.empty) {
            return ask(Some(own_server::following(found.server)), cx);
        }
        let code = self
            .own_server_code(cx)
            .read(cx)
            .as_str()
            .trim()
            .to_string();
        if code.is_empty() {
            toast::warning(
                say(
                    "This server is ready. Type its invitation code to move everything there.",
                    "Ce serveur est prêt. Tapez son code d'invitation pour tout y transférer.",
                ),
                cx,
            );
            return;
        }
        ask_move(cx.entity().downgrade(), found.server, code, cx);
    }

    fn check_own_server(&mut self, cx: &mut Context<Self>) {
        let typed = self.own_server_field(cx).read(cx).as_str().to_string();
        if self.own_server.busy || self.own_server.moving || typed.trim().is_empty() {
            return;
        }
        self.own_server.busy = true;
        cx.notify();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "own-server",
            move || own_server::check(&hydra_store::http_client(), &typed),
            move |result, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.own_server.busy = false;
                    cx.notify();
                });
                match result {
                    Ok(found) => {
                        let _ = weak.update(cx, |page, cx| page.found(found, cx));
                    }
                    Err(error) => toast::error(
                        match error {
                            CheckError::Address => say(
                                "This isn't an address. Example: 192.168.1.20:3000",
                                "Ce n'est pas une adresse. Exemple : 192.168.1.20:3000",
                            ),
                            CheckError::Unreachable => say(
                                "No answer. Check the address, and that the server is on.",
                                "Pas de réponse. Vérifiez l'adresse, et que le serveur est allumé.",
                            ),
                            CheckError::Other => say(
                                "Something answers there, but it isn't a Marelle server.",
                                "Quelque chose répond à cette adresse, mais ce n'est pas un serveur Marelle.",
                            ),
                        },
                        cx,
                    ),
                }
            },
        );
    }

    pub(super) fn own_server_section(&mut self, cx: &mut Context<Self>) -> Option<Group> {
        if own_server::overridden() {
            return None;
        }
        let current = own_server::saved();
        let local = current.is_some_and(|server| server.local);
        let note = match current {
            Some(server) if server.local => say(
                "Marelle runs its own server on this PC. Everything stays here, and works while Marelle is open. The day your Raspberry Pi is ready, type its address and its invitation code: your account, library and saves move there.",
                "Marelle fait tourner son propre serveur sur ce PC. Tout reste ici, et fonctionne tant que Marelle est ouverte. Le jour où votre Raspberry Pi est prêt, tapez son adresse et son code d'invitation : votre compte, votre bibliothèque et vos sauvegardes y sont transférés.",
            )
            .to_string(),
            Some(server) => format!(
                "{} {}",
                say("Marelle uses your server:", "Marelle utilise votre serveur :"),
                server.address
            ),
            None => say(
                "Your account, library and saves are on Hydra's servers. To keep them at home, let this PC be the server, or type the address of a Raspberry Pi that runs the Marelle server.",
                "Votre compte, votre bibliothèque et vos sauvegardes sont sur les serveurs d'Hydra. Pour les garder chez vous, faites de ce PC le serveur, ou tapez l'adresse d'un Raspberry Pi où tourne le serveur Marelle.",
            )
            .to_string(),
        };
        let state = self.own_server_field(cx);
        let empty = state.read(cx).as_str().trim().is_empty();
        let (busy, moving) = (self.own_server.busy, self.own_server.moving);
        let code = local.then(|| self.own_server_code(cx));
        let offer_this_pc = !local && self.this_pc_available(cx);
        Some(
            group(say("My server", "Mon serveur").into())
                .child(
                    div()
                        .text_color(hex(theme::MUTED))
                        .child(SharedString::from(note)),
                )
                .when(offer_this_pc, |d| {
                    d.child(
                        div().flex().child(
                            button("own-server-this-pc", ButtonTheme::Primary)
                                .label(say("Use this PC", "Utiliser ce PC"))
                                .on_click(|_, _, cx| {
                                    match local_server::choice(&crate::app::core().native_dir.clone()) {
                                        Ok(server) => ask(Some(own_server::following(server)), cx),
                                        Err(error) => {
                                            log::error!("local server: {error}");
                                            save_failed(cx);
                                        }
                                    }
                                }),
                        ),
                    )
                })
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap(px(8.))
                        .child(div().flex_1().min_w_0().max_w(px(360.)).child(text_field(
                            "own-server-address",
                            &state,
                            "192.168.1.20:3000",
                            FieldTheme::Primary,
                        )))
                        .when_some(code, |d, code| {
                            d.child(div().w(px(200.)).child(text_field(
                                "own-server-code",
                                &code,
                                say("Invitation code", "Code d'invitation"),
                                FieldTheme::Primary,
                            )))
                        })
                        .child(
                            button("own-server-use", ButtonTheme::Outline)
                                .label(if moving {
                                    say("Moving…", "Transfert en cours…")
                                } else if busy {
                                    say("Checking…", "Vérification…")
                                } else {
                                    say("Use this server", "Utiliser ce serveur")
                                })
                                .disabled(empty || busy || moving)
                                .on_click(cx.listener(|page: &mut SettingsPage, _, _, cx| {
                                    page.check_own_server(cx)
                                })),
                        )
                        .when(current.is_some(), |d| {
                            d.child(
                                button("own-server-leave", ButtonTheme::Outline)
                                    .label(say("Back to Hydra", "Revenir à Hydra"))
                                    .on_click(|_, _, cx| ask(None, cx)),
                            )
                        }),
                )
                .when_some(inbox(), |d, inbox| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(
                                button("own-server-inbox", ButtonTheme::Outline)
                                    .label(say("Open the inbox", "Ouvrir la boîte de réception"))
                                    .on_click(move |_, _, _| {
                                        crate::services::checkout::open_external(&inbox)
                                    }),
                            )
                            .child(div().flex_1().min_w_0().text_color(hex(theme::MUTED)).child(
                                say(
                                    "Support messages and bug reports of the people on your server.",
                                    "Les messages au support et les rapports de bug des personnes de votre serveur.",
                                ),
                            )),
                    )
                }),
        )
    }
}
