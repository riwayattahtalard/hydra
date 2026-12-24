//! Dev-OS fork: a finger sliding up or down the screen scrolls what is under
//! it, and the page keeps going a moment when it lets go (Windows: a
//! handheld's or a laptop's touch screen). Windows tells the gesture from a
//! tap, which stays a click, and works out the momentum: GPUI leaves its
//! WM_GESTURE messages unread, so they are read here.
//!
//! The moves become the pixel wheel events a touchpad sends, at the point
//! first touched, so every scroller follows without its own code (as
//! `autoscroll.rs` does). A finger sliding sideways is left alone.

use std::cell::Cell;

use gpui::{
    AnyWindowHandle, Modifiers, PlatformInput, ScrollDelta, ScrollWheelEvent, TouchPhase, Window,
    point, px,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::UI::Input::Touch::{
    CloseGestureInfoHandle, GESTURECONFIG, GESTUREINFO, GID_PAN, GetGestureInfo, HGESTUREINFO,
    SetGestureConfig,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{WM_GESTURE, WM_NCDESTROY};

const SUBCLASS: usize = 0x4d54_5343;

// winuser.h's GC_* and GF_*, which windows-sys leaves out
const GC_PAN: u32 = 0x01;
const GC_PAN_WITH_SINGLE_FINGER_VERTICALLY: u32 = 0x02;
const GC_PAN_WITH_SINGLE_FINGER_HORIZONTALLY: u32 = 0x04;
const GC_PAN_WITH_INERTIA: u32 = 0x10;
const GF_BEGIN: u32 = 0x01;
const GF_END: u32 = 0x04;

/// One slide of the finger: where it started and where it was last, in the
/// window's device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Slide {
    start: (i32, i32),
    last_y: i32,
}

/// The slide after this message, and how far the finger moved down.
fn step(slide: Option<Slide>, flags: u32, (x, y): (i32, i32)) -> (Slide, i32) {
    match slide {
        Some(slide) if flags & GF_BEGIN == 0 => (Slide { last_y: y, ..slide }, y - slide.last_y),
        _ => (
            Slide {
                start: (x, y),
                last_y: y,
            },
            0,
        ),
    }
}

struct Target {
    window: AnyWindowHandle,
    slide: Cell<Option<Slide>>,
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
    }));
    // SAFETY: this window's own thread; `target` lives until WM_NCDESTROY.
    unsafe {
        if SetWindowSubclass(hwnd, Some(gestures), SUBCLASS, target as usize) == 0 {
            drop(Box::from_raw(target));
            log::warn!("Touch scrolling: could not follow the window's gestures");
            return;
        }
        let config = GESTURECONFIG {
            dwID: GID_PAN,
            dwWant: GC_PAN | GC_PAN_WITH_SINGLE_FINGER_VERTICALLY | GC_PAN_WITH_INERTIA,
            // sideways stays a drag of the mouse (sliders, covers to move)
            dwBlock: GC_PAN_WITH_SINGLE_FINGER_HORIZONTALLY,
        };
        SetGestureConfig(hwnd, 0, 1, &config, size_of::<GESTURECONFIG>() as u32);
    }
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
    let (slide, moved) = step(target.slide.get(), info.dwFlags, (at.x, at.y));
    target
        .slide
        .set((info.dwFlags & GF_END == 0).then_some(slide));
    if moved != 0 {
        scroll(target.window, slide.start, moved);
    }
    true
}

/// Scrolls what is at `start` by `moved` device pixels. Later on the UI
/// thread: GPUI may be in the middle of an update of this window.
fn scroll(window: AnyWindowHandle, start: (i32, i32), moved: i32) {
    crate::ui_thread::invoke(move |cx| {
        let _ = window.update(cx, |_, window, cx| {
            let scale = window.scale_factor();
            window.dispatch_event(
                PlatformInput::ScrollWheel(ScrollWheelEvent {
                    position: point(px(start.0 as f32 / scale), px(start.1 as f32 / scale)),
                    // positive y moves the content down, with the finger
                    delta: ScrollDelta::Pixels(point(px(0.), px(moved as f32 / scale))),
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
        let (slide, moved) = step(None, GF_BEGIN, (100, 500));
        assert_eq!(moved, 0);
        let (slide, moved) = step(Some(slide), 0, (103, 460));
        assert_eq!(moved, -40);
        let (slide, moved) = step(Some(slide), GF_END, (103, 470));
        assert_eq!(moved, 10);
        // what was first touched keeps scrolling
        assert_eq!(slide.start, (100, 500));
    }

    #[test]
    fn a_new_slide_does_not_jump_from_the_last_one() {
        let (old, _) = step(None, GF_BEGIN, (0, 900));
        assert_eq!(step(Some(old), GF_BEGIN, (10, 100)).1, 0);
        // a beginning that was missed
        assert_eq!(step(None, 0, (10, 100)).1, 0);
    }
}
