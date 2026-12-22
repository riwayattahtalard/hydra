//! Dev-OS fork: Marelle's rail. Nine sections, a glyph over its name, the
//! current one a citron dome. It stands in for upstream's sidebar while no
//! custom theme is on (their CSS styles that one); the games live on the
//! Library page and the profile in the title bar.

use std::cell::{Cell, RefCell};

use gpui::{
    AnyElement, App, Bounds, Context, FontWeight, InteractiveElement, IntoElement,
    MotionDurationExt, ParentElement, Pixels, StatefulInteractiveElement, Styled, WeakEntity,
    Window, div, millis, prelude::*, px, svg,
};

use super::Sidebar;
use crate::assets::icon;
use crate::marelle::{self, say};
use crate::nav::{NavEvent, RouteName};
use crate::theme::{self, ease, hex, white};

/// The rail's width; the title bar's mark sits over it.
pub const WIDTH: f32 = 132.0;
const ITEM_WIDTH: f32 = 118.0;
const ITEM_HEIGHT: f32 = 62.0;
const MENU_WIDTH: f32 = 240.0;

thread_local! {
    static SIDEBAR: RefCell<Option<WeakEntity<Sidebar>>> = const { RefCell::new(None) };
    /// The title bar's avatar, which the profile menu hangs from.
    static AVATAR: Cell<Option<Bounds<Pixels>>> = const { Cell::new(None) };
}

/// Whether the rail stands in for the sidebar.
pub fn on() -> bool {
    crate::custom_theme::current().is_none()
}

pub(super) fn register(sidebar: WeakEntity<Sidebar>) {
    SIDEBAR.with(|s| *s.borrow_mut() = Some(sidebar));
}

pub fn set_avatar_bounds(bounds: Bounds<Pixels>) {
    AVATAR.with(|a| a.set(Some(bounds)));
}

/// What the profile menu hangs from: a box of the menu's width whose right
/// edge is the avatar's.
pub(super) fn menu_anchor() -> Option<Bounds<Pixels>> {
    let avatar = AVATAR.with(Cell::get)?;
    Some(Bounds::new(
        gpui::point(
            avatar.origin.x + avatar.size.width - px(MENU_WIDTH),
            avatar.origin.y,
        ),
        gpui::size(px(MENU_WIDTH), avatar.size.height),
    ))
}

/// The avatar was pressed: the profile menu, or the sign-in window.
pub fn toggle_profile_menu(cx: &mut App) {
    if !crate::app::session(cx).read(cx).signed_in {
        crate::services::auth::sign_in(cx);
        return;
    }
    if let Some(sidebar) = SIDEBAR
        .with(|s| s.borrow().clone())
        .and_then(|s| s.upgrade())
    {
        sidebar.update(cx, |s, cx| {
            let open = !s.menu_open;
            s.toggle_menu(open, cx);
        });
    }
}

struct Entry {
    id: &'static str,
    glyph: &'static str,
    label: gpui::SharedString,
    path: &'static str,
    route: RouteName,
}

impl Sidebar {
    fn rail_entries(&self) -> Vec<Entry> {
        let entry = |id, glyph, label: gpui::SharedString, path, route| Entry {
            id,
            glyph,
            label,
            path,
            route,
        };
        // French has shorter names for the rail
        let tr = |key: &str| -> gpui::SharedString {
            match key {
                _ if !crate::marelle::french() => self.shared.tr(key),
                "sidebar.home" => "Accueil".into(),
                "sidebar.leaderboards" => "Classements".into(),
                "sidebar.settings" => "Réglages".into(),
                _ => self.shared.tr(key),
            }
        };
        let mut entries = vec![
            entry("home", "bp-house", tr("sidebar.home"), "/", RouteName::Home),
            entry(
                "library",
                "bp-books",
                tr("sidebar.library"),
                "/library",
                RouteName::Library,
            ),
            entry(
                "catalogue",
                "bp-monitor",
                say("PC games", "Jeux PC").into(),
                "/catalogue",
                RouteName::Catalogue,
            ),
            entry(
                "emulation-games",
                "bp-game-controller",
                say("Emulation", "Émulation").into(),
                "/emulation-games",
                RouteName::EmulationGames,
            ),
            entry(
                "recomp-catalog",
                "bp-puzzle-piece",
                "Recomps".into(),
                "/recomp-catalog",
                RouteName::RecompCatalog,
            ),
            entry(
                "emulators",
                "bp-squares-four",
                say("Emulators", "Émulateurs").into(),
                "/emulators",
                RouteName::Emulators,
            ),
            entry(
                "downloads",
                "bp-download-simple",
                tr("sidebar.downloads"),
                "/downloads",
                RouteName::Downloads,
            ),
        ];
        if self.leaderboards {
            entries.push(entry(
                "leaderboards",
                "bp-trophy",
                tr("sidebar.leaderboards"),
                "/leaderboards",
                RouteName::Leaderboards,
            ));
        }
        entries.push(entry(
            "settings",
            "bp-gear-six",
            tr("sidebar.settings"),
            "/settings",
            RouteName::Settings,
        ));
        entries
    }

