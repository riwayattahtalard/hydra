//! Dev-OS fork: Marelle's own updates in General settings: the version, what
//! the updater is doing, and a check by hand.

use gpui::{Context, ParentElement, SharedString, Styled, div, px};

use super::{Group, SettingsPage, group};
use crate::components::{ButtonTheme, button};
use crate::marelle::say;
use crate::services::app_update::{self, Phase};
use crate::theme::{self, hex};

impl SettingsPage {
    pub(super) fn updates_section(&mut self, cx: &mut Context<Self>) -> Group {
        let phase = app_update::entity(cx).map_or(Phase::Hidden, |e| e.read(cx).phase.clone());
        let current = hydra_core::config::app_version();
        let line = match &phase {
            Phase::Hidden => format!(
                "Marelle {current}. {}",
                say(
                    "New versions download by themselves and are installed when you quit.",
                    "Les nouvelles versions se téléchargent toutes seules et s'installent quand vous quittez."
                )
            ),
            Phase::Downloading { version, progress } => format!(
                "{} {version} · {:.0} %",
                say("Downloading Marelle", "Téléchargement de Marelle"),
                progress * 100.
            ),
            Phase::Ready { version } => format!(
                "Marelle {version} {}",
                say(
                    "is ready. It is installed when you quit, or now with a restart.",
                    "est prête. Elle s'installe quand vous quittez, ou maintenant en redémarrant."
                )
            ),
            Phase::Manual { version, .. } => format!(
                "Marelle {version} {}",
                say(
                    "is out. This copy can't update itself: download it.",
                    "est sortie. Cette copie ne peut pas se mettre à jour seule : téléchargez-la."
                )
            ),
            Phase::Failed { version } => format!(
                "{} {version}.",
                say(
                    "Something went wrong with the update to",
                    "Un problème est survenu pendant la mise à jour vers"
                )
            ),
        };
        let checking = app_update::checking();
        let label = match &phase {
            Phase::Ready { .. } => say("Restart now", "Redémarrer maintenant"),
            Phase::Manual { .. } => say("Open the page", "Ouvrir la page"),
            Phase::Failed { .. } => say("Try again", "Réessayer"),
            _ if checking => say("Checking…", "Vérification…"),
            _ => say("Check for updates", "Rechercher des mises à jour"),
        };
        group(say("Updates", "Mises à jour").into()).child(
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(hex(theme::MUTED))
                        .child(SharedString::from(line)),
                )
                .child(
                    button("marelle-updates", ButtonTheme::Outline)
                        .label(label)
                        .disabled(checking || matches!(phase, Phase::Downloading { .. }))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            match &phase {
                                Phase::Ready { .. } => app_update::restart(cx),
                                Phase::Manual { .. } => app_update::open_release_page(cx),
                                Phase::Failed { .. } => app_update::try_again(cx),
                                _ => app_update::check_by_hand(cx),
                            }
                            cx.notify();
                        })),
                ),
        )
    }
}
