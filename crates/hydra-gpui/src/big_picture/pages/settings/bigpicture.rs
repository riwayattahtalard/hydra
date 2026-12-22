//! The Big Picture settings tab: Startup (launch in Big Picture, open it on
//! the library), Audio (navigation sounds), Input (the virtual keyboard)
//! and Diagnostics (the overlay and its position). Local preferences only.

use gpui::{AnyElement, IntoElement, ParentElement, Styled, Window, div, px};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use serde_json::{Map, Value};

use super::section::{settings_section, text};
use crate::big_picture::components::checkbox::Checkbox;
use crate::big_picture::components::dropdown_select::{DropdownOption, DropdownSelect};
use crate::big_picture::nav::{self, elements::Group, layout as nav_ids};
use crate::big_picture::theme;

/// The checkboxes' focus ids.
pub const LAUNCH_IN_BIG_PICTURE: &str = "launch-in-big-picture";
const LAUNCH_TO_LIBRARY_PAGE: &str = "launch-to-library-page";
const ENABLE_SOUNDS: &str = "enable-big-picture-sounds";
pub const ENABLE_VIRTUAL_KEYBOARD: &str = "enable-virtual-keyboard";
const ENABLE_DIAGNOSTICS: &str = "enable-diagnostics";
// Dev-OS fork: the 4.x battery saver and quit shortcut
const BATTERY_SAVER: &str = "big-picture-battery-saver";
const QUIT_COMBO: &str = "big-picture-quit-combo";
const FPS_COUNTER: &str = "big-picture-fps-counter";
const OLED_THEME: &str = "big-picture-oled-theme";
const ALLY_XBOX_BUTTON: &str = "big-picture-ally-xbox-button";
const POSITION_SELECT_ID: &str = "big-picture-diagnostics-position-select";

fn set(key: &'static str, value: Value, cx: &mut gpui::App) {
    let mut patch = Map::new();
    patch.insert(key.into(), value);
    // the shell's preferences service, then a redraw
    crate::services::prefs::update(patch, cx);
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

fn item(id: &str) -> FocusOverrideTarget {
    FocusOverrideTarget::item(id)
}

fn checkbox(
    id: &'static str,
    label: &str,
    checked: bool,
    up: FocusOverrideTarget,
    down: FocusOverrideTarget,
    key: &'static str,
) -> AnyElement {
    Checkbox::new(id, checked)
        .label(crate::app::tr(&format!("big_picture.{label}")))
        .block(true)
        .navigation_overrides(
            FocusOverrides::new()
                .with(FocusDirection::Up, up)
                .with(FocusDirection::Down, down),
        )
        .on_change(move |checked, _, cx| set(key, Value::Bool(checked), cx))
        .render()
}

fn group(region: &'static str, items: Vec<AnyElement>) -> AnyElement {
    Group::vertical(region).scope(|| {
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(2.)))
            .child(nav::elements::region_probe(region))
            .children(items)
            .into_any_element()
    })
}

