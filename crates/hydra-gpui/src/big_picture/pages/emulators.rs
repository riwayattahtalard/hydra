//! Dev-OS fork: standalone Big Picture Emulators page (`/emulators`).
//!
//! Surfaces all console emulators (`PS1`, `PS2`, `PS3`, `PS4`, `PSP`,
//! `GameCube & Wii`, `RetroArch`) in a dedicated top-level section with
//! its own page, reusing `settings::emulation`.

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, ScrollHandle,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use hydra_bp_nav::layout::EMULATORS_PAGE_REGION_ID;

use super::settings::emulation;
use crate::big_picture::nav::{self, elements::Group};
use crate::big_picture::theme;

const SCROLL_ID: &str = "emulators-page-scroll";

fn fr() -> bool {
    crate::app::i18n().language().starts_with("fr")
}

pub struct EmulatorsPage {
    scroll: ScrollHandle,
}

impl Default for EmulatorsPage {
    fn default() -> Self {
        Self::new()
    }
}

impl EmulatorsPage {
    pub fn new() -> Self {
        Self {
            scroll: ScrollHandle::new(),
        }
    }

    pub fn render(
        &mut self,
        state: &mut emulation::EmulationState,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        if !state.requested {
            state.requested = true;
            emulation::load(cx);
        }

        let viewport = window.viewport_size();
        let vw = f32::from(viewport.width).max(1.);
        let side_pad = theme::spacing(16.);
        let content_w = (vw - 2. * side_pad).max(1.);

        let emulation_panel = emulation::render(state, content_w, window);

        // a system's own view has its title
        let header = matches!(state.view, emulation::View::Grid)
            .then(|| crate::marelle::title(if fr() { "Émulateurs" } else { "Emulators" }, 36.));

        Group::vertical(EMULATORS_PAGE_REGION_ID)
            .scope(|| {
                div()
                    .relative()
                    .size_full()
                    .child(
                        div()
                            .id("emulators-scroll-area")
                            .relative()
                            .size_full()
                            .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
                            .child(
                                div()
                                    .id("emulators-page")
                                    .size_full()
                                    .overflow_y_scroll()
                                    .track_scroll(&self.scroll)
                                    .px(px(side_pad))
                                    .pt(px(16.))
                                    .pb(px(44.))
                                    .flex()
                                    .flex_col()
                                    .gap(px(18.))
                                    .children(header)
                                    .child(emulation_panel),
                            ),
                    )
                    .into_any_element()
            })
            .into_any_element()
    }
}
