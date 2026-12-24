//! Dev-OS fork: a finger sliding on the screen scrolls what is under it, and the page keeps going a moment when it lets go (Windows: a
//! handheld's or a laptop's touch screen). Windows tells the gesture from a
//! tap, which stays a click, and works out the momentum: GPUI leaves its
//! WM_GESTURE messages unread, so they are read here.
//!
//! The moves become the pixel wheel events a touchpad sends, at the point
//! first touched, so every scroller follows without its own code (as
//! `autoscroll.rs` does). A finger sliding sideways scrolls the rows that say
//! so (`touch_rows.rs`); elsewhere it stays a drag of the mouse.

use std::cell::Cell;

use gpui::{
    AnyWindowHandle, Modifiers, PlatformInput, ScrollDelta, ScrollWheelEvent, TouchPhase, Window,
    point, px,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::Touch::{
    CloseGestureInfoHandle, GESTURECONFIG, GESTUREINFO, GESTURENOTIFYSTRUCT, GID_PAN,
    GetGestureInfo, HGESTUREINFO, SetGestureConfig,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{WM_GESTURE, WM_GESTURENOTIFY, WM_NCDESTROY};

const SUBCLASS: usize = 0x4d54_5343;

// winuser.h's GC_* and GF_*, which windows-sys leaves out
const GC_PAN: u32 = 0x01;
const GC_PAN_WITH_SINGLE_FINGER_VERTICALLY: u32 = 0x02;
const GC_PAN_WITH_SINGLE_FINGER_HORIZONTALLY: u32 = 0x04;
const GC_PAN_WITH_INERTIA: u32 = 0x10;
const GF_BEGIN: u32 = 0x01;
const GF_END: u32 = 0x04;

/// How far the finger goes, in device pixels, before the slide takes a side.
const SIDE_AFTER: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Axis {
    Across,
    Down,
}

/// One slide of the finger: where it started and where it was last, in the
/// window's device pixels, and the way it goes, kept until it ends.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Slide {
    start: (i32, i32),
    last: (i32, i32),
    axis: Option<Axis>,
}

/// The slide after this message, and how far the finger moved right and down.
/// `sideways` is whether it landed on a row.
fn step(
    slide: Option<Slide>,
    flags: u32,
    (x, y): (i32, i32),
    sideways: bool,
) -> (Slide, (i32, i32)) {
    let Some(mut slide) = slide.filter(|_| flags & GF_BEGIN == 0) else {
        let slide = Slide {
            start: (x, y),
            last: (x, y),
            axis: (!sideways).then_some(Axis::Down),
        };
        return (slide, (0, 0));
    };
    let (dx, dy) = (x - slide.last.0, y - slide.last.1);
    if slide.axis.is_none() && dx.abs().max(dy.abs()) >= SIDE_AFTER {
        slide.axis = Some(if dx.abs() > dy.abs() {
            Axis::Across
        } else {
            Axis::Down
        });
    }
    let moved = match slide.axis {
        // too short to tell: counted with the next one
        None => return (slide, (0, 0)),
        Some(Axis::Across) => (dx, 0),
        Some(Axis::Down) => (0, dy),
    };
    slide.last = (x, y);
    (slide, moved)
}

struct Target {
    window: AnyWindowHandle,
    slide: Cell<Option<Slide>>,
    /// The finger landed on a row.
    sideways: Cell<bool>,
}

/// Reads the finger's slides on `window` (every window goes through
/// `taskbar_identity::open_window`).
pub fn install(window: &Window) {
    let Ok(RawWindowHandle::Win32(handle)) =
        HasWindowHandle::window_handle(window).map(|handle| handle.as_raw())
    else {
        return;
    };
    let hwnd = handle.hwnd.get() as HWND;
    let target = Box::into_raw(Box::new(Target {
        window: window.window_handle(),
        slide: Cell::new(None),
        sideways: Cell::new(false),
    }));
    // SAFETY: this window's own thread; `target` lives until WM_NCDESTROY.
    unsafe {
        if SetWindowSubclass(hwnd, Some(gestures), SUBCLASS, target as usize) == 0 {
            drop(Box::from_raw(target));
            log::warn!("Touch scrolling: could not follow the window's gestures");
            return;
        }
        configure(hwnd, false);
    }
}

/// Which slides of one finger are gestures; the others are drags of the
/// mouse.
unsafe fn configure(hwnd: HWND, sideways: bool) {
    let (across, blocked) = if sideways {
        (GC_PAN_WITH_SINGLE_FINGER_HORIZONTALLY, 0)
    } else {
        // sliders, covers to move
        (0, GC_PAN_WITH_SINGLE_FINGER_HORIZONTALLY)
    };
    let config = GESTURECONFIG {
        dwID: GID_PAN,
        dwWant: GC_PAN | GC_PAN_WITH_SINGLE_FINGER_VERTICALLY | GC_PAN_WITH_INERTIA | across,
        dwBlock: blocked,
    };
    // SAFETY: a window of this thread, and a config that outlives the call.
    unsafe { SetGestureConfig(hwnd, 0, 1, &config, size_of::<GESTURECONFIG>() as u32) };
}

/// A finger lands: a row under it scrolls sideways too.
unsafe fn landed(hwnd: HWND, lparam: LPARAM, target: &Target) {
    // SAFETY: WM_GESTURENOTIFY carries a GESTURENOTIFYSTRUCT.
    let mut at = unsafe {
        let notify = &*(lparam as *const GESTURENOTIFYSTRUCT);
        POINT {
            x: notify.ptsLocation.x.into(),
            y: notify.ptsLocation.y.into(),
        }
    };
    // SAFETY: plain coordinates of this window.
    let scale = unsafe {
        ScreenToClient(hwnd, &mut at);
        GetDpiForWindow(hwnd).max(96) as f32 / 96.
    };
    let sideways = crate::touch_rows::under(
        target.window,
        point(px(at.x as f32 / scale), px(at.y as f32 / scale)),
    );
    target.sideways.set(sideways);
    // SAFETY: as above.
    unsafe { configure(hwnd, sideways) };
}

unsafe extern "system" fn gestures(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    subclass: usize,
    target: usize,
) -> LRESULT {
    // SAFETY: called by Windows on the window's thread, with the `Target`
    // `install` gave, freed only by the window's last message.
    unsafe {
        match message {
            WM_GESTURE if pan(hwnd, lparam, &*(target as *const Target)) => return 0,
            // Windows then goes on with it (DefSubclassProc)
            WM_GESTURENOTIFY => landed(hwnd, lparam, &*(target as *const Target)),
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(gestures), subclass);
                drop(Box::from_raw(target as *mut Target));
            }
            _ => {}
        }
        DefSubclassProc(hwnd, message, wparam, lparam)
    }
}

