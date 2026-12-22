//! Dev-OS fork: the 4.x universal "quit the game" shortcut, View+Menu on an
//! Xbox pad (XInput) or Ctrl+Shift+Q, read in the background so it works
//! while a game has the focus. Held for two polls (200ms) it fires once,
//! then waits for a release.

use std::time::Duration;

const POLL: Duration = Duration::from_millis(100);
const HOLD_POLLS: u32 = 2;

/// What is pressed, for the combo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pressed {
    pub pad_combo: bool,
    pub keys_combo: bool,
}

/// Counts held polls; true once per hold.
#[derive(Debug, Default)]
pub struct Hold {
    polls: u32,
    fired: bool,
}

impl Hold {
    pub fn update(&mut self, pressed: Pressed) -> bool {
        if !(pressed.pad_combo || pressed.keys_combo) {
            self.polls = 0;
            self.fired = false;
            return false;
        }
        self.polls += 1;
        if !self.fired && self.polls >= HOLD_POLLS {
            self.fired = true;
            return true;
        }
        false
    }
}

#[cfg(target_os = "windows")]
fn read() -> Pressed {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_SHIFT};
    use windows_sys::Win32::UI::Input::XboxController::{
        XInputGetState, XINPUT_GAMEPAD_BACK, XINPUT_GAMEPAD_START, XINPUT_STATE,
    };
    let both = (XINPUT_GAMEPAD_BACK | XINPUT_GAMEPAD_START) as u16;
    let pad_combo = (0..4).any(|user| {
        let mut state: XINPUT_STATE = unsafe { std::mem::zeroed() };
        // SAFETY: XInputGetState writes one XINPUT_STATE.
        let read = unsafe { XInputGetState(user, &mut state) };
        read == 0 && state.Gamepad.wButtons & both == both
    });
    // SAFETY: GetAsyncKeyState only reads the key state.
    let down = |vk: u16| unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000 != 0;
    let keys_combo = down(VK_CONTROL) && down(VK_SHIFT) && down(b'Q' as u16);
    Pressed {
        pad_combo,
        keys_combo,
    }
}

#[cfg(not(target_os = "windows"))]
fn read() -> Pressed {
    Pressed::default()
}

/// Polls on its own thread; `on_combo` runs on it when the combo fires.
pub fn start(on_combo: impl Fn() + Send + 'static) {
    if !cfg!(target_os = "windows") {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("quit-combo".into())
        .spawn(move || {
            let mut hold = Hold::default();
            loop {
                if hold.update(read()) {
                    on_combo();
                }
                std::thread::sleep(POLL);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fires_once_per_hold() {
        let on = Pressed {
            pad_combo: true,
            keys_combo: false,
        };
        let mut hold = Hold::default();
        assert!(!hold.update(on));
        assert!(hold.update(on));
        assert!(!hold.update(on));
        assert!(!hold.update(Pressed::default()));
        assert!(!hold.update(on));
        assert!(hold.update(on));
    }
}
