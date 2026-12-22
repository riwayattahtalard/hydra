//! Dev-OS fork: an always-on FPS counter drawn in the game through the
//! overlay hook (top-left corner), behind the `fpsCounterEnabled` setting.
//! It reads the game's present counter, the same one the overlay panel uses.

use std::time::{Duration, Instant};

use gpui::{Div, ParentElement, SharedString, Styled, div, px, rgb, rgba};
use hydra_launch::overlay::{SessionHandle, tick_ms};

use super::{route::presenting, telemetry::Telemetry};

pub const PREF: &str = "fpsCounterEnabled";
pub const WIDTH: f32 = 96.0;
pub const HEIGHT: f32 = 30.0;
const MARGIN: f32 = 12.0;
pub const REFRESH: Duration = Duration::from_millis(500);
/// After the hook stops drawing, wait this long before trying again.
pub const STALL_BACKOFF: Duration = Duration::from_secs(5);

pub fn enabled() -> bool {
    crate::services::prefs::get()
        .get(PREF)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
}

pub fn margin() -> f32 {
    MARGIN
}

#[derive(Default)]
pub struct Counter {
    telemetry: Telemetry,
    pub text: Option<SharedString>,
    pub last: Option<Instant>,
    pub retry_at: Option<Instant>,
}

impl Counter {
    pub fn refresh(&mut self, session: &SessionHandle) {
        let now = tick_ms();
        let slots = session.slots();
        let rate = slots
            .iter()
            .filter(|slot| presenting(slot, now))
            .min_by_key(|slot| now.wrapping_sub(slot.last_present_ms))
            .and_then(|slot| self.telemetry.sample(slot));
        self.text = Some(match rate {
            Some(rate) => format!("{rate:.0} FPS").into(),
            None => "-- FPS".into(),
        });
        self.last = Some(Instant::now());
    }

    pub fn due(&self, now: Instant) -> bool {
        self.last
            .is_none_or(|last| now.duration_since(last) >= REFRESH)
    }

    pub fn reset(&mut self) {
        *self = Self {
            retry_at: self.retry_at,
            ..Self::default()
        };
    }
}

pub fn render(text: SharedString) -> Div {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .bg(rgba(0x140c18d8))
        .border_1()
        .border_color(rgba(0xe8f15b66))
        .text_size(px(14.))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(rgb(0xe8f15b))
        .child(text)
}
