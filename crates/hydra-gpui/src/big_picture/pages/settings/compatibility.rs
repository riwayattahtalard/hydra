//! The Compatibility settings tab on Windows: the Common Redist section
//! (Proton, GameMode and MangoHud are Linux's). The button is disabled
//! until the installers are on the disk (checked when
//! the tab mounts and every 5s). Install runs the main window's installer
//! (`compat::run_common_redist_install`, refused in test mode).

use std::time::Duration;

use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window, div, px};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use super::section::{header_return, settings_section, text};
use crate::big_picture::components::button::Button;
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::big_picture::theme;
use crate::marelle::say;
use crate::services::redist_install;

/// The install button's focus id.
pub const COMMON_REDIST_BUTTON_ID: &str = "compatibility-common-redist";
const REGION_ID: &str = "compatibility-section-region";

/// The section's state while the tab is mounted.
#[derive(Default)]
pub struct CompatibilityState {
    /// The poll was started for this mount.
    pub requested: bool,
    /// Dev-OS fork: the redistributables as last read.
    pub redist: redist_install::Status,
}

/// Runs the main window's install (`compat::run_common_redist_install`,
/// refused in test mode) and shows the "Installation Complete" toast when
/// it completes.
fn install(cx: &mut App) {
    let started = crate::pages::settings::compat::run_common_redist_install(|complete, cx| {
        with_state(cx, |state| {
            if complete {
                state.redist.missing.clear();
            }
        });
        if complete {
            crate::big_picture::components::toast::show_success(
                "Installation Complete",
                hydra_bp_data::toast::ToastOptions {
                    message: Some(
                        "Common redistributables have been installed successfully.".into(),
                    ),
                    ..Default::default()
                },
                cx,
            );
        } else {
            let (title, message) = redist_install::failure();
            crate::big_picture::components::toast::show_error(
                title,
                hydra_bp_data::toast::ToastOptions {
                    message: Some(message.into()),
                    ..Default::default()
                },
                cx,
            );
        }
    });
    if started {
        with_state(cx, |_| {});
    }
}

fn with_state(cx: &mut App, f: impl FnOnce(&mut CompatibilityState)) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |root, cx| {
            f(&mut root.pages.settings.compatibility);
            cx.notify();
        });
    }
}

/// The mount's check, then one every 5s while the tab stays mounted.
pub fn poll(first: bool, _cx: &mut App) {
    crate::ui_thread::spawn(
        "bp-settings-common-redist",
        move || {
            if !first {
                std::thread::sleep(Duration::from_secs(5));
            }
            redist_install::Status::read()
        },
        |status, cx| {
            let mounted = crate::big_picture::root().is_some_and(|root| {
                let page = &root.read(cx).pages.settings;
                page.compatibility.requested
            });
            if !mounted {
                return;
            }
            with_state(cx, |state| state.redist = status);
            poll(false, cx);
        },
    );
}

/// The Compatibility tab (Windows).
pub fn render(state: &CompatibilityState, window: &mut Window) -> AnyElement {
    let installing = redist_install::running();
    let button = Group::vertical(REGION_ID).scope(|| {
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(theme::spacing(4.)))
            .w_full()
            .child(nav::elements::region_probe(REGION_ID))
            .child(
                Button::new(
                    COMMON_REDIST_BUTTON_ID,
                    if installing {
                        "Installing Common Redist..."
                    } else if state.redist.all_installed() {
                        say("Install again", "Réinstaller")
                    } else {
                        "Install Common Redist"
                    },
                )
                .full_width()
                .disabled(!state.redist.can_install)
                .loading(installing)
                .navigation_overrides(
                    FocusOverrides::new()
                        .with(FocusDirection::Up, header_return())
                        .with(FocusDirection::Down, FocusOverrideTarget::Block),
                )
                // the main window's install (refused in test mode), then
                // the success toast
                .on_click(Handler::new(|_, cx| install(cx)))
                .render(window),
            )
            .into_any_element()
    });
    div()
        .flex()
        .flex_col()
        .gap(px(theme::spacing(8.)))
        .w_full()
        .child(settings_section(
            "Common Redist",
            div()
                .flex()
                .flex_col()
                .gap(px(theme::spacing(2.)))
                .child(text(
                    "Install the Microsoft redistributables required by some Windows games.",
                ))
                .children(state.redist.line())
                .into_any_element(),
            Some(button),
        ))
        .into_any_element()
}
