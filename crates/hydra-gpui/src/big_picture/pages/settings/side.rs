//! Dev-OS fork: Marelle's settings: the sections stand in a column on the
//! left, the open one's rows on the right under its name.

use gpui::{
    AnyElement, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, WeakEntity,
    div, prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use crate::big_picture::app::BigPicture;
use crate::big_picture::components::filter_panel::ring;
use crate::big_picture::components::icon;
use crate::big_picture::nav::{
    self, Handler, elements::FocusItem, elements::Group, layout as nav_ids,
};
use crate::marelle;
use crate::theme::hex;

/// The column's width, and the room between it and the rows.
pub const WIDTH: f32 = 236.;
pub const GAP: f32 = 32.;
const REGION_ID: &str = "settings-side-region";

/// Whether the settings wear Marelle's layout (a custom CSS theme keeps
/// upstream's).
pub fn on() -> bool {
    crate::custom_theme::current().is_none()
}

fn item_id(tab: &str) -> String {
    format!("settings-side-{tab}")
}

fn picture(tab: &str) -> &'static str {
    match tab {
        "general" => "gear-six",
        "downloads" => "download-simple",
        "notifications" => "bell",
        "content" => "play",
        "screenshots" => "images",
        "big-picture" => "monitor",
        "emulation" => "game-controller",
        "integrations" => "cloud",
        "compatibility" => "puzzle-piece",
        _ => "user-circle",
    }
}

/// Left from the rows: the open section's name in the column.
pub fn from_rows(tab: &str) -> FocusOverrides {
    FocusOverrides::new().with(
        FocusDirection::Left,
        FocusOverrideTarget::item(item_id(tab)),
    )
}

/// The open section's title, over its rows.
pub fn heading(tabs: &[(&'static str, &'static str)], shown: &str) -> AnyElement {
    let name = tabs
        .iter()
        .find(|(id, _)| *id == shown)
        .map_or("", |(_, label)| *label);
    marelle::title(name, 32.).into_any_element()
}

/// The column of sections.
pub fn column(
    tabs: &[(&'static str, &'static str)],
    current: &str,
    this: &WeakEntity<BigPicture>,
) -> AnyElement {
    Group::vertical(REGION_ID)
        .navigation_overrides(FocusOverrides::new().with(
            FocusDirection::Right,
            FocusOverrideTarget::Region {
                region_id: nav_ids::SETTINGS_PAGE_REGION_ID.into(),
                entry_direction: Some(FocusDirection::Right),
                initial_focus_id: super::initial_focus(current),
                prefer_remembered_focus: Some(true),
            },
        ))
        .scope(|| {
            let rows: Vec<AnyElement> = tabs
                .iter()
                .map(|(tab, label)| {
                    let id = item_id(tab);
                    let active = *tab == current;
                    let (this, tab) = (this.clone(), *tab);
                    let open = Handler::new(move |window, cx| {
                        let this = this.clone();
                        if let Some(focus) = active.then(|| super::initial_focus(tab)).flatten() {
                            nav::set_focus(&focus, window);
                            return;
                        }
                        cx.defer(move |cx| {
                            let _ = this.update(cx, |root, cx| {
                                if root.pages.settings.select(tab) {
                                    nav::audio::play(nav::audio::Cue::Scroll);
                                    cx.notify();
                                }
                            });
                        });
                    });
                    let color = hex(if active { marelle::INK } else { marelle::MUTE });
                    FocusItem::new(id.clone())
                        .label(*label)
                        .on_click(open)
                        .accept_mouse_in_gamepad_mode()
                        .wrap(
                            div()
                                .id(SharedString::from(id.clone()))
                                .relative()
                                .flex()
                                .items_center()
                                .gap(px(14.))
                                .w_full()
                                .h(px(50.))
                                .px(px(16.))
                                .rounded(px(14.))
                                .text_size(px(17.))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(color)
                                .whitespace_nowrap()
                                .when(active, |d| d.bg(hex(marelle::RAISED)))
                                .when(nav::pointer_events(), |d| {
                                    d.cursor_pointer().hover(|s| s.bg(hex(marelle::RAISED)))
                                })
                                .child(icon(picture(tab), 20., color))
                                .child(
                                    div()
                                        .min_w_0()
                                        .line_height(gpui::relative(1.5))
                                        .truncate()
                                        .child(*label),
                                )
                                .when(nav::is_focus_visible(&id), |d| d.child(ring(14.))),
                        )
                        .into_any_element()
                })
                .collect();
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(6.))
                .w(px(WIDTH))
                .child(nav::elements::region_probe(REGION_ID))
                .children(rows)
                .into_any_element()
        })
}

/// A switch, as the rows show one.
pub fn switch(checked: bool) -> AnyElement {
    div()
        .flex_none()
        .w(px(52.))
        .h(px(30.))
        .p(px(4.))
        .rounded(px(12.))
        .bg(hex(if checked {
            marelle::CITRON
        } else {
            marelle::RAISED
        }))
        .flex()
        .when(checked, |d| d.justify_end())
        .child(div().size(px(22.)).rounded(px(8.)).bg(hex(if checked {
            marelle::GROUND
        } else {
            marelle::MUTE
        })))
        .into_any_element()
}
