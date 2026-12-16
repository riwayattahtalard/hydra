//! Dev-OS fork.
//! ROG Ally back buttons (M1/M2). They do not reach XInput: the Ally reports
//! them on its ASUS vendor HID collection (usage page 0xFF31, usage 0x76) as
//! report `5A A5` on press and `5A 00` on release. Armoury Crate's default
//! mapping sends the same code for M1 and M2, so they are one trigger.

pub const USAGE_PAGE: u16 = 0xFF31;
pub const USAGE: u16 = 0x76;
const REPORT_ID: u8 = 0x5A;
const PRESSED: u8 = 0xA5;
const RELEASED: u8 = 0x00;

/// `Some(true)` when the report is a back-button press, `Some(false)` on
/// release, `None` for any other report on that collection.
pub fn report_state(report: &[u8]) -> Option<bool> {
    match report {
        [REPORT_ID, PRESSED, ..] => Some(true),
        [REPORT_ID, RELEASED, ..] => Some(false),
        _ => None,
    }
}

/// How long the button must be held to count as a long press.
pub const LONG_PRESS: std::time::Duration = std::time::Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    M1,
    M2,
}

impl Button {
    pub fn trigger(self, long: bool) -> super::binding::TriggerSource {
        use super::binding::TriggerSource::*;
        match (self, long) {
            (Button::M1, false) => BackButtonM1Short,
            (Button::M1, true) => BackButtonM1Long,
            (Button::M2, false) => BackButtonM2Short,
            (Button::M2, true) => BackButtonM2Long,
        }
    }
}

/// Which keyboard key (Windows scan code) each button was remapped to in
/// Armoury Crate. `None` means the button still sends the ASUS report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyMap {
    pub m1: Option<u16>,
    pub m2: Option<u16>,
}

impl KeyMap {
    pub fn has_keys(self) -> bool {
        self.m1.is_some() || self.m2.is_some()
    }

    pub fn button_for_key(self, scan_code: u16) -> Option<Button> {
        if self.m1 == Some(scan_code) {
            Some(Button::M1)
        } else if self.m2 == Some(scan_code) {
            Some(Button::M2)
        } else {
            None
        }
    }

    /// The button that still sends the ASUS report. Both buttons send the
    /// same report, so when neither is remapped presses count as M1.
    pub fn button_for_report(self) -> Option<Button> {
        if self.m1.is_none() {
            Some(Button::M1)
        } else if self.m2.is_none() {
            Some(Button::M2)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressEvent {
    /// The button went down: arm a timer for `LONG_PRESS`.
    Pressed,
    /// Released before `LONG_PRESS`.
    Short,
    /// Held for `LONG_PRESS`; fires while still held, once per press.
    Long,
}

/// Turns raw reports (and long-press timer ticks) into one short or one
/// long press per physical press. Repeated press reports never re-fire.
#[derive(Default)]
pub struct PressMatcher {
    held_since: Option<std::time::Instant>,
    long_fired: bool,
}

impl PressMatcher {
    pub fn on_report(&mut self, report: &[u8], now: std::time::Instant) -> Option<PressEvent> {
        self.on_state(report_state(report)?, now)
    }

    /// Feeds one down (`true`, key repeats included) or up (`false`) state.
    pub fn on_state(&mut self, pressed: bool, now: std::time::Instant) -> Option<PressEvent> {
        match pressed {
            true if self.held_since.is_none() => {
                self.held_since = Some(now);
                self.long_fired = false;
                Some(PressEvent::Pressed)
            }
            true => self.on_tick(now),
            false => {
                let held_since = self.held_since.take()?;
                if self.long_fired {
                    return None;
                }
                Some(if now.duration_since(held_since) >= LONG_PRESS {
                    PressEvent::Long
                } else {
                    PressEvent::Short
                })
            }
        }
    }

    pub fn on_tick(&mut self, now: std::time::Instant) -> Option<PressEvent> {
        let held_since = self.held_since?;
        if self.long_fired || now.duration_since(held_since) < LONG_PRESS {
            return None;
        }
        self.long_fired = true;
        Some(PressEvent::Long)
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn ally_back_buttons_short_and_long_presses() {
        use super::{PressEvent, PressMatcher, LONG_PRESS};
        use std::time::{Duration, Instant};
        let press = [0x5A, 0xA5, 0, 0, 0, 0];
        let release = [0x5A, 0x00, 0, 0, 0, 0];
        let t0 = Instant::now();
        let ms = |value: u64| t0 + Duration::from_millis(value);

        let mut matcher = PressMatcher::default();
        assert_eq!(matcher.on_report(&press, t0), Some(PressEvent::Pressed));
        assert_eq!(matcher.on_report(&press, ms(100)), None);
        assert_eq!(matcher.on_tick(ms(200)), None);
        assert_eq!(
            matcher.on_report(&release, ms(250)),
            Some(PressEvent::Short)
        );
        assert_eq!(matcher.on_report(&release, ms(260)), None);

        assert_eq!(
            matcher.on_report(&press, ms(1000)),
            Some(PressEvent::Pressed)
        );
        assert_eq!(
            matcher.on_tick(ms(1000) + LONG_PRESS),
            Some(PressEvent::Long)
        );
        assert_eq!(matcher.on_tick(ms(2000)), None);
        assert_eq!(matcher.on_report(&press, ms(2100)), None);
        assert_eq!(matcher.on_report(&release, ms(2200)), None);

        // A missed timer still yields a long press on release.
        assert_eq!(
            matcher.on_report(&press, ms(3000)),
            Some(PressEvent::Pressed)
        );
        assert_eq!(
            matcher.on_report(&release, ms(3600)),
            Some(PressEvent::Long)
        );

        assert_eq!(matcher.on_report(&[0x5A, 0xA6, 0, 0], ms(4000)), None);
        assert_eq!(matcher.on_report(&[0x01, 0xA5], ms(4000)), None);
        assert_eq!(super::report_state(&[0x5A]), None);
    }

    #[test]
    fn ally_back_buttons_key_map_routes_presses() {
        use super::{Button, KeyMap};
        let none = KeyMap::default();
        assert!(!none.has_keys());
        assert_eq!(none.button_for_report(), Some(Button::M1));
        assert_eq!(none.button_for_key(0x27), None);

        let m1_key = KeyMap {
            m1: Some(0x27),
            m2: None,
        };
        assert_eq!(m1_key.button_for_key(0x27), Some(Button::M1));
        assert_eq!(m1_key.button_for_report(), Some(Button::M2));

        let both = KeyMap {
            m1: Some(0x58),
            m2: Some(0x57),
        };
        assert_eq!(both.button_for_key(0x57), Some(Button::M2));
        assert_eq!(both.button_for_report(), None);
        assert_eq!(Button::M2.trigger(true).as_str(), "back-button-m2-long");
    }
}
