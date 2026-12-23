//! Dev-OS fork: the GOG card. The library itself is services/gog.rs.

use gpui::{App, SharedString};

use super::{Card, Profile, ProgressView, Tone, action, last_synced, t};
use crate::components::button::ButtonTheme;
use crate::components::modal::{self, Confirm};
use crate::marelle::{french, say};
use crate::services::gog::{self, Busy, Report, Trouble};

/// How many of the games without a page are named.
const NAMED: usize = 6;

pub(super) fn animating() -> bool {
    gog::shown().busy.is_some()
}

pub(super) fn on_action(action: &str, cx: &mut App) {
    match action {
        "connect" => gog::sign_in(cx),
        "cancel" => gog::cancel_sign_in(cx),
        "sync" => gog::sync(),
        "disconnect" => modal::confirm(
            Confirm::new(
                say("Unlink GOG?", "Délier GOG ?").into(),
                say(
                    "Your GOG games stay in the library. New ones will no longer be added.",
                    "Vos jeux GOG restent dans la bibliothèque. Les nouveaux n’y seront plus ajoutés.",
                )
                .into(),
                t("integration_disconnect"),
                t("cancel"),
                true,
                |_, cx| gog::sign_out(cx),
            ),
            cx,
        ),
        _ => {}
    }
}

fn trouble(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::SignedOut => say(
            "GOG wants you to sign in again.",
            "GOG demande de vous reconnecter.",
        ),
        Trouble::Offline => say(
            "GOG can’t be reached. Check your connection.",
            "GOG est injoignable. Vérifiez votre connexion.",
        ),
        Trouble::Site => say(
            "GOG didn’t answer as expected. Try again later.",
            "GOG n’a pas répondu comme prévu. Réessayez plus tard.",
        ),
        Trouble::Storage => say(
            "Your GOG account can’t be kept safely on this computer.",
            "Votre compte GOG ne peut pas être gardé en sûreté sur cet ordinateur.",
        ),
    }
}

/// What the last reading gave, in a line, then the games without a page.
fn report_lines(report: &Report) -> Vec<SharedString> {
    if report.owned == 0 {
        return vec![say("No game on this account.", "Aucun jeu sur ce compte.").into()];
    }
    let mut lines: Vec<SharedString> = vec![
        if french() {
            format!(
                "{} jeux GOG sur {} sont dans la bibliothèque.",
                report.placed, report.owned
            )
        } else {
            format!(
                "{} of {} GOG games are in the library.",
                report.placed, report.owned
            )
        }
        .into(),
    ];
    if !report.missing.is_empty() {
        let mut names = report.missing[..report.missing.len().min(NAMED)].join(", ");
        if report.missing.len() > NAMED {
            names.push('…');
        }
        lines.push(
            format!(
                "{} {names}",
                say("Not in the catalogue:", "Absents du catalogue :")
            )
            .into(),
        );
    }
    lines
}

pub(super) fn card() -> Card {
    let gog = gog::shown();
    let linked = gog.account.is_some();
    let again = gog.trouble == Some(Trouble::SignedOut);
    let (status, tone) = if again {
        (say("To reconnect", "À reconnecter").into(), Tone::Warning)
    } else if linked {
        (say("Linked", "Lié").into(), Tone::Success)
    } else {
        (t("integration_status_not_connected"), Tone::Neutral)
    };
    let mut actions = Vec::new();
    match gog.busy {
        Some(Busy::SigningIn) => actions.push(action(
            "cancel",
            t("cancel"),
            ButtonTheme::Outline,
            "",
            true,
        )),
        Some(Busy::Reading(..)) => {}
        None => {
            if !linked || again {
                actions.push(action(
                    "connect",
                    t(if linked {
                        "integration_reconnect"
                    } else {
                        "integration_connect"
                    }),
                    ButtonTheme::Primary,
                    "link",
                    true,
                ));
            } else {
                actions.push(action(
                    "sync",
                    t("integration_sync"),
                    ButtonTheme::Outline,
                    "sync",
                    true,
                ));
            }
            if linked {
                actions.push(action(
                    "disconnect",
                    t("integration_disconnect"),
                    ButtonTheme::Danger,
                    "",
                    true,
                ));
            }
        }
    }
    let mut messages: Vec<SharedString> = Vec::new();
    match gog.busy {
        Some(Busy::SigningIn) => messages.push(
            say(
                "Sign in to GOG in the window that opened.",
                "Connectez-vous à GOG dans la fenêtre qui s’est ouverte.",
            )
            .into(),
        ),
        Some(Busy::Reading(..)) => {}
        None => {
            messages.extend(gog.trouble.map(|e| trouble(e).into()));
            if linked && gog.synced_at.is_some() {
                messages.extend(report_lines(&gog.report));
            }
        }
    }
    let progress = match gog.busy {
        Some(Busy::Reading(at, total)) => Some(ProgressView {
            label: say("Reading your library", "Lecture de votre bibliothèque").into(),
            count: (total > 0).then(|| format!("{at} / {total}").into()),
            percent: (total > 0).then(|| at as f32 * 100. / total as f32),
        }),
        _ => None,
    };
    Card {
        id: "gog",
        title: "GOG".into(),
        status,
        tone,
        loading: false,
        actions,
        description: (!linked).then(|| {
            say(
                "Your GOG games in the library, with their play time, and those already installed ready to play.",
                "Vos jeux GOG dans la bibliothèque, avec leur temps de jeu, et ceux déjà installés prêts à jouer.",
            )
            .into()
        }),
        profile: gog.account.map(|name| Profile {
            avatar: None,
            username: name.into(),
            meta: last_synced(gog.synced_at),
        }),
        messages,
        hint: None,
        note: None,
        plain: None,
        progress,
    }
}
