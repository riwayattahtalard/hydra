//! Dev-OS fork: "Updates ready" on Big Picture's home, under the path: a
//! first cell for all of them, then one per port or emulator. A starts it,
//! or opens the page of the ones that need it.

use gpui::{
    AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
    div, prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use crate::big_picture::nav::{
    self, Handler, elements::FocusItem, elements::Group, layout as nav_ids,
};
use crate::big_picture::theme;
use crate::marelle::{self, say};
use crate::services::port_updates::{self, State, Update, Updates};
use crate::theme::hex;

pub const REGION_ID: &str = "home-updates";
pub const FINISH_REGION_ID: &str = "home-finish";
const ALL_ID: &str = "home-updates-all";
/// The cells of a row, "all" among them.
const CELLS: usize = 5;
const GAP: f32 = 16.;
const HEIGHT: f32 = 92.;

/// "Update all" only when there is more than one thing to do.
fn has_all(updates: &Updates) -> bool {
    updates.ready() > 1
}

pub struct Cell {
    pub id: String,
    pub title: String,
    pub line: String,
    pub citron: bool,
    pub failed: bool,
    pub go: Handler,
}

fn cell_of(update: &Update) -> Cell {
    let (slug, path) = (update.slug.clone(), update.path());
    let system = update.is_emulator();
    let state = update.state.clone();
    let line = match &state {
        State::Failed(_) | State::Copy(_) | State::Building(_) => update.line(),
        State::Elsewhere if update.build => update.line(),
        State::Ready | State::Elsewhere | State::Launcher | State::Build => {
            format!(
                "{} · {}",
                port_updates::action_label(&state),
                update.newest()
            )
        }
        _ => port_updates::action_label(&state),
    };
    Cell {
        id: format!("{REGION_ID}-{slug}"),
        title: update.name.clone(),
        line,
        citron: false,
        failed: matches!(state, State::Failed(_)),
        go: Handler::new(move |_, cx| match state {
            State::Elsewhere => {
                crate::big_picture::navigate(if system { "/emulators" } else { &path }, cx);
            }
            State::Launcher => port_updates::open_launcher(&slug, cx),
            State::Copy(_) => port_updates::pick_copy(&slug, cx),
            State::Building(_) => stop_twice(&slug, cx),
            _ => port_updates::start(&slug, cx),
        }),
    }
}

/// A build takes long and A is under the thumb: stopped by a second press.
fn stop_twice(slug: &str, cx: &mut gpui::App) {
    use crate::big_picture::components::toast;
    use std::cell::RefCell;
    use std::time::{Duration, Instant};
    thread_local! {
        static ASKED: RefCell<Option<(String, Instant)>> = const { RefCell::new(None) };
    }
    let asked = ASKED.with(|a| a.borrow_mut().take());
    if asked.is_some_and(|(s, at)| s == slug && at.elapsed() < Duration::from_secs(5)) {
        port_updates::stop_build(slug);
        return;
    }
    ASKED.with(|a| *a.borrow_mut() = Some((slug.to_string(), Instant::now())));
    toast::show_warning(
        say("Press again to stop", "Appuyez encore pour arrêter"),
        Default::default(),
        cx,
    );
}

/// The row, `width` wide; none while everything is up to date.
pub fn render(
    updates: &Updates,
    up: &FocusOverrideTarget,
    down: Option<FocusOverrideTarget>,
    width: f32,
) -> Option<AnyElement> {
    if updates.items.is_empty() {
        return None;
    }
    let mut cells = Vec::new();
    if has_all(updates) {
        cells.push(Cell {
            id: ALL_ID.into(),
            title: say("Update all", "Tout mettre à jour").into(),
            line: if marelle::french() {
                format!("{} prêtes", updates.ready())
            } else {
                format!("{} ready", updates.ready())
            },
            citron: true,
            failed: false,
            go: Handler::new(|_, cx| port_updates::start_all(cx)),
        });
    }
    let room = CELLS - cells.len();
    cells.extend(updates.items.iter().take(room).map(cell_of));
    Some(row(
        REGION_ID,
        say("Updates ready", "Mises à jour prêtes"),
        cells,
        up,
        down,
        width,
    ))
}

/// The "To finish" row (services/to_finish.rs); none without such a game.
pub fn to_finish(
    up: &FocusOverrideTarget,
    down: Option<FocusOverrideTarget>,
    width: f32,
) -> Option<AnyElement> {
    let cells: Vec<Cell> = crate::services::to_finish::list(&crate::app::library(), CELLS)
        .into_iter()
        .map(|game| {
            let path = game.path();
            Cell {
                id: format!("{FINISH_REGION_ID}-{}-{}", game.shop, game.object_id),
                title: game.title,
                line: game.line,
                citron: false,
                failed: false,
                go: Handler::new(move |_, cx| {
                    crate::big_picture::navigate(&path, cx);
                }),
            }
        })
        .collect();
    (!cells.is_empty()).then(|| {
        row(
            FINISH_REGION_ID,
            say("To finish", "À finir"),
            cells,
            up,
            down,
            width,
        )
    })
}

/// A titled row of cells, `width` wide.
fn row(
    region: &'static str,
    title: &'static str,
    cells: Vec<Cell>,
    up: &FocusOverrideTarget,
    down: Option<FocusOverrideTarget>,
    width: f32,
) -> AnyElement {
    let count = cells.len();
    let cell_w = ((width - GAP * (CELLS as f32 - 1.)) / CELLS as f32).floor();
    let row = Group::horizontal(region).scope(|| {
        let boxes: Vec<AnyElement> = cells
            .into_iter()
            .enumerate()
            .map(|(index, cell)| {
                let mut overrides = FocusOverrides::new();
                overrides.set(FocusDirection::Up, Some(up.clone()));
                overrides.set(
                    FocusDirection::Down,
                    Some(down.clone().unwrap_or(FocusOverrideTarget::Block)),
                );
                if index == 0 {
                    overrides.set(
                        FocusDirection::Left,
                        Some(nav::get_item_focus_target(nav_ids::sidebar_item_ids::HOME)),
                    );
                }
                if index + 1 == count {
                    overrides.set(FocusDirection::Right, Some(FocusOverrideTarget::Block));
                }
                draw(cell, overrides, cell_w)
            })
            .collect();
        div()
            .relative()
            .flex()
            .gap(px(GAP))
            .child(nav::elements::region_probe(region))
            .children(boxes)
            .into_any_element()
    });
    div()
        .px(px(theme::spacing(16.)))
        .pb(px(theme::spacing(10.)))
        .flex()
        .flex_col()
        .gap(px(18.))
        .child(marelle::title(title, 28.))
        .child(row)
        .into_any_element()
}

fn draw(cell: Cell, overrides: FocusOverrides, width: f32) -> AnyElement {
    let focused = nav::is_focus_visible(&cell.id);
    let (ground, ink, mute) = if cell.citron {
        (marelle::CITRON, marelle::ON_ACCENT, marelle::ON_ACCENT)
    } else {
        (marelle::PANEL, marelle::INK, marelle::MUTE)
    };
    FocusItem::new(cell.id.clone())
        .label(cell.title.clone())
        .primary(cell.go.clone())
        .on_click(cell.go)
        .navigation_overrides(overrides)
        .wrap(
            div()
                .id(SharedString::from(cell.id))
                .relative()
                .flex_none()
                .w(px(width))
                .h(px(HEIGHT))
                .px(px(20.))
                .rounded(px(14.))
                .bg(hex(ground))
                .cursor_pointer()
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(px(18.))
                        .line_height(px(24.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(ink))
                        .truncate()
                        .child(SharedString::from(cell.title)),
                )
                .child(
                    div()
                        .text_size(px(15.))
                        .line_height(px(20.))
                        .text_color(hex(if cell.failed { marelle::CORAL } else { mute }))
                        .truncate()
                        .child(SharedString::from(cell.line)),
                )
                .when(focused, |d| {
                    d.child(
                        div()
                            .absolute()
                            .top(px(-7.))
                            .left(px(-7.))
                            .right(px(-7.))
                            .bottom(px(-7.))
                            .rounded(px(21.))
                            .border_3()
                            .border_color(theme::ring()),
                    )
                }),
        )
        .into_any_element()
}
