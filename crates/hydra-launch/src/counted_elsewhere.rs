//! Dev-OS fork: the time of a session that Steam or Epic counts itself.
//! The game's total comes from that account, so the watcher adds nothing to
//! it; our server still needs to know how long was played that day, for the
//! « Bilan », the streak and the boards of a period. It is sent apart from
//! Hydra's playtime, to our own servers only.

use std::time::Duration;

use serde_json::{Map, Value, json};

/// What couldn't be sent yet, in the game's record.
const WAITING: &str = "unsyncedAccountPlayTimeInMilliseconds";
/// Its name in `PUT /profile/games/{shop}/{id}` (server/src/routes/library.ts).
const FIELD: &str = "accountPlayTimeDeltaInSeconds";

/// The time to send: what waits in the record, and `since_sync` when Hydra
/// doesn't count this session.
pub fn to_send(game: &Map<String, Value>, hydra_counts: bool, since_sync: Duration) -> f64 {
    if hydra_core::own_server::saved().is_none() {
        return 0.0;
    }
    total(game, hydra_counts, since_sync)
}

fn total(game: &Map<String, Value>, hydra_counts: bool, since_sync: Duration) -> f64 {
    let waiting = game.get(WAITING).and_then(Value::as_f64).unwrap_or(0.0);
    let session = if hydra_counts {
        0.0
    } else {
        since_sync.as_millis() as f64
    };
    waiting + session
}

/// Adds the time to the request, when there is some.
pub fn fill(body: &mut Value, millis: f64) {
    if millis >= 1000.0 {
        body[FIELD] = json!((millis / 1000.0).trunc() as i64);
    }
}

/// After the request: a time that wasn't sent waits for the next one.
pub fn settle(game: &mut Map<String, Value>, sent: bool, millis: f64) {
    if sent || millis <= 0.0 {
        game.remove(WAITING);
    } else {
        game.insert(WAITING.into(), json!(millis));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_session_hydra_does_not_count_is_added() {
        let game = Map::new();
        let session = Duration::from_secs(893);
        assert_eq!(total(&game, true, session), 0.0);
        assert_eq!(total(&game, false, session), 893_000.0);
    }

    #[test]
    fn a_time_not_sent_goes_with_the_next_one() {
        let mut game = Map::new();
        settle(&mut game, false, 60_000.0);
        assert_eq!(total(&game, true, Duration::ZERO), 60_000.0);
        assert_eq!(total(&game, false, Duration::from_secs(30)), 90_000.0);
        settle(&mut game, true, 90_000.0);
        assert!(game.is_empty());
    }

    #[test]
    fn hydra_playtime_is_left_as_it_is() {
        let mut body = json!({ "playTimeDeltaInSeconds": 0 });
        fill(&mut body, 999.0);
        assert_eq!(body, json!({ "playTimeDeltaInSeconds": 0 }));
        fill(&mut body, 893_400.0);
        assert_eq!(body[FIELD], 893);
        assert_eq!(body["playTimeDeltaInSeconds"], 0);
    }
}