    /// The section a page belongs to: a game is in the library, a recomp's
    /// page in the recomps.
    fn rail_section(&self) -> RouteName {
        match self.route {
            RouteName::Game | RouteName::Achievements => RouteName::Library,
            RouteName::Recompilation => RouteName::RecompCatalog,
            route => route,
        }
    }

    pub(super) fn render_rail(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = std::time::Instant::now();
        self.icons.drop_evicted(window);
        // the profile menu, under the title bar's avatar
        let menu_t = self.menu_t.value(now);
        if self.menu_t.running(now) {
            window.request_animation_frame();
            crate::shell::animating();
        }
        if self.menu_alive && !self.menu_open && !self.menu_t.running(now) {
            self.menu_alive = false;
        }
        self.profile_bounds.set(menu_anchor());
        let signed_in = crate::app::session(cx).read(cx).signed_in;
        let profile_menu = (self.menu_alive && signed_in)
            .then(|| self.profile_menu(menu_t, window, cx))
            .flatten();

        // the Downloads glyph fills with the download, and takes the game
        // that flies into it
        let (shown, landed_at) = crate::services::download_indicator::entity(cx)
            .map(|i| {
                let i = i.read(cx);
                (i.shown(), i.landed_at)
            })
            .unwrap_or((crate::services::download_indicator::IDLE, None));
        self.download_icon.apply(shown, now);
        if self.download_icon.running(now, landed_at) {
            window.request_animation_frame();
            crate::shell::animating();
        }
        let flash = landed_at
            .map(|at| {
                crate::components::download_icon::flash(
                    now.duration_since(at).as_secs_f32() * 1000.0,
                )
            })
            .unwrap_or(0.0);

        let section = self.rail_section();
        let mut items = Vec::new();
        for entry in self.rail_entries() {
            let active = entry.route == section;
            let ink = hex(if active {
                marelle::ON_ACCENT
            } else {
                marelle::MUTE
            });
            let glyph = if entry.route == RouteName::Downloads {
                self.download_icon
                    .element(ink, now, landed_at)
                    .into_any_element()
            } else {
                svg()
                    .path(icon(entry.glyph))
                    .size(px(22.))
                    .flex_none()
                    .text_color(ink)
                    .into_any_element()
            };
            let flash = if entry.route == RouteName::Downloads {
                flash
            } else {
                0.0
            };
            let path = entry.path;
            let leaderboards = entry.route == RouteName::Leaderboards;
            items.push(
                div()
                    .id(entry.id)
                    .relative()
                    .flex_none()
                    .w(px(ITEM_WIDTH))
                    .h(px(ITEM_HEIGHT))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(5.))
                    .rounded(px(14.))
                    .bg(white(0.0))
                    .when(active, |d| {
                        // the dome
                        d.bg(hex(marelle::CITRON))
                            .rounded_t(px(ITEM_HEIGHT / 2.))
                            .rounded_b(px(12.))
                    })
                    .transitions(|t| t.bg(millis(120).with_easing(ease)))
                    .when(!active, |d| d.hover(|s| s.bg(hex(marelle::PANEL))))
                    .cursor_pointer()
                    .map(crate::components::focus::keyboard_button)
                    .when(flash > 0.001, |d| {
                        d.child(div().absolute().inset_0().rounded(px(14.)).bg(white(flash)))
                    })
                    .child(glyph)
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(17.))
                            .font_weight(if active {
                                FontWeight::BOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(ink)
                            .whitespace_nowrap()
                            .child(entry.label),
                    )
                    .on_click(
                        cx.listener(move |_, _, _, cx| cx.emit(NavEvent::Navigate(path.into()))),
                    )
                    // the boards are on their way before the click
                    .when(leaderboards, |d| {
                        d.on_hover(|hovered, _, cx| {
                            if *hovered {
                                crate::ui_thread::background(|| {
                                    crate::pages::leaderboards::prefetch(cx)
                                });
                            }
                        })
                    })
                    .into_any_element(),
            );
        }
        div()
            .id("sidebar")
            .relative()
            .size_full()
            .bg(hex(theme::DARK_BACKGROUND))
            .children(profile_menu)
            .child(
                div()
                    .id("rail-items")
                    .size_full()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .pt(px(14.))
                    .pb(px(14.))
                    .children(items)
                    // the Decky plugin (Linux, with ~/homebrew)
                    .children(crate::services::decky::sidebar_item(cx)),
            )
            .into_any_element()
    }
}
