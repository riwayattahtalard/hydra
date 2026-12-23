//! Dev-OS fork: Marelle's title bar. The mark over the rail, then back, the
//! search, the live download, the notifications, Big Picture and the
//! avatar, and the window's own buttons. Upstream's bar still draws while a
//! custom theme is on.

use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, MotionDurationExt,
    ParentElement, Stateful, StatefulInteractiveElement, Styled, Window, WindowControlArea, canvas,
    div, img, millis, prelude::*, px, svg,
};

use super::{TitleBar, caption_button, drag_area, linux_control};
use crate::assets::icon;
use crate::marelle::{self, say};
use crate::nav::NavEvent;
use crate::shell::TITLE_BAR_HEIGHT;
use crate::sidebar::rail;
use crate::theme::{self, ease, hex};

const CONTROL: f32 = 40.0;
/// The caption buttons keep Windows' own height, at the top.
const CAPTION_HEIGHT: f32 = 36.0;
/// The room the update indicator takes beside the search.
const UPDATE_ROOM: f32 = 170.0;

/// A square or wide block in the bar.
fn block(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .occlude()
        .relative()
        .flex_none()
        .h(px(CONTROL))
        .min_w(px(CONTROL))
        .rounded(px(12.))
        .bg(hex(marelle::PANEL))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .text_size(px(14.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(hex(marelle::INK))
        .whitespace_nowrap()
        .cursor_pointer()
        .transitions(|t| t.bg(millis(120).with_easing(ease)))
        .hover(|s| s.bg(hex(marelle::RAISED)))
        .map(crate::components::focus::keyboard_button)
}

fn glyph(name: &str, size: f32) -> gpui::Svg {
    svg()
        .path(icon(name))
        .size(px(size))
        .flex_none()
        .text_color(hex(marelle::INK))
}

impl TitleBar {
    pub(super) fn marelle_bar(
        &mut self,
        field: Stateful<Div>,
        focused: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let native = crate::services::prefs::native_decorations();
        let mac = cfg!(target_os = "macos");
        let maximized = window.is_maximized();
        self.update_room.set(UPDATE_ROOM);

        let session = crate::app::session(cx).read(cx);
        let signed_in = session.signed_in;
        let avatar = session.avatar.clone();
        let unread = session.unread_notifications;
        let unread_chat = session.unread_chat;
        let running = session
            .running_game
            .clone()
            .filter(|(title, _)| signed_in && !title.is_empty())
            .map(|(title, _)| title);
        let download = crate::sidebar::live_download(cx).map(|(_, progress)| progress);

        let brand = div()
            .w(px(rail::WIDTH))
            .h_full()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(hex(theme::DARK_BACKGROUND))
            // macOS keeps this corner for its traffic lights
            .when(!mac, |d| d.child(marelle::mark(40., hex(marelle::CITRON))));

        let can_back = self.can_back;
        let back = crate::components::title_tip::title(
            block("back")
                .when(!can_back, |d| d.opacity(0.4).cursor_default())
                .child(glyph("bp-arrow-left", 18.))
                .on_click(cx.listener(|_, _, _, cx| cx.emit(NavEvent::Back))),
            crate::app::tr("header.back"),
        );
        let forward = self.can_forward.then(|| {
            crate::components::title_tip::title(
                block("forward")
                    .child(glyph("arrow-right", 16.))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(NavEvent::Forward))),
                crate::app::tr("header.forward"),
            )
        });

        let field = field
            .max_w(px(420.))
            .h(px(CONTROL))
            .rounded(px(12.))
            .bg(hex(marelle::PANEL))
            .border_color(if focused {
                hex(marelle::CITRON)
            } else {
                hex(marelle::PANEL)
            })
            .px(px(14.));

        let dot = |show: bool, color: u32| {
            show.then(|| {
                div()
                    .absolute()
                    .top(px(-3.))
                    .right(px(-3.))
                    .size(px(12.))
                    .rounded_full()
                    .bg(hex(color))
                    .border_2()
                    .border_color(hex(theme::BACKGROUND))
            })
        };

        let bell = crate::components::title_tip::title(
            block("title-bar-notifications")
                .child(glyph("bp-bell", 18.))
                .children(dot(unread > 0, marelle::CITRON))
                .on_click(
                    cx.listener(|_, _, _, cx| cx.emit(NavEvent::Navigate("/notifications".into()))),
                ),
            crate::app::tr("sidebar.notifications"),
        );

        let profile = div()
            .id("title-bar-profile")
            .occlude()
            .relative()
            .flex_none()
            .size(px(CONTROL))
            .cursor_pointer()
            .map(crate::components::focus::keyboard_button)
            .on_click(|_, _, cx| rail::toggle_profile_menu(cx))
            .child(
                canvas(
                    |bounds, _, _| rail::set_avatar_bounds(bounds),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .child(
                // the dome again
                div()
                    .size_full()
                    .rounded_t(px(CONTROL / 2.))
                    .rounded_b(px(10.))
                    .bg(hex(marelle::RAISED))
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|d| match avatar {
                        Some(image) => d.child(
                            img(image)
                                .size_full()
                                .rounded_t(px(CONTROL / 2.))
                                .rounded_b(px(10.)),
                        ),
                        None => d.child(glyph("person", 18.)),
                    }),
            )
            .children(dot(signed_in && unread_chat > 0, marelle::CORAL));
        let profile = crate::components::title_tip::title(
            profile,
            if signed_in {
                crate::app::collapse_spaces(&crate::app::session(cx).read(cx).display_name).into()
            } else {
                crate::app::tr("sidebar.sign_in")
            },
        );

        let route = self.route.clone();
        div()
            .id("title-bar")
            .relative()
            .w_full()
            .h(px(TITLE_BAR_HEIGHT))
            .flex()
            .items_center()
            .gap(px(10.))
            .bg(hex(theme::BACKGROUND))
            .map(drag_area)
            .child(brand)
            .child(div().w(px(18.)).flex_none())
            .child(back)
            .children(forward)
            .child(div().flex_1().min_w(px(120.)).flex().child(field))
            .child(self.update.clone())
            // the game that runs
            .children(running.map(|title| {
                div()
                    .flex_none()
                    .max_w(px(180.))
                    .h(px(CONTROL))
                    .px(px(14.))
                    .rounded(px(12.))
                    .bg(hex(marelle::PANEL))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .size(px(8.))
                            .flex_none()
                            .rounded_full()
                            .bg(hex(theme::SUCCESS)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(marelle::INK))
                            .child(title),
                    )
            }))
            .children(download.map(|progress| {
                block("title-bar-download")
                    .px(px(14.))
                    .child(glyph("bp-download-simple", 18.))
                    .child(progress)
                    .on_click(
                        cx.listener(|_, _, _, cx| cx.emit(NavEvent::Navigate("/downloads".into()))),
                    )
            }))
            .when(
                self.signed_in && crate::services::support::reachable(),
                |bar| bar.child(super::feedback_button(route)),
            )
            .child(bell)
            .child(
                block("title-bar-big-picture")
                    .px(px(14.))
                    .child(glyph("bp-game-controller", 18.))
                    .child(self.shared.tr("sidebar.big_picture"))
                    .on_click(|_, _, cx| crate::big_picture::open(cx)),
            )
            .child(profile)
            .when(native || mac, |bar| bar.pr(px(12.)))
            .when(!native && !mac, |bar| {
                bar.child(
                    div()
                        .flex()
                        .flex_none()
                        .self_start()
                        .h(px(CAPTION_HEIGHT))
                        .children(captions(maximized)),
                )
            })
            .into_any_element()
    }
}

