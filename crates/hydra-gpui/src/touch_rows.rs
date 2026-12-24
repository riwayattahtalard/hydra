//! Dev-OS fork: the rows a finger scrolls sideways. Windows wants to know,
//! as the finger lands, whether sliding it sideways is a gesture or a drag of
//! the mouse: a slider, a picture to move and Big Picture's carousels need
//! the drag, a plain scrolling row needs the gesture. So the rows say where
//! they are, and `touch_scroll` asks here.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use gpui::{
    AnyWindowHandle, Bounds, Div, InteractiveElement, IntoElement, ParentElement, Pixels, Point,
    Stateful, Styled, canvas,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Row,
    /// What is dragged, over a page that may have rows: it wins.
    Drag,
}

/// Where a row was last painted. It lives in the element's state, so it goes
/// with the row, and stays while a cached view isn't painted again.
struct Zone {
    window: AnyWindowHandle,
    kind: Kind,
    bounds: Cell<Bounds<Pixels>>,
}

thread_local! {
    static ZONES: RefCell<Vec<Weak<Zone>>> = const { RefCell::new(Vec::new()) };
}

/// A row that scrolls sideways (`overflow_x_scroll`), made to follow the
/// finger.
pub fn row(scroller: Stateful<Div>) -> Stateful<Div> {
    scroller
        // the page under it would take a sideways move for its own
        .on_scroll_wheel(|event, window, cx| {
            let delta = event.delta.pixel_delta(window.line_height());
            if event.delta.precise() && delta.y == Pixels::ZERO {
                cx.stop_propagation();
            }
        })
        .child(zone(Kind::Row))
}

/// Put in a layer where things are dragged sideways: no row under it takes
/// the finger.
pub fn dragged() -> impl IntoElement {
    zone(Kind::Drag)
}

/// Takes no room. What it can be seen in is what its parent shows: a scroller
/// clips its children to itself.
fn zone(kind: Kind) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |_, _, window, _| {
            let shown = window.content_mask().bounds;
            let handle = window.window_handle();
            window.with_global_id("touch-zone".into(), |id, window| {
                window.with_element_state(id, |zone: Option<Rc<Zone>>, _| {
                    let zone = zone.unwrap_or_else(|| {
                        let zone = Rc::new(Zone {
                            window: handle,
                            kind,
                            bounds: Cell::default(),
                        });
                        ZONES.with_borrow_mut(|zones| zones.push(Rc::downgrade(&zone)));
                        zone
                    });
                    zone.bounds.set(shown);
                    ((), zone)
                })
            });
        },
    )
    .absolute()
    .size_0()
}

/// Whether a finger landing at `at` may scroll a row sideways.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn under(window: AnyWindowHandle, at: Point<Pixels>) -> bool {
    ZONES.with_borrow_mut(|zones| {
        zones.retain(|zone| zone.strong_count() > 0);
        sideways(
            zones
                .iter()
                .filter_map(Weak::upgrade)
                .filter(|zone| zone.window == window && zone.bounds.get().contains(&at))
                .map(|zone| zone.kind),
        )
    })
}

fn sideways(kinds: impl Iterator<Item = Kind>) -> bool {
    let mut row = false;
    for kind in kinds {
        match kind {
            Kind::Row => row = true,
            Kind::Drag => return false,
        }
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_row_with_nothing_to_drag_over_it_goes_sideways() {
        assert!(!sideways([].into_iter()));
        assert!(sideways([Kind::Row].into_iter()));
        assert!(!sideways([Kind::Row, Kind::Drag].into_iter()));
        assert!(!sideways([Kind::Drag, Kind::Row].into_iter()));
    }
}
