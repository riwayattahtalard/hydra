//! The header: the back button with the page's title, and the catalogue
//! search that opens across the header.
//!
//! The search opens on its own when the navigation focus lands on its
//! trigger (`header-search-input`), takes the keyboard, and closes on B,
//! Escape, a press outside, or the focus leaving it. Typing outside the
//! catalogue opens `/catalogue?title=...`; on the catalogue it rewrites
//! `?title=` in place.

use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px, relative,
};
use gpui_elements::editable_text::text_input;
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use crate::big_picture::app::BigPicture;
use crate::big_picture::components::{icon, input::InputState};
use crate::big_picture::motion::{Tween, css_ease_in_out, ease_in_out};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group, layout as ids};
use crate::big_picture::theme;
use crate::big_picture::theme::{rgba8, white};
use crate::theme::{hex, hsla};

pub const HEADER_BACK_BUTTON_ID: &str = "header-back-button";
pub const HEADER_SEARCH_INPUT_ID: &str = "header-search-input";
const MAX_SEARCH_LENGTH: usize = 255;
const VIRTUAL_KEYBOARD_KEY_FOCUS_ID_PREFIX: &str = "big-picture-virtual-keyboard-key-";

thread_local! {
    /// The item focused at the last frame.
    static LAST_FOCUS: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
    /// The section shown, whose tab the focus enters the bar on.
    static ENTRY: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

/// Dev-OS fork: where the focus lands going up into the bar: the section's
/// tab (not the search, which would open the keyboard).
pub fn entry_focus_id() -> Option<String> {
    ENTRY
        .with(|entry| entry.get())
        .map(|id| format!("nav-pill-{id}"))
}

/// One of the two search icons, which slide and fade in and out.
struct PresenceIcon {
    x: Tween,
    opacity: Tween,
    present: bool,
}

impl PresenceIcon {
    fn new(present: bool) -> Self {
        // 200ms ease-in-out, after 100ms
        let tween = |v| Tween::new(v, 200., ease_in_out).delay(100.);
        PresenceIcon {
            x: tween(0.),
            opacity: tween(if present { 1. } else { 0. }),
            present,
        }
    }

    fn enter(&mut self, from_x: f32, now: Instant) {
        self.present = true;
        self.x.animate(from_x, 0., now);
        self.opacity.animate(0., 1., now);
    }

    fn exit(&mut self, to_x: f32, now: Instant) {
        self.present = false;
        self.x.set(to_x, now);
        self.opacity.set(0., now);
    }

    /// Mounted: present, or still playing its exit.
    fn mounted(&self, now: Instant) -> bool {
        self.present || self.opacity.running(now)
    }

    fn running(&self, now: Instant) -> bool {
        self.x.running(now) || self.opacity.running(now)
    }
}

pub struct HeaderState {
    pub(in crate::big_picture) search: InputState,
    open: bool,
    hovered: bool,
    /// Open or hovered, when the icons last switched.
    left_shown: bool,
    left: PresenceIcon,
    right: PresenceIcon,
    /// The search field's 200ms ease-in-out transition: 0 shut, 1 open
    /// (width, opacity, the placeholder's opacity).
    input_t: Tween,
    /// The search's 200ms background transition: 0 none, 1 hovered, 2 open.
    bg_hover: Tween,
    bg_open: Tween,
    /// The trigger takes the focus back on the next frame (after
    /// `close_search_keeping_focus`).
    refocus_trigger: bool,
}

impl HeaderState {
    pub fn new(cx: &mut Context<BigPicture>) -> Self {
        let search = InputState::new(cx);
        search.info_mut().max_length = Some(MAX_SEARCH_LENGTH);
        let text = search.text.clone();
        cx.subscribe(
            &text,
            |root: &mut BigPicture, state, _: &gpui_elements::editable_text::TextChanged, cx| {
                let value = state.read(cx).as_str().to_string();
                root.header_search_changed(value, cx);
            },
        )
        .detach();
        HeaderState {
            search,
            open: false,
            hovered: false,
            // the first focus never opens the search
            left_shown: false,
            left: PresenceIcon::new(false),
            right: PresenceIcon::new(true),
            input_t: Tween::new(0., 200., css_ease_in_out),
            bg_hover: Tween::new(0., 200., css_ease_in_out),
            bg_open: Tween::new(0., 200., css_ease_in_out),
            refocus_trigger: false,
        }
    }
}

/// A header button's focus ring: 2px of `--secondary-border`, 2px out.
fn outline() -> gpui::Div {
    div()
        .absolute()
        .top(px(-4.))
        .left(px(-4.))
        .right(px(-4.))
        .bottom(px(-4.))
        .border(px(2.))
        .border_color(theme::secondary_border())
}

impl BigPicture {
    /// The search is open (the test dump).
    pub(in crate::big_picture) fn header_search_open(&self) -> bool {
        self.header.open
    }

    fn is_on_catalogue(&self) -> bool {
        matches!(
            ids::normalize_big_picture_pathname(self.pathname()).as_str(),
            "/catalogue" | "/emulation-games"
        )
    }

    /// The catalogue's `?title=`, else empty.
    fn catalogue_title(&self) -> String {
        super::super::router::search_param(self.search(), "title").unwrap_or_default()
    }

    pub(in crate::big_picture) fn open_search(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = Instant::now();
        let header = &mut self.header;
        header.open = true;
        header.input_t.set(1., now);
        window.focus(&header.search.focus, cx);
        crate::big_picture::components::virtual_keyboard::request_open(
            header.search.focus.downgrade(),
            window,
        );
        cx.notify();
    }

    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        self.header.open = false;
        self.header.input_t.set(0., now);
        if self.header.search.focus.is_focused(window) {
            window.focus(&self.root_focus, cx);
        }
        cx.notify();
    }

    /// Closes the search; it stays closed while its trigger keeps the focus.
    fn dismiss_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_search(window, cx);
    }

    /// `dismiss_search`, and the on-screen keyboard closes too when it types
    /// into the search.
    fn dismiss_search_and_keyboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.header_is_keyboard_target() {
            self.keyboard_close(false, true, window, cx);
        }
        self.dismiss_search(window, cx);
    }

    /// The on-screen keyboard types into the search.
    fn header_is_keyboard_target(&self) -> bool {
        crate::big_picture::components::virtual_keyboard::is_target(&self.header.search.focus)
    }

    /// The on-screen keyboard closed without giving the field the focus
    /// back.
    pub(in crate::big_picture) fn header_dismiss_from_keyboard(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_search(window, cx);
    }

    pub(in crate::big_picture) fn header_refocus_search_trigger(&mut self) {
        self.clear_pending_route_focus();
        self.header.refocus_trigger = true;
    }

    /// Closes the search, keyboard included; its trigger takes the focus
    /// back on the next frame.
    pub(in crate::big_picture) fn close_search_keeping_focus(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dismiss_search_and_keyboard(window, cx);
        self.clear_pending_route_focus();
        self.header.refocus_trigger = true;
        // an event handler: the next frame comes from the notify
        cx.notify();
    }

    /// The search text changed: on the catalogue it updates `?title=`,
    /// elsewhere a non-blank text opens the catalogue.
    pub(in crate::big_picture) fn header_search_changed(
        &mut self,
        value: String,
        cx: &mut Context<Self>,
    ) {
        let next: String = value.chars().take(MAX_SEARCH_LENGTH).collect();
        if next != value {
            self.header.search.set_value(&next, cx);
            return;
        }
        if self.is_on_catalogue() {
            self.set_catalogue_title(&next, cx);
            return;
        }
        if !next.trim().is_empty() {
            let query = super::super::router::encode_search(&[("title", &next)]);
            self.navigate(&format!("/catalogue?{query}"), false, cx);
        }
    }

    /// Sets the catalogue's `?title=`, in place of the current entry.
    fn set_catalogue_title(&mut self, value: &str, cx: &mut Context<Self>) {
        let mut params = super::super::router::parse_search(self.search());
        params.retain(|(key, _)| key != "title");
        if !value.trim().is_empty() {
            params.push(("title".into(), value.to_string()));
        }
        let refs: Vec<(&str, &str)> = params
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let query = super::super::router::encode_search(&refs);
        let path = if query.is_empty() {
            self.pathname().to_string()
        } else {
            format!("{}?{query}", self.pathname())
        };
        self.navigate(&path, true, cx);
    }

    /// The search was submitted: it closes, and outside the catalogue a
    /// non-blank text opens the catalogue.
    pub(in crate::big_picture) fn submit_search(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_on_catalogue() {
            self.dismiss_search(window, cx);
            return;
        }
        let value = self.header.search.value(cx);
        if value.trim().is_empty() {
            return;
        }
        let query = super::super::router::encode_search(&[("title", &value)]);
        self.dismiss_search(window, cx);
        self.navigate(&format!("/catalogue?{query}"), false, cx);
    }

    /// What follows the focus and the open state, once per frame.
    pub(in crate::big_picture) fn header_effects(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.header.refocus_trigger {
            // the trigger takes the focus back
            if nav::input_mode() != hydra_bp_nav::input_mode::InputMode::Gamepad {
                self.header.refocus_trigger = false;
            } else if nav::active_layer_id().as_deref()
                != Some(hydra_bp_nav::virtual_keyboard::VIRTUAL_KEYBOARD_LAYER_ID)
            {
                nav::request_focus_when_available(HEADER_SEARCH_INPUT_ID, window);
                self.header.refocus_trigger = false;
            }
        }
        let current = nav::current_focus_id();
        let search_focused = current.as_deref() == Some(HEADER_SEARCH_INPUT_ID);
        let input_focused = self.header.search.focus.is_focused(window);
        let keyboard_target = self.header_is_keyboard_target();
        if !search_focused && !keyboard_target && !input_focused && self.header.open {
            self.close_search(window, cx);
        }
        // Dev-OS fork: going up from a page lands on the section's tab (the
        // back button on a detail page), and the search opens on A only
        let came_from_page = LAST_FOCUS.with(|last| {
            last.borrow().as_deref().is_some_and(|id| {
                !id.starts_with("nav-pill-")
                    && !id.starts_with("header-")
                    && !id.starts_with(VIRTUAL_KEYBOARD_KEY_FOCUS_ID_PREFIX)
            })
        });
        if search_focused
            && came_from_page
            && !self.header.open
            && !self.header.refocus_trigger
            && nav::input_mode() == hydra_bp_nav::input_mode::InputMode::Gamepad
        {
            let entry = entry_focus_id().unwrap_or_else(|| HEADER_BACK_BUTTON_ID.into());
            nav::request_focus_when_available(&entry, window);
        }
        LAST_FOCUS.with(|last| *last.borrow_mut() = current);
        // on the catalogue the field follows ?title=
        if self.is_on_catalogue() {
            let title = self.catalogue_title();
            if self.header.search.value(cx) != title {
                self.header.search.set_value(&title, cx);
            }
        }
        // the left icon while open or hovered, else the right
        let show_left = self.header.open || self.header.hovered;
        if show_left != self.header.left_shown {
            let now = Instant::now();
            self.header.left_shown = show_left;
            if show_left {
                self.header.left.enter(24., now);
                self.header.right.exit(-24., now);
            } else {
                self.header.right.enter(-24., now);
                self.header.left.exit(24., now);
            }
        }
        // B closes the open search
        let mut actions = ScreenActions::default();
        if self.header.open {
            let this = cx.entity().downgrade();
            actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(
                move |window, cx| {
                    let _ = this.update(cx, |root, cx| root.close_search_keeping_focus(window, cx));
                },
            )));
        }
        nav::screen_actions("header", actions);
    }

    pub(in crate::big_picture) fn render_header(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = Instant::now();
        let this = cx.entity().downgrade();
        let pointer = nav::pointer_events();
        let open = self.header.open;
        let hovered = self.header.hovered && pointer;
        self.header
            .bg_hover
            .set(if hovered && !open { 1. } else { 0. }, now);
        self.header.bg_open.set(if open { 1. } else { 0. }, now);
        let header = &self.header;
        let animating = header.left.running(now)
            || header.right.running(now)
            || header.input_t.running(now)
            || header.bg_hover.running(now)
            || header.bg_open.running(now);
        if animating {
            window.request_animation_frame();
        }

        let title: SharedString = crate::big_picture::components::exact(
            &nav::history_top_title().unwrap_or_else(|| "Home".into()),
        );
        let back_visible = nav::is_focus_visible(HEADER_BACK_BUTTON_ID);
        let trigger_visible = nav::is_focus_visible(HEADER_SEARCH_INPUT_ID);
        let route = self.route();
        let is_top_level = matches!(
            route,
            crate::big_picture::router::Route::Home
                | crate::big_picture::router::Route::Catalogue
                | crate::big_picture::router::Route::EmulationGames
                | crate::big_picture::router::Route::RecompCatalog
                | crate::big_picture::router::Route::Emulators
                | crate::big_picture::router::Route::Library
                | crate::big_picture::router::Route::Downloads
                | crate::big_picture::router::Route::Settings
        );
        let fr = crate::app::i18n().language().starts_with("fr");
        let nav_sections: Vec<(&'static str, &'static str, &'static str)> = vec![
            ("home", if fr { "Accueil" } else { "Home" }, "/"),
            (
                "catalogue",
                if fr { "Jeux PC" } else { "PC Games" },
                "/catalogue",
            ),
            (
                "emulation-games",
                if fr { "Émulation" } else { "Emulation" },
                "/emulation-games",
            ),
            ("recomp", "Recomps", "/recompilations"),
            (
                "library",
                if fr { "Bibliothèque" } else { "Library" },
                "/library",
            ),
            (
                "emulators",
                if fr { "Émulateurs" } else { "Emulators" },
                "/emulators",
            ),
            (
                "downloads",
                if fr { "Téléchargements" } else { "Downloads" },
                "/downloads",
            ),
            (
                "settings",
                if fr { "Réglages" } else { "Settings" },
                "/settings",
            ),
        ];
        let active_nav = match route {
            crate::big_picture::router::Route::Home => Some("home"),
            crate::big_picture::router::Route::Catalogue => Some("catalogue"),
            crate::big_picture::router::Route::EmulationGames => Some("emulation-games"),
            crate::big_picture::router::Route::RecompCatalog => Some("recomp"),
            crate::big_picture::router::Route::Emulators => Some("emulators"),
            crate::big_picture::router::Route::Library => Some("library"),
            crate::big_picture::router::Route::Downloads => Some("downloads"),
            crate::big_picture::router::Route::Settings => Some("settings"),
            _ => None,
        };
        ENTRY.with(|entry| entry.set(active_nav));
        // the home's own shade is behind the bar until the page scrolls
        let covered =
            active_nav != Some("home") || nav::scroll_top("page").is_some_and(|top| top > 8.);
        let nav_len = nav_sections.len();
        let current_idx = active_nav
            .and_then(|id| nav_sections.iter().position(|s| s.0 == id))
            .unwrap_or(0);
        let prev_section_path = nav_sections[(current_idx + nav_len - 1) % nav_len].2;
        let next_section_path = nav_sections[(current_idx + 1) % nav_len].2;

        // the settings step their own tabs, then go on to the sections
        let settings_tab_bumper_owner = active_nav == Some("settings");
        if is_top_level && !settings_tab_bumper_owner {
            let paths: Vec<&'static str> = nav_sections.iter().map(|s| s.2).collect();
            for (listen_id, btn, delta) in [
                (
                    "header-sections-lb",
                    crate::big_picture::nav::input::PadButton::LeftBumper,
                    -1isize,
                ),
                (
                    "header-sections-rb",
                    crate::big_picture::nav::input::PadButton::RightBumper,
                    1isize,
                ),
            ] {
                let this = this.clone();
                let paths = paths.clone();
                nav::input::listen(
                    listen_id,
                    crate::big_picture::nav::input::Listen::Button(btn),
                    Handler::new(move |_, cx| {
                        let len = paths.len() as isize;
                        let next = (current_idx as isize + delta).rem_euclid(len) as usize;
                        let target = paths[next];
                        let this = this.clone();
                        cx.defer(move |cx| {
                            let _ = this.update(cx, |root, cx| {
                                if root.keyboard.is_open()
                                    || root.header.open
                                    || !nav::page_layer_active()
                                {
                                    return;
                                }
                                nav::audio::play(nav::audio::Cue::Scroll);
                                root.navigate(target, false, cx);
                            });
                        });
                    }),
                );
            }
        }
        let downloading_count = crate::big_picture::library::games()
            .iter()
            .filter(|g| hydra_core::library::is_downloading(g))
            .count();
        let clock = chrono::Local::now().format("%H:%M").to_string();
        // the board is drawn at 1280 wide
        let k = (f32::from(window.viewport_size().width) / 1280.).clamp(0.7, 1.2);

        // the header region (a horizontal group) around both focus items, so
        // they are its nodes (a page's override up to the header region lands
        // on them; declared before the scope, they belonged to the content
        // region and that override fell through to the spatial move)
        Group::horizontal(ids::BIG_PICTURE_HEADER_REGION_ID).scope(|| {
            // the back button (used on detail pages; hidden/compact on top-level pages)
            let go_back = {
                let this = this.clone();
                Handler::new(move |_, cx| {
                    let this = this.clone();
                    cx.defer(move |cx| {
                        let _ = this.update(cx, |root, cx| root.go(-1, cx));
                    });
                })
            };
            let back = FocusItem::new(HEADER_BACK_BUTTON_ID)
                .focusable(!is_top_level)
                .accept_mouse_in_gamepad_mode()
                .on_click(go_back)
                .wrap(
                    div()
                        .id(HEADER_BACK_BUTTON_ID)
                        .relative()
                        .flex()
                        .flex_row()
                        .flex_none()
                        .items_center()
                        .gap(px(8.))
                        .when(is_top_level, |d| d.size(px(1.)).opacity(0.))
                        .when(!is_top_level, |d| {
                            d.h(px(42.))
                                .px(px(14.))
                                .rounded(px(12.))
                                .bg(theme::glass())
                                .border_1()
                                .border_color(if back_visible {
                                    theme::ring()
                                } else {
                                    theme::white(0.12)
                                })
                                .shadow(vec![crate::big_picture::components::css_shadow(
                                    0.,
                                    4.,
                                    16.,
                                    theme::black(0.35),
                                )])
                                .transitions(|t| {
                                    t.opacity(super::super::components::ease_in_out_200())
                                })
                                .when(pointer, |d| d.hover(|s| s.opacity(0.85)))
                                .child(
                                    div()
                                        .size(px(20.))
                                        .rounded_full()
                                        .bg(theme::primary())
                                        .text_color(theme::background())
                                        .text_size(px(11.))
                                        .font_weight(FontWeight::BOLD)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child("B"),
                                )
                                .child(
                                    div()
                                        .text_color(theme::text())
                                        .text_size(px(14.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .whitespace_nowrap()
                                        .child(if fr { "Retour" } else { "Back" }),
                                )
                                .when(false, |d| d.child(title.clone()))
                        }),
                );

            // the search icons
            let icon_opacity = if hovered && !open { 0.8 } else { 1. };
            let search_icon = |presence: &PresenceIcon, left: bool| {
                div()
                    .absolute()
                    .top(px(10.))
                    .h(px(24.))
                    .w(px(20.))
                    .map(|d| {
                        if left {
                            d.left(px(14.))
                        } else {
                            d.right(px(14.))
                        }
                    })
                    .opacity(presence.opacity.value(now) * icon_opacity)
                    .transform(gpui::ElementTransform::translate(
                        px(presence.x.value(now)),
                        px(0.),
                    ))
                    .child(icon("magnifying-glass", 20., hex(crate::theme::BODY)))
            };
            let mut icons = Vec::new();
            if header.left.mounted(now) {
                icons.push(search_icon(&header.left, true));
            }
            if header.right.mounted(now) {
                icons.push(search_icon(&header.right, false));
            }

            let open_handler = {
                let this = this.clone();
                Handler::new(move |window, cx| {
                    let this = this.clone();
                    window.defer(cx, move |window, cx| {
                        let _ = this.update(cx, |root, cx| root.open_search(window, cx));
                    });
                })
            };
            // Dev-OS fork: the search sits after the tabs
            let search_overrides = FocusOverrides::new()
                .with(
                    FocusDirection::Left,
                    if is_top_level {
                        FocusOverrideTarget::item(&format!(
                            "nav-pill-{}",
                            nav_sections[nav_len - 1].0
                        ))
                    } else {
                        FocusOverrideTarget::item(HEADER_BACK_BUTTON_ID)
                    },
                )
                .with(FocusDirection::Right, FocusOverrideTarget::Block);
            let mut trigger = FocusItem::new(HEADER_SEARCH_INPUT_ID)
                .primary(open_handler.clone())
                .accept_mouse_in_gamepad_mode()
                .navigation_overrides(search_overrides);
            // the open search's trigger takes no clicks
            if !open {
                trigger = trigger.on_click(open_handler.clone());
            }
            let trigger =
                trigger.wrap(div().id("header-search-trigger").absolute().inset_0().when(
                    pointer && !open,
                    |d| {
                        let this = this.clone();
                        d.on_hover(move |hovered, _, cx| {
                            let hovered = *hovered;
                            let _ = this.update(cx, |root, cx| {
                                if root.header.hovered != hovered {
                                    root.header.hovered = hovered;
                                    cx.notify();
                                }
                            });
                        })
                    },
                ));

            let input_t = header.input_t.value(now);
            let input_visible = open || input_t > 0.0;
            let input = {
                let this = this.clone();
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .w(relative(input_t))
                    .when(input_visible, |d| d.min_w(px(180.)).pr(px(14.)).pl(px(44.)))
                    .child(
                        text_input("header-search-text")
                            .grayscale_text()
                            .accepts_input(open)
                            .state(header.search.text.downgrade())
                            .placeholder(if fr {
                                "Rechercher un jeu..."
                            } else {
                                "Looking for anything in particular?"
                            })
                            .placeholder_color(white(0.5 * input_t * input_t))
                            .selection_color(hsla(rgba8(0x3e, 0x62, 0xc0, input_t)))
                            .caret_color(hsla(crate::big_picture::theme::white(input_t)))
                            .caret_w(px(1.))
                            .flex_1()
                            .min_w_0()
                            .text_size(px(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .line_height(theme::normal_line_height(14.))
                            .text_color(crate::big_picture::theme::white(input_t))
                            .whitespace_nowrap(),
                    )
                    .on_key_down(move |event, window, cx| {
                        let key = event.keystroke.key.as_str();
                        if key == "enter" {
                            let _ = this.update(cx, |root, cx| root.submit_search(window, cx));
                            cx.stop_propagation();
                        } else if key == "escape" {
                            let _ = this.update(cx, |root, cx| {
                                if root.header.open {
                                    root.close_search_keeping_focus(window, cx);
                                }
                            });
                            cx.stop_propagation();
                        }
                    })
            };

            let bg = crate::theme::mix(theme::glass(), theme::surface(), header.bg_open.value(now));
            let open_t = header.bg_open.value(now);
            let form = div()
                .id("header-search")
                .relative()
                .flex()
                .items_center()
                .flex_none()
                .h(px(42.))
                .w(px(if open { 280. } else { 46. }))
                .rounded(px(12.))
                .bg(bg)
                .border_1()
                .border_color(if trigger_visible || open {
                    theme::ring()
                } else {
                    theme::white(0.10)
                })
                .when(open_t > 0., |d| {
                    d.shadow(vec![
                        gpui::BoxShadow::new(
                            px(0.),
                            px(8.),
                            crate::big_picture::theme::black(0.6 * open_t),
                        )
                        .blur_radius(px(24. / 2.)),
                    ])
                })
                .on_mouse_down_out({
                    let this = this.clone();
                    move |event, window, cx| {
                        let position = event.position;
                        let _ = this.update(cx, |root, cx| {
                            if root.header_is_keyboard_target()
                                && root.keyboard_dock_bounds(window).contains(&position)
                            {
                                return;
                            }
                            if root.header.open {
                                root.dismiss_search_and_keyboard(window, cx);
                            }
                        });
                    }
                })
                .children(icons);
            let form = if open {
                form.child(trigger).child(input)
            } else {
                form.child(input).child(trigger)
            };

            // Centered floating pill navbar on top-level routes
            let pill_navbar = is_top_level.then(|| {
                let pills: Vec<AnyElement> = nav_sections
                    .iter()
                    .enumerate()
                    .map(|(idx, &(id, label, path))| {
                        let focus_id = format!("nav-pill-{id}");
                        let active = active_nav == Some(id);
                        let focused = nav::is_focus_visible(&focus_id);
                        let this = this.clone();
                        let click = Handler::new(move |_, cx| {
                            let this = this.clone();
                            cx.defer(move |cx| {
                                let _ = this.update(cx, |root, cx| {
                                    nav::audio::play(nav::audio::Cue::Scroll);
                                    root.navigate(path, false, cx);
                                });
                            });
                        });
                        let mut overrides = FocusOverrides::new();
                        if idx > 0 {
                            overrides = overrides.with(
                                FocusDirection::Left,
                                FocusOverrideTarget::item(&format!(
                                    "nav-pill-{}",
                                    nav_sections[idx - 1].0
                                )),
                            );
                        }
                        if idx + 1 < nav_sections.len() {
                            overrides = overrides.with(
                                FocusDirection::Right,
                                FocusOverrideTarget::item(&format!(
                                    "nav-pill-{}",
                                    nav_sections[idx + 1].0
                                )),
                            );
                        } else {
                            overrides = overrides.with(
                                FocusDirection::Right,
                                FocusOverrideTarget::item(HEADER_SEARCH_INPUT_ID),
                            );
                        }
                        FocusItem::new(focus_id.clone())
                            .label(label)
                            .primary(click.clone())
                            .on_click(click)
                            .accept_mouse_in_gamepad_mode()
                            .navigation_overrides(overrides)
                            .wrap(
                                div()
                                    .id(SharedString::from(focus_id))
                                    .relative()
                                    .flex_none()
                                    .h(px(46. * k))
                                    .px(px(if active { 15. } else { 8. } * k))
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .cursor_pointer()
                                    .font_family(crate::marelle::title_font())
                                    .text_size(px(17. * k))
                                    .map(|d| {
                                        if active {
                                            // the hopscotch dome
                                            d.rounded_t(px(23. * k))
                                                .rounded_b(px(8. * k))
                                                .bg(hex(crate::marelle::CITRON))
                                                .text_color(hex(crate::marelle::ON_ACCENT))
                                                .font_weight(FontWeight::BOLD)
                                        } else {
                                            d.rounded(px(10. * k))
                                                .text_color(if focused {
                                                    theme::text()
                                                } else {
                                                    theme::text_secondary()
                                                })
                                                .font_weight(FontWeight::SEMIBOLD)
                                        }
                                    })
                                    .when(focused, |d| {
                                        d.child(crate::big_picture::components::outline(
                                            2.5,
                                            3.,
                                            if active { 16. } else { 10. } * k,
                                            theme::ring(),
                                        ))
                                    })
                                    .when(pointer && !active, |d| {
                                        d.hover(|s| s.bg(theme::white(0.08)))
                                    })
                                    .whitespace_nowrap()
                                    .child(label)
                                    .when(id == "downloads" && downloading_count > 0, |d| {
                                        d.child(
                                            div()
                                                .min_w(px(20.))
                                                .h(px(20.))
                                                .px(px(6.))
                                                .rounded_full()
                                                .bg(theme::accent_teal())
                                                .text_color(theme::background())
                                                .text_size(px(11.))
                                                .font_weight(FontWeight::BOLD)
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(downloading_count.to_string()),
                                        )
                                    }),
                            )
                            .into_any_element()
                    })
                    .collect();

                let lb_this = this.clone();
                let rb_this = this.clone();

                div()
                    .flex_1()
                    .min_w_0()
                    // the open search takes the room of the last tabs
                    .when(open, |d| d.overflow_hidden())
                    .flex()
                    .items_center()
                    .gap(px(2. * k))
                    .child(
                        div()
                            .id("header-pill-lb")
                            // LB / RB are the settings' own tabs' there
                            .when(settings_tab_bumper_owner, |d| d.opacity(0.))
                            .px(px(4.))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                let this = lb_this.clone();
                                cx.defer(move |cx| {
                                    let _ = this.update(cx, |root, cx| {
                                        nav::audio::play(nav::audio::Cue::Scroll);
                                        root.navigate(prev_section_path, false, cx);
                                    });
                                });
                            })
                            .child(crate::big_picture::components::bumper_badge::bumper_badge(
                                "LB", false,
                            )),
                    )
                    .children(pills)
                    .child(
                        div()
                            .id("header-pill-rb")
                            .when(settings_tab_bumper_owner, |d| d.opacity(0.))
                            .px(px(4.))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                let this = rb_this.clone();
                                cx.defer(move |cx| {
                                    let _ = this.update(cx, |root, cx| {
                                        nav::audio::play(nav::audio::Cue::Scroll);
                                        root.navigate(next_section_path, false, cx);
                                    });
                                });
                            })
                            .child(crate::big_picture::components::bumper_badge::bumper_badge(
                                "RB", false,
                            )),
                    )
            });

            let header_layer = ids::normalize_big_picture_pathname(self.pathname()) != "/settings";
            div()
                .when(header_layer, |d| d.compositing_layer())
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(theme::HEADER_HEIGHT))
                .px(px(theme::spacing(16.)))
                .flex()
                .items_center()
                .gap(px(14. * k))
                // the page scrolls under the bar and fades out there
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(theme::HEADER_HEIGHT + 16.))
                        .bg(gpui::linear_gradient(
                            180.,
                            gpui::linear_color_stop(
                                theme::with_alpha(theme::background(), 0.94),
                                0.72,
                            ),
                            gpui::linear_color_stop(theme::with_alpha(theme::background(), 0.), 1.),
                        ))
                        .opacity(if covered { 1. } else { 0. }),
                )
                .child(nav::elements::region_probe(
                    ids::BIG_PICTURE_HEADER_REGION_ID,
                ))
                .when(is_top_level, |d| {
                    d.child(crate::marelle::mark(40. * k, hex(crate::marelle::CITRON)))
                })
                .child(back)
                .children(pill_navbar)
                .when(!is_top_level, |d| d.child(div().flex_1()))
                .child(form)
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .text_size(px(17. * k))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text())
                        .children(super::battery::charge().map(|(percent, plugged)| {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .when(plugged, |d| {
                                    d.child(icon(
                                        "lightning-fill",
                                        15. * k,
                                        hex(crate::marelle::CITRON),
                                    ))
                                })
                                .child(format!("{percent} %"))
                        }))
                        .child(clock),
                )
                .into_any_element()
        })
    }
}