/// Minimize, maximize and close, as each system draws them.
fn captions(maximized: bool) -> Vec<AnyElement> {
    let linux = cfg!(target_os = "linux");
    [
        (
            "minimize",
            if linux { "dash" } else { "caption-minimize" },
            WindowControlArea::Min,
        ),
        (
            "maximize",
            match (linux, maximized) {
                (true, true) => "screen-normal",
                (true, false) => "screen-full",
                (false, true) => "caption-restore",
                (false, false) => "caption-maximize",
            },
            WindowControlArea::Max,
        ),
        (
            "close",
            if linux { "x-small" } else { "caption-close" },
            WindowControlArea::Close,
        ),
    ]
    .into_iter()
    .map(|(id, glyph, area)| {
        let close = id == "close";
        if linux {
            linux_control(id, glyph, area, close).into_any_element()
        } else {
            caption_button(id, glyph, area, close).into_any_element()
        }
    })
    .collect()
}

/// The search field's hint: the whole app, or the library while it shows.
pub(super) fn search_hint(on_library: bool) -> &'static str {
    if on_library {
        say("Search your library", "Rechercher dans votre bibliothèque")
    } else {
        say(
            "Search a game, a recomp, a ROM",
            "Rechercher un jeu, une recomp, une ROM",
        )
    }
}