/// The Big Picture tab.
pub fn render(width: f32, window: &mut Window) -> AnyElement {
    let prefs = crate::app::preferences();
    let flag =
        |key: &str, default: bool| prefs.get(key).and_then(Value::as_bool).unwrap_or(default);
    let launch_in = flag("launchInBigPicture", false);
    let to_library = prefs
        .get("bigPictureLaunchToLibraryPage")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| flag("launchToLibraryPage", false));
    let sounds = flag("bigPictureSoundsEnabled", true);
    let keyboard = flag("bigPictureVirtualKeyboardEnabled", true);
    let diagnostics = flag("bigPictureDiagnosticsEnabled", false);
    let position = prefs
        .get("bigPictureDiagnosticsPosition")
        .and_then(Value::as_str)
        .unwrap_or("bottom-center")
        .to_string();
    let header = FocusOverrideTarget::Region {
        region_id: nav_ids::BIG_PICTURE_HEADER_REGION_ID.into(),
        entry_direction: Some(FocusDirection::Down),
        initial_focus_id: crate::big_picture::layout::header::entry_focus_id(),
        prefer_remembered_focus: None,
    };

    let startup = group(
        "big-picture-startup-section-region",
        vec![
            checkbox(
                LAUNCH_IN_BIG_PICTURE,
                "settings_launch_in_big_picture",
                launch_in,
                header,
                item(LAUNCH_TO_LIBRARY_PAGE),
                "launchInBigPicture",
            ),
            checkbox(
                LAUNCH_TO_LIBRARY_PAGE,
                "settings_launch_big_picture_in_library_page",
                to_library,
                item(LAUNCH_IN_BIG_PICTURE),
                item(ENABLE_SOUNDS),
                "bigPictureLaunchToLibraryPage",
            ),
        ],
    );
    let audio = group(
        "big-picture-audio-section-region",
        vec![checkbox(
            ENABLE_SOUNDS,
            "settings_enable_big_picture_sounds",
            sounds,
            item(LAUNCH_TO_LIBRARY_PAGE),
            item(ENABLE_VIRTUAL_KEYBOARD),
            "bigPictureSoundsEnabled",
        )],
    );
    let fr = crate::app::i18n().language().starts_with("fr");
    let fork_checkbox = |id: &'static str,
                         label: &'static str,
                         checked: bool,
                         up: &'static str,
                         down: &'static str,
                         key: &'static str| {
        Checkbox::new(id, checked)
            .label(label)
            .block(true)
            .navigation_overrides(
                FocusOverrides::new()
                    .with(FocusDirection::Up, item(up))
                    .with(FocusDirection::Down, item(down)),
            )
            .on_change(move |checked, _, cx| {
                if key == crate::big_picture::motion::BATTERY_SAVER_PREF {
                    crate::big_picture::motion::set_battery_saver(checked);
                }
                if key == crate::oled_theme::PREF {
                    crate::oled_theme::set(checked);
                }
                set(key, Value::Bool(checked), cx)
            })
            .render()
    };
    let is_ally = crate::screenshots::ally_xbox::is_rog_ally();
    let after_oled = if is_ally {
        ALLY_XBOX_BUTTON
    } else {
        ENABLE_DIAGNOSTICS
    };
    let mut input_items = vec![
        checkbox(
            ENABLE_VIRTUAL_KEYBOARD,
            "settings_enable_virtual_keyboard",
            keyboard,
            item(ENABLE_SOUNDS),
            item(BATTERY_SAVER),
            "bigPictureVirtualKeyboardEnabled",
        ),
        fork_checkbox(
            BATTERY_SAVER,
            if fr {
                "Mode économie de batterie (coupe les animations et le flou)"
            } else {
                "Battery saver (no animations or blur)"
            },
            flag(crate::big_picture::motion::BATTERY_SAVER_PREF, false),
            ENABLE_VIRTUAL_KEYBOARD,
            QUIT_COMBO,
            crate::big_picture::motion::BATTERY_SAVER_PREF,
        ),
        fork_checkbox(
            QUIT_COMBO,
            if fr {
                "Raccourci universel pour quitter le jeu (Ctrl+Maj+Q / View+Menu)"
            } else {
                "Universal quit-game shortcut (Ctrl+Shift+Q / View+Menu)"
            },
            flag(crate::screenshots::quit_combo::PREF, true),
            BATTERY_SAVER,
            FPS_COUNTER,
            crate::screenshots::quit_combo::PREF,
        ),
        fork_checkbox(
            FPS_COUNTER,
            if fr {
                "Compteur de FPS en jeu (en haut à gauche)"
            } else {
                "In-game FPS counter (top left)"
            },
            flag(crate::game_overlay::fps_counter::PREF, false),
            QUIT_COMBO,
            OLED_THEME,
            crate::game_overlay::fps_counter::PREF,
        ),
        fork_checkbox(
            OLED_THEME,
            if fr {
                "Thème OLED (noir pur)"
            } else {
                "OLED theme (true black)"
            },
            flag(crate::oled_theme::PREF, false),
            FPS_COUNTER,
            after_oled,
            crate::oled_theme::PREF,
        ),
    ];
    if is_ally {
        input_items.push(fork_checkbox(
            ALLY_XBOX_BUTTON,
            if fr {
                "Bouton Xbox pour ouvrir Marelle (à la place de Xbox)"
            } else {
                "Xbox button opens Marelle (instead of Xbox)"
            },
            flag(crate::screenshots::ally_xbox::PREF_ENABLED, false),
            OLED_THEME,
            ENABLE_DIAGNOSTICS,
            crate::screenshots::ally_xbox::PREF_ENABLED,
        ));
    }
    let input = group("big-picture-section-region", input_items);
    let mut diagnostics_items = vec![checkbox(
        ENABLE_DIAGNOSTICS,
        "settings_enable_diagnostics",
        diagnostics,
        item(if is_ally {
            ALLY_XBOX_BUTTON
        } else {
            OLED_THEME
        }),
        if diagnostics {
            item(POSITION_SELECT_ID)
        } else {
            FocusOverrideTarget::Block
        },
        "bigPictureDiagnosticsEnabled",
    )];
    // the position select is always there, disabled while diagnostics are
    // off (`bigPictureDiagnosticsEnabled`), with its label
    {
        let options: Vec<DropdownOption> = [
            "top-left",
            "top-center",
            "top-right",
            "bottom-left",
            "bottom-center",
            "bottom-right",
        ]
        .iter()
        .map(|p| {
            DropdownOption::new(
                *p,
                crate::app::tr(&format!(
                    "big_picture.settings_diagnostics_position_{}",
                    p.replace('-', "_")
                )),
            )
        })
        .collect();
        diagnostics_items.push(
            DropdownSelect::new(POSITION_SELECT_ID, position, options, |value, _, cx| {
                set(
                    "bigPictureDiagnosticsPosition",
                    Value::String(value.to_string()),
                    cx,
                )
            })
            .label(crate::app::tr("big_picture.settings_diagnostics_position"))
            .disabled(!diagnostics)
            .width(width)
            .navigation_overrides(
                FocusOverrides::new()
                    .with(FocusDirection::Up, item(ENABLE_DIAGNOSTICS))
                    .with(FocusDirection::Down, FocusOverrideTarget::Block),
            )
            .render(window),
        );
    }
    let diagnostics_group = group("big-picture-diagnostics-section-region", diagnostics_items);

    let section = |title: &str, description: &str, content: AnyElement| {
        settings_section(
            &crate::app::tr(&format!("big_picture.{title}")),
            text(&crate::app::tr(&format!("big_picture.{description}"))),
            Some(content),
        )
    };
    div()
        .flex()
        .flex_col()
        .gap(px(theme::spacing(8.)))
        .w_full()
        .child(section(
            "settings_startup_section_title",
            "settings_startup_section_description",
            startup,
        ))
        .child(section(
            "settings_audio_section_title",
            "settings_audio_section_description",
            audio,
        ))
        .child(section(
            "settings_input_section_title",
            "settings_input_section_description",
            input,
        ))
        .child(section(
            "settings_diagnostics_section_title",
            "settings_diagnostics_section_description",
            diagnostics_group,
        ))
        .into_any_element()
}
