//! Dev-OS fork: Marelle's grid of emulators: four cards a row, each with its
//! banner, its name and whether it is ready.

use gpui::{
    AnyElement, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use super::{EmulationState, REGION_ID, SYSTEMS, card_focus_id, header_return, open_card};
use crate::big_picture::components::filter_panel::ring;
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::theme;
use crate::emulator_face::{self, Status};
use crate::marelle;

const GAP: f32 = 20.;

pub(super) fn status_of(state: &EmulationState, system: &str) -> (Status, usize) {
    let (configured, roms, games) = if system == "retroarch" {
        state.retroarch.as_ref().map_or((false, 0, 0.), |c| {
            (
                c.executable_path.is_some(),
                c.rom_folders.len(),
                c.total_files,
            )
        })
    } else {
        state
            .configs
            .as_ref()
            .and_then(|configs| configs.get(system))
            .map_or((false, 0, 0.), |c| {
                (
                    c.executable_path.is_some(),
                    c.rom_folders.len(),
                    c.total_files,
                )
            })
    };
    let there = state.executables.get(system).copied().unwrap_or(true);
    let status = match state.missing.get(system) {
        _ if !configured => Status::NotInstalled,
        _ if !there => Status::Lost,
        Some(what) => Status::Missing(what),
        None if roms == 0 => Status::NoRoms,
        None => Status::Ready,
    };
    (status, games as usize)
}

fn card(
    state: &EmulationState,
    system: &'static str,
    size: (f32, f32),
    overrides: FocusOverrides,
) -> AnyElement {
    let id = card_focus_id(system);
    let (status, games) = status_of(state, system);
    let open = Handler::new(move |_, cx| open_card(system, cx));
    let banner_h = (size.1 * 0.45).round();
    FocusItem::new(id.clone())
        .label(emulator_face::names(system).0)
        .navigation_overrides(overrides)
        .on_click(open)
        .accept_mouse_in_gamepad_mode()
        .wrap(
            div()
                .id(SharedString::from(id.clone()))
                .relative()
                .w(px(size.0))
                .h(px(size.1))
                .rounded(px(18.))
                .bg(crate::theme::hex(marelle::PANEL))
                .flex()
                .flex_col()
                .when(nav::pointer_events(), |d| {
                    d.cursor_pointer()
                        .hover(|s| s.bg(crate::theme::hex(marelle::RAISED)))
                })
                .child(emulator_face::banner(system, banner_h, 18.))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .p(px(17.))
                        .flex()
                        .flex_col()
                        .justify_between()
                        .child(emulator_face::heading(system, games, 21.))
                        .child(emulator_face::status(status, 15.)),
                )
                .when(nav::is_focus_visible(&id), |d| d.child(ring(18.))),
        )
        .into_any_element()
}

pub fn grid(state: &EmulationState, width: f32, window: &mut Window) -> AnyElement {
    let order: Vec<&'static str> = SYSTEMS.iter().copied().chain(["retroarch"]).collect();
    let columns = (((width + GAP) / (250. + GAP)).floor() as usize).clamp(1, 4);
    let scale = window.scale_factor();
    let w = ((width - GAP * (columns - 1) as f32) / columns as f32 * scale).floor() / scale;
    // two rows fill the page
    let room = f32::from(window.viewport_size().height)
        - theme::HEADER_HEIGHT
        - theme::BOTTOM_BAR_HEIGHT
        - 110.;
    let h = ((room - GAP) / 2.).clamp(236., w * 0.95).round();
    Group::grid(REGION_ID)
        .navigation_overrides(FocusOverrides::new().with(FocusDirection::Up, header_return()))
        .scope(|| {
            let to = |i: usize| FocusOverrideTarget::item(card_focus_id(order[i]));
            let cards: Vec<AnyElement> = order
                .iter()
                .enumerate()
                .map(|(i, system)| {
                    let mut overrides = FocusOverrides::new();
                    if i > 0 {
                        overrides = overrides.with(FocusDirection::Left, to(i - 1));
                    }
                    overrides = overrides.with(
                        FocusDirection::Right,
                        if i + 1 < order.len() {
                            to(i + 1)
                        } else {
                            FocusOverrideTarget::Block
                        },
                    );
                    if i >= columns {
                        overrides = overrides.with(FocusDirection::Up, to(i - columns));
                    }
                    if i / columns < (order.len() - 1) / columns {
                        overrides = overrides
                            .with(FocusDirection::Down, to((i + columns).min(order.len() - 1)));
                    }
                    card(state, system, (w, h), overrides)
                })
                .collect();
            div()
                .relative()
                .w_full()
                .flex()
                .flex_wrap()
                .gap(px(GAP))
                .child(nav::elements::region_probe(REGION_ID))
                .children(cards)
                .into_any_element()
        })
}
