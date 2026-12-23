//! Dev-OS fork: where the player is with a game: to play, playing, finished
//! or given up. Kept in the game's record (`playStatus`, `playStatusAt`) and
//! on the own server; the latest choice wins between computers, and one made
//! offline goes up with the next sync (`playStatusPending`).

use hydra_db::{Db, keys};
use serde_json::{Value, json};

use crate::api::{HydraApi, Options};
use crate::library::{LibraryGame, Obj, parse_iso_millis};
use crate::library_actions::{ActionError, game_key, now_iso, update_game_record};

const STATUS: &str = "playStatus";
const AT: &str = "playStatusAt";
const PENDING: &str = "playStatusPending";
/// A status taken back (nothing at all means the player never chose).
const NONE: &str = "none";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlayStatus {
    Todo,
    Playing,
    Finished,
    Abandoned,
}

impl PlayStatus {
    pub const ALL: [PlayStatus; 4] = [
        PlayStatus::Todo,
        PlayStatus::Playing,
        PlayStatus::Finished,
        PlayStatus::Abandoned,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            PlayStatus::Todo => "todo",
            PlayStatus::Playing => "playing",
            PlayStatus::Finished => "finished",
            PlayStatus::Abandoned => "abandoned",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == value)
    }
}

fn text<'a>(game: &'a Obj, key: &str) -> Option<&'a str> {
    game.get(key).and_then(Value::as_str)
}

fn millis(game: &Obj, key: &str) -> i64 {
    text(game, key).and_then(parse_iso_millis).unwrap_or(0)
}

/// The game's status. One set "to play" and launched since is being played.
pub fn of(game: &LibraryGame) -> Option<PlayStatus> {
    of_record(&game.0)
}

fn of_record(game: &Obj) -> Option<PlayStatus> {
    let status = PlayStatus::parse(text(game, STATUS)?)?;
    if status == PlayStatus::Todo && millis(game, "lastTimePlayed") > millis(game, AT) {
        return Some(PlayStatus::Playing);
    }
    Some(status)
}

/// Keeps a game's status (`None`: takes it back). [`tell`] sends it.
pub fn choose(
    db: &Db,
    shop: &str,
    object_id: &str,
    status: Option<PlayStatus>,
) -> Result<(), ActionError> {
    let at = now_iso();
    let word = status.map_or(NONE, PlayStatus::as_str);
    update_game_record(db, &game_key(shop, object_id), |game| {
        game.insert(STATUS.into(), json!(word));
        game.insert(AT.into(), json!(at));
        // custom games stay on this computer
        if shop != "custom" {
            game.insert(PENDING.into(), json!(true));
        }
    })?;
    Ok(())
}

/// Sends a game's status to the server, if it still has to go.
pub fn tell(db: &Db, api: &HydraApi, shop: &str, object_id: &str) {
    let key = game_key(shop, object_id);
    if let Some(game) = db.get_in::<Obj>(keys::GAMES, &key)
        && game.get(PENDING) == Some(&json!(true))
        && api.is_logged_in()
    {
        send(db, api, &key, &game);
    }
}

fn send(db: &Db, api: &HydraApi, key: &str, game: &Obj) {
    let (Some(shop), Some(object_id), Some(status), Some(at)) = (
        text(game, "shop"),
        text(game, "objectId"),
        text(game, STATUS),
        text(game, AT),
    ) else {
        return;
    };
    let sent = api.put(
        &format!("/profile/games/{shop}/{object_id}/status"),
        &json!({ "status": status, "at": at }),
        Options {
            needs_auth: true,
            timeout: Some(crate::game_requests::TIMEOUT),
        },
    );
    match sent {
        Ok(_) => {
            let _ = update_game_record(db, key, |now| {
                // chosen again meanwhile: that choice still has to go
                if text(now, AT) == Some(at) {
                    now.remove(PENDING);
                }
            });
        }
        Err(error) => log::info!("[status] {key} waits for the next sync: {error}"),
    }
}

/// Sends the choices made while the server was away. Before a merge.
pub fn send_pending(db: &Db, api: &HydraApi) {
    if !api.is_logged_in() || crate::test_mode::skip("game statuses (PUT /profile/games/…/status)")
    {
        return;
    }
    let games: Vec<(String, Obj)> = db.entries(keys::GAMES).unwrap_or_default();
    for (key, game) in games
        .iter()
        // one the server doesn't have yet goes up with its first upload
        .filter(|(_, game)| game.get(PENDING) == Some(&json!(true)))
        .filter(|(_, game)| text(game, "remoteId").is_some())
    {
        send(db, api, key, game);
    }
}

/// The later choice of the two in `game`, the merged record.
pub fn merge(game: &mut Obj, local: &Obj, remote: &Obj) {
    let from = if text(remote, STATUS).is_some()
        && (text(local, STATUS).is_none() || millis(remote, AT) > millis(local, AT))
    {
        game.remove(PENDING);
        remote
    } else {
        local
    };
    for key in [STATUS, AT] {
        match from.get(key) {
            Some(value) => game.insert(key.into(), value.clone()),
            None => game.remove(key),
        };
    }
}

/// The status in an upload of the game.
pub fn upload(item: &mut Obj, game: &Obj) {
    for key in [STATUS, AT] {
        if let Some(value) = game.get(key).filter(|v| !v.is_null()) {
            item.insert(key.into(), value.clone());
        }
    }
}

/// A grouped row's status: its copies' latest choice.
pub fn group(row: &mut LibraryGame, members: &[LibraryGame]) {
    let Some(latest) = members
        .iter()
        .filter(|m| m.get(STATUS).is_some())
        .max_by_key(|m| millis(&m.0, AT))
    else {
        return;
    };
    for key in [STATUS, AT] {
        row.set(key, latest.get(key).cloned().unwrap_or(Value::Null));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(value: Value) -> Obj {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn a_game_to_play_that_was_launched_is_being_played() {
        let mut game = obj(json!({
            "playStatus": "todo", "playStatusAt": "2026-01-02T00:00:00.000Z",
            "lastTimePlayed": "2026-01-01T00:00:00.000Z",
        }));
        assert_eq!(of_record(&game), Some(PlayStatus::Todo));
        game.insert("lastTimePlayed".into(), json!("2026-01-03T00:00:00.000Z"));
        assert_eq!(of_record(&game), Some(PlayStatus::Playing));
        game.insert("playStatus".into(), json!("none"));
        assert_eq!(of_record(&game), None);
    }

    #[test]
    fn the_later_choice_wins() {
        let local = obj(json!({
            "playStatus": "finished", "playStatusAt": "2026-02-01T00:00:00.000Z",
            "playStatusPending": true,
        }));
        let older = obj(json!({
            "playStatus": "todo", "playStatusAt": "2026-01-01T00:00:00.000Z",
        }));
        let mut game = local.clone();
        merge(&mut game, &local, &older);
        assert_eq!(game, local);
        // a server that knows nothing of statuses
        merge(&mut game, &local, &Obj::new());
        assert_eq!(game, local);
        let newer = obj(json!({
            "playStatus": "none", "playStatusAt": "2026-03-01T00:00:00.000Z",
        }));
        merge(&mut game, &local, &newer);
        assert_eq!(game, newer);
    }
}