/// True when the message was a slide, now read (its handle is closed).
unsafe fn pan(hwnd: HWND, lparam: LPARAM, target: &Target) -> bool {
    let gesture = lparam as HGESTUREINFO;
    let mut info = GESTUREINFO {
        cbSize: size_of::<GESTUREINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `gesture` is the handle this WM_GESTURE carries.
    let mut at = unsafe {
        if GetGestureInfo(gesture, &mut info) == 0 || info.dwID != GID_PAN {
            return false;
        }
        CloseGestureInfoHandle(gesture);
        POINT {
            x: info.ptsLocation.x.into(),
            y: info.ptsLocation.y.into(),
        }
    };
    // SAFETY: plain coordinates of this window.
    unsafe { ScreenToClient(hwnd, &mut at) };
    let (slide, moved) = step(
        target.slide.get(),
        info.dwFlags,
        (at.x, at.y),
        target.sideways.get(),
    );
    target
        .slide
        .set((info.dwFlags & GF_END == 0).then_some(slide));
    if moved != (0, 0) {
        scroll(target.window, slide.start, moved);
    }
    true
}

/// Scrolls what is at `start` by `moved` device pixels. Later on the UI
/// thread: GPUI may be in the middle of an update of this window.
fn scroll(window: AnyWindowHandle, start: (i32, i32), moved: (i32, i32)) {
    crate::ui_thread::invoke(move |cx| {
        let _ = window.update(cx, |_, window, cx| {
            let scale = window.scale_factor();
            window.dispatch_event(
                PlatformInput::ScrollWheel(ScrollWheelEvent {
                    position: point(px(start.0 as f32 / scale), px(start.1 as f32 / scale)),
                    // positive moves the content right or down, with the finger
                    delta: ScrollDelta::Pixels(point(
                        px(moved.0 as f32 / scale),
                        px(moved.1 as f32 / scale),
                    )),
                    modifiers: Modifiers::default(),
                    touch_phase: TouchPhase::Moved,
                }),
                cx,
            );
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slide_scrolls_by_what_the_finger_moved() {
        let (slide, moved) = step(None, GF_BEGIN, (100, 500), false);
        assert_eq!(moved, (0, 0));
        let (slide, moved) = step(Some(slide), 0, (103, 460), false);
        assert_eq!(moved, (0, -40));
        let (slide, moved) = step(Some(slide), GF_END, (103, 470), false);
        assert_eq!(moved, (0, 10));
        // what was first touched keeps scrolling
        assert_eq!(slide.start, (100, 500));
    }

    #[test]
    fn a_new_slide_does_not_jump_from_the_last_one() {
        let (old, _) = step(None, GF_BEGIN, (0, 900), false);
        assert_eq!(step(Some(old), GF_BEGIN, (10, 100), false).1, (0, 0));
        // a beginning that was missed
        assert_eq!(step(None, 0, (10, 100), false).1, (0, 0));
    }

    #[test]
    fn a_slide_on_a_row_keeps_the_way_it_took() {
        let (row, _) = step(None, GF_BEGIN, (500, 300), true);
        // too short to tell, then counted
        let (row, moved) = step(Some(row), 0, (498, 301), true);
        assert_eq!(moved, (0, 0));
        let (row, moved) = step(Some(row), 0, (480, 305), true);
        assert_eq!(moved, (-20, 0));
        let (_, moved) = step(Some(row), 0, (478, 340), true);
        assert_eq!(moved, (-2, 0));
        // down from a row, the page follows
        let (down, _) = step(None, GF_BEGIN, (500, 300), true);
        assert_eq!(step(Some(down), 0, (505, 260), true).1, (0, -40));
    }
}
