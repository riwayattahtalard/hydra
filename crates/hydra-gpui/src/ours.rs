//! Dev-OS fork: Marelle runs without the company behind Hydra. No update
//! feed or reports, no changelog, no themes and their shop, no payments,
//! gifts or Recap, no support team of theirs. The upstream code stays in
//! place behind this switch, so merges stay small.

use gpui::App;

use crate::components::toast;
use crate::marelle::say;

/// What Hydra's company offers around its app.
pub const HYDRA_COMPANY: bool = false;

/// The notification of a server's admin: somebody wrote to support.
pub fn support_notification(name: String) -> (String, String) {
    (
        say("New support message", "Nouveau message au support").into(),
        format!(
            "{name} {}",
            say(
                "is waiting for your answer. Open the inbox in Settings > General.",
                "attend votre réponse. Ouvrez la boîte de réception dans Réglages > Général."
            )
        ),
    )
}

/// In place of the subscription's page: what the feature needs here.
pub fn explain_locked(cx: &mut App) {
    let line = if hydra_core::own_server::saved().is_some() {
        say(
            "Sign in to your account to use this.",
            "Connectez-vous à votre compte pour utiliser cette fonction.",
        )
    } else {
        say(
            "This needs your own server: Settings > General > My server.",
            "Cette fonction demande votre serveur : Réglages > Général > Mon serveur.",
        )
    };
    toast::warning(line, cx);
}
