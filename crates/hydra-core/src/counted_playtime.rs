//! Dev-OS fork: play time is sent once. What is played without reaching the
//! account waits in the game's record, and goes up after the next session,
//! on top of the server's time. A game sent for the first time goes up with
//! its whole time, the waiting one included: it must not wait any longer,
//! or the next session would add it again.
//!
//! Up to 5.0.10 it did keep waiting. [`forget`] takes it out once per
//! database, for the games whose server already has all of it.

use hydra_db::{Batch, Db, keys};
use serde_json::{Value, json};

use crate::library::Obj;
use crate::library_actions::{merge_play_time, with_write_lock};

const WAITING: &str = "unsyncedDeltaPlayTimeInMilliseconds";
const TOTAL: &str = "playTimeInMilliseconds";

fn millis(game: &Obj, key: &str) -> f64 {
    game.get(key).and_then(Value::as_f64).unwrap_or(0.)
}

/// The server took the whole time of `sent`: what waited then is counted.
/// What was added to `game` since still waits.
pub fn settle(game: &mut Obj, sent: &Obj) {
    let counted = millis(sent, WAITING);
    if counted > 0. {
        let left = (millis(game, WAITING) - counted).max(0.);
        game.insert(WAITING.into(), json!(left));
    }
}

/// [`settle`] for the records a batch sent.
pub fn settle_sent(
    db: &Db,
    sent: &[(String, Obj)],
    current: &(dyn Fn() -> bool + Sync),
) -> Result<(), hydra_db::Error> {
    with_write_lock(|| {
        if !current() {
            return Ok(());
        }
        let mut batch = Batch::default();
        for (key, sent) in sent {
            if millis(sent, WAITING) > 0.
                && let Some(mut game) = db.get_in::<Obj>(keys::GAMES, key)
            {
                settle(&mut game, sent);
                batch.put_in(keys::GAMES, key, &game)?;
            }
        }
        db.write(batch)
    })
}

/// Whether this database still has to be looked at.
pub fn to_repair(db: &Db) -> bool {
    db.get::<bool>(keys::PLAYTIME_COUNTED_ONCE) != Some(true)
}

pub fn repaired(db: &Db) -> Result<(), hydra_db::Error> {
    db.put(keys::PLAYTIME_COUNTED_ONCE, &true)
}

/// Nothing waits for a game whose server has all of its time, to the second.
/// Time that never went up makes the local total the larger one.
pub fn forget(game: &mut Obj, remote: &Obj) {
    let (server, _, _) = merge_play_time(&Obj::new(), &Value::Object(remote.clone()));
    if millis(game, WAITING) > 0.
        && (server / 1000.).floor() >= (millis(game, TOTAL) / 1000.).floor()
    {
        game.insert(WAITING.into(), json!(0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(total: i64, waiting: i64) -> Obj {
        json!({ TOTAL: total, WAITING: waiting })
            .as_object()
            .unwrap()
            .clone()
    }

    #[test]
    fn what_went_up_no_longer_waits() {
        let sent = game(2_275_000, 2_037_000);
        let mut now = sent.clone();
        settle(&mut now, &sent);
        assert_eq!(millis(&now, WAITING), 0.);
        assert_eq!(millis(&now, TOTAL), 2_275_000.);
        // a session that ended while the request was out
        let mut now = game(2_285_000, 2_047_000);
        settle(&mut now, &sent);
        assert_eq!(millis(&now, WAITING), 10_000.);
    }

    #[test]
    fn only_time_the_server_has_is_forgotten() {
        let remote = |seconds: i64| {
            json!({ "playTimeInSeconds": seconds, "runtimeByPlatform": { "hydra": seconds } })
                .as_object()
                .unwrap()
                .clone()
        };
        let mut counted = game(5_655_236, 5_359_859);
        forget(&mut counted, &remote(5655));
        assert_eq!(millis(&counted, WAITING), 0.);
        // played offline: the server is behind
        let mut offline = game(5_655_236, 60_000);
        forget(&mut offline, &remote(5595));
        assert_eq!(millis(&offline, WAITING), 60_000.);
    }
}
