//! Dev-OS fork: holds a frame back for the session's limit, once shown.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use hydra_overlay_protocol::Pacer;

static PACER: Pacer = Pacer::new();
static START: OnceLock<Instant> = OnceLock::new();
/// Sleeping may overrun by this; the rest is spent waiting awake.
const SLACK: Duration = Duration::from_micros(1_200);

pub(crate) fn hold(fps: u32) {
    let start = *START.get_or_init(Instant::now);
    let now = Instant::now();
    let wait = PACER.wait(now.duration_since(start).as_micros() as u64 + 1, fps);
    if wait == 0 {
        return;
    }
    let wait = Duration::from_micros(wait);
    if wait > SLACK {
        std::thread::sleep(wait - SLACK);
    }
    while now.elapsed() < wait {
        std::hint::spin_loop();
    }
}
