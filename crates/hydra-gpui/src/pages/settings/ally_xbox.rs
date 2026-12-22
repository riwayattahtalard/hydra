//! Dev-OS fork: ROG Ally / ROG Xbox Ally Xbox button settings (shown in
//! General settings only when running on an Ally).

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};

use super::look::checkbox;
use super::{SettingsPage, group};
use crate::screenshots::ally_xbox::{XboxAction, XboxButtonConfig};
use crate::services::prefs;
use crate::theme::{self, hex};

fn fr() -> bool {
    crate::app::i18n().language().starts_with("fr")
}

fn t(en: &'static str, fr_text: &'static str) -> &'static str {
    if fr() { fr_text } else { en }
}

fn action_label(action: XboxAction) -> &'static str {
    match action {
        XboxAction::OpenHydra => t("Open Marelle", "Ouvrir Marelle"),
        XboxAction::OpenBigPicture => t("Open Big Picture", "Ouvrir Big Picture"),
    }
}

fn next_action(action: XboxAction) -> XboxAction {
    let index = XboxAction::ALL
        .iter()
        .position(|a| *a == action)
        .unwrap_or(0);
    XboxAction::ALL[(index + 1) % XboxAction::ALL.len()]
}

fn save(config: XboxButtonConfig, cx: &mut Context<SettingsPage>) {
    prefs::update(config.to_json(), cx);
    cx.notify();
}

fn value_button(id: &'static str, label: impl Into<SharedString>) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px(px(12.))
        .h(px(32.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .border_1()
        .border_color(theme::border())
        .bg(hex(theme::DARK_BACKGROUND))
        .text_color(hex(theme::MUTED))
        .cursor_pointer()
        .hover(|s| s.opacity(theme::ACTIVE_OPACITY))
        .child(label.into())
}

impl SettingsPage {
    pub(super) fn ally_xbox_section(&mut self, cx: &mut Context<Self>) -> super::Group {
        let config = XboxButtonConfig::from_prefs(&prefs::get());
        let toggle = div()
            .id("ally-xbox-enabled-row")
            .flex()
            .items_start()
            .gap(px(8.))
            .map(super::group_checkbox)
            .cursor_pointer()
            .on_click(cx.listener(|_, _, _, cx| {
                let mut next = XboxButtonConfig::from_prefs(&prefs::get());
                next.enabled = !next.enabled;
                save(next, cx);
            }))
            .child(checkbox("ally-xbox-enabled", config.enabled, "", false))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .min_h(px(21.))
                            .text_color(hex(theme::BODY))
                            .map(super::look::label)
                            .child(t(
                                "Use the Xbox button to open Marelle (instead of Xbox)",
                                "Utiliser le bouton Xbox pour ouvrir Marelle (à la place de Xbox)",
                            )),
                    )
                    .child(
                        div()
                            .min_h(px(19.))
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(theme::with_alpha(hex(theme::BODY), 0.6))
                            .map(super::look::hint)
                            .child(t(
                                "Disables the Xbox Game Bar controller shortcut while Marelle is running and brings Marelle to the front on click.",
                                "Désactive le raccourci manette Xbox Game Bar tant que Marelle est lancé et affiche Marelle au premier plan lors d'un clic.",
                            )),
                    ),
            )
            .into_any_element();

        let mut grp = group("ROG Ally".into()).child(toggle);
        if config.enabled {
            let action_row: AnyElement = div()
                .flex()
                .items_center()
                .gap(px(12.))
                .when(super::look::on(), |d| d.justify_between())
                .child(
                    div()
                        .text_color(hex(theme::BODY))
                        .map(super::look::label)
                        .child(t("Xbox button action", "Action du bouton Xbox")),
                )
                .child(
                    value_button("ally-xbox-action", action_label(config.action)).on_click(
                        cx.listener(|_, _, _, cx| {
                            let mut next = XboxButtonConfig::from_prefs(&prefs::get());
                            next.action = next_action(next.action);
                            save(next, cx);
                        }),
                    ),
                )
                .into_any_element();
            grp = grp.child(action_row);
        }
        grp
    }
}
