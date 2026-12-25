//! Dev-OS fork: the ROG Ally M1/M2 settings (in the screenshots panel).
//! Each value is a button that cycles through its choices, so the section
//! keeps no state of its own on the settings page.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use serde_json::Map;

use super::SettingsPage;
use crate::screenshots::ally::{Action, AllyConfig, ButtonConfig, KEYS};
use crate::services::prefs;
use crate::theme::{self, hex};

fn fr() -> bool {
    crate::app::i18n().language().starts_with("fr")
}

fn t(en: &'static str, fr_text: &'static str) -> &'static str {
    if fr() { fr_text } else { en }
}

fn action_label(action: Action) -> &'static str {
    match action {
        Action::None => t("Nothing", "Rien"),
        Action::Screenshot => t("Screenshot", "Capture d'écran"),
        Action::QuitGame => t("Quit the game", "Quitter le jeu"),
        Action::OpenHydra => t("Open Marelle", "Ouvrir Marelle"),
        Action::OpenBigPicture => t("Open Big Picture", "Ouvrir Big Picture"),
        Action::ToggleOverlay => t("Open the overlay", "Ouvrir l'overlay"),
    }
}

fn key_label(key: &str) -> &'static str {
    match key {
        "original" => t("Default (ASUS)", "Par défaut (ASUS)"),
        "semicolon" => ";",
        "slash" => "/",
        "f11" => "F11",
        "f12" => "F12",
        "scrollLock" => t("Scroll Lock", "Arrêt défil"),
        "insert" => t("Insert", "Inser"),
        _ => "?",
    }
}

fn next_key(key: &str) -> String {
    let index = KEYS.iter().position(|(id, _)| *id == key).unwrap_or(0);
    KEYS[(index + 1) % KEYS.len()].0.to_string()
}

fn next_action(action: Action) -> Action {
    let index = Action::ALL.iter().position(|a| *a == action).unwrap_or(0);
    Action::ALL[(index + 1) % Action::ALL.len()]
}

fn save(config: &AllyConfig, cx: &mut Context<SettingsPage>) {
    prefs::update(
        Map::from_iter([("allyBackButtons".to_string(), config.to_json())]),
        cx,
    );
    cx.notify();
}

fn value_button(id: String, label: impl Into<SharedString>) -> gpui::Stateful<gpui::Div> {
    div()
        .id(gpui::ElementId::Name(id.into()))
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

fn label(text: &'static str) -> gpui::Div {
    div()
        .w(px(130.))
        .flex_none()
        .text_color(hex(theme::BODY))
        .child(text)
}

/// One button's row: its key, short press and long press.
fn button_rows(
    name: &'static str,
    pick: fn(&mut AllyConfig) -> &mut ButtonConfig,
    config: &AllyConfig,
    cx: &mut Context<SettingsPage>,
) -> gpui::Div {
    let mut copy = config.clone();
    let current = pick(&mut copy).clone();
    let row = |title: &'static str| div().flex().items_center().gap(px(12.)).child(label(title));
    let id = |part: &str| format!("ally-{name}-{part}");
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(hex(theme::MUTED))
                .child(name),
        )
        .child(row(t("Key sent", "Touche envoyée")).child(
            value_button(id("key"), key_label(&current.key)).on_click(cx.listener(
                move |_, _, _, cx| {
                    let mut next = AllyConfig::from_prefs(&prefs::get());
                    let button = pick(&mut next);
                    button.key = next_key(&button.key);
                    save(&next, cx);
                },
            )),
        ))
        .child(row(t("Short press", "Appui court")).child(
            value_button(id("short"), action_label(current.short_press)).on_click(cx.listener(
                move |_, _, _, cx| {
                    let mut next = AllyConfig::from_prefs(&prefs::get());
                    let button = pick(&mut next);
                    button.short_press = next_action(button.short_press);
                    save(&next, cx);
                },
            )),
        ))
        .child(row(t("Long press", "Appui long")).child(
            value_button(id("long"), action_label(current.long_press)).on_click(cx.listener(
                move |_, _, _, cx| {
                    let mut next = AllyConfig::from_prefs(&prefs::get());
                    let button = pick(&mut next);
                    button.long_press = next_action(button.long_press);
                    save(&next, cx);
                },
            )),
        ))
}

impl SettingsPage {
    pub(super) fn ally_back_buttons_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let config = AllyConfig::from_prefs(&prefs::get());
        let detected = hydra_capture::screenshot_input::has_ally_back_buttons();
        let enabled = config.enabled;
        let mut section = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            // 4.x: the folder of the Hydra window captures (no game running)
            .child(
                crate::components::button(
                    "ally-open-hydra-folder",
                    crate::components::ButtonTheme::Outline,
                )
                .small(true)
                .label(t(
                    "Open the captures folder",
                    "Ouvrir le dossier des captures",
                ))
                .on_click(|_, _, _| open_hydra_captures()),
            )
            .child(
                div()
                    .text_size(px(theme::HINT_SIZE))
                    .text_color(hex(if detected {
                        theme::SUCCESS
                    } else {
                        theme::SUBTLE
                    }))
                    .child(if detected {
                        t(
                            "ROG Ally back buttons detected",
                            "Boutons arrière ROG Ally détectés",
                        )
                    } else {
                        t(
                            "No ROG Ally back buttons on this PC",
                            "Pas de boutons arrière ROG Ally sur ce PC",
                        )
                    }),
            )
            .child(
                super::look::checkbox(
                    "ally-enabled",
                    enabled,
                    t(
                        "Use the M1/M2 back buttons",
                        "Utiliser les boutons arrière M1/M2",
                    ),
                    false,
                )
                .on_click(cx.listener(|_, _, _, cx| {
                    let mut next = AllyConfig::from_prefs(&prefs::get());
                    next.enabled = !next.enabled;
                    save(&next, cx);
                })),
            );
        if enabled {
            section = section
                .child(button_rows("M1", |c| &mut c.m1, &config, cx))
                .child(button_rows("M2", |c| &mut c.m2, &config, cx));
            if !config.can_tell_apart() {
                section = section.child(
                    div()
                        .text_size(px(theme::HINT_SIZE))
                        .text_color(hex(theme::WARNING))
                        .child(t(
                            "M1 and M2 send the same signal: remap one of them to a key in Armoury Crate, then pick that key here, to give them different actions.",
                            "M1 et M2 envoient le même signal : associez l'un des deux à une touche dans Armoury Crate, puis choisissez cette touche ici, pour leur donner des actions différentes.",
                        )),
                );
            }
        }
        section.into_any_element()
    }
}

/// The "Marelle" captures folder (screenshots of the Hydra window), created
/// in the first screenshots folder that works.
fn open_hydra_captures() {
    let name = hydra_core::screenshots::paths::screenshot_folder_name("Hydra");
    for root in crate::screenshots::screenshot_folder_candidates() {
        let folder = root.join(&name);
        if std::fs::create_dir_all(&folder).is_ok() {
            crate::game::options::reveal(&folder);
            return;
        }
    }
}
