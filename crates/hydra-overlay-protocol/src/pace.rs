//! Dev-OS fork: the frame limit of a session: how long a frame waits after
//! it was shown, so the next ones come at an even pace.

use core::sync::atomic::{AtomicU64, Ordering};

const SECOND_US: u64 = 1_000_000;

/// When the next frame is due, in the caller's microseconds.
pub struct Pacer(AtomicU64);

impl Pacer {
    pub const fn new() -> Self {
        Self(AtomicU64::new(0))
    }

    /// The microseconds to wait at `now` for `fps` frames a second (0: no
    /// limit). A game slower than the limit never waits, nor catches up.
    pub fn wait(&self, now: u64, fps: u32) -> u64 {
        if fps == 0 {
            self.0.store(0, Ordering::Relaxed);
            return 0;
        }
        let step = SECOND_US / u64::from(fps);
        let due = self.0.load(Ordering::Relaxed);
        if due == 0 || now >= due + step || due > now + 2 * step {
            self.0.store(now + step, Ordering::Relaxed);
            return 0;
        }
        self.0.store(due + step, Ordering::Relaxed);
        due.saturating_sub(now)
    }
}

impl Default for Pacer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::Pacer;

    /// Frames that each take `cost` µs: how many are shown in a second.
    fn frames(cost: u64, fps: u32) -> u32 {
        let (pacer, mut now, mut shown) = (Pacer::new(), 5_000, 0);
        while now < 1_005_000 {
            now += cost;
            now += pacer.wait(now, fps);
            shown += 1;
        }
        shown
    }

    #[test]
    fn the_limit_holds_and_slow_games_never_wait() {
        assert!((40..=41).contains(&frames(4_000, 40)));
        assert!((60..=61).contains(&frames(10_000, 60)));
        // 25 fps under a limit of 60
        assert_eq!(frames(40_000, 60), 25);
        assert_eq!(frames(10_000, 0), 100);
    }
}
