//! Dev-OS fork: the shelves the library fills by itself: one per status
//! (play_status.rs) and a few made of what is known of the games. Each has
//! an id that stands where a collection's does (`status:todo`,
//! `auto:never`), so both modes filter by it as by a collection.

use crate::library::{LibraryGame, Presentation, is_recompilation, parse_iso_millis};
use crate::play_status::{self, PlayStatus};

const HOUR: f64 = 3_600_000.;
const DAY: i64 = 24 * 3_600_000;
/// Not launched for this long: asleep.
pub const ASLEEP_DAYS: i64 = 180;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shelf {
    Status(PlayStatus),
    /// Installed or not, never launched
    Never,
    /// Started, less than five hours on it
    Started,
    /// Installed, and made for a controller
    Pad,
    /// Three quarters of the achievements or more, not all
    Almost,
    /// Installed, not launched for six months
    Asleep,
}

impl Shelf {
    pub const ALL: [Shelf; 9] = [
        Shelf::Status(PlayStatus::Todo),
        Shelf::Status(PlayStatus::Playing),
        Shelf::Status(PlayStatus::Finished),
        Shelf::Status(PlayStatus::Abandoned),
        Shelf::Never,
        Shelf::Started,
        Shelf::Pad,
        Shelf::Almost,
        Shelf::Asleep,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Shelf::Status(PlayStatus::Todo) => "status:todo",
            Shelf::Status(PlayStatus::Playing) => "status:playing",
            Shelf::Status(PlayStatus::Finished) => "status:finished",
            Shelf::Status(PlayStatus::Abandoned) => "status:abandoned",
            Shelf::Never => "auto:never",
            Shelf::Started => "auto:started",
            Shelf::Pad => "auto:pad",
            Shelf::Almost => "auto:almost",
            Shelf::Asleep => "auto:asleep",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.id() == id)
    }

    /// `now`: the time in milliseconds.
    pub fn holds(self, game: &LibraryGame, now: i64) -> bool {
        let played = game.displayed_play_time();
        let last = game.str("lastTimePlayed").and_then(parse_iso_millis);
        match self {
            Shelf::Status(status) => play_status::of(game) == Some(status),
            Shelf::Never => played <= 0. && last.is_none(),
            Shelf::Started => {
                played > 0.
                    && played < 5. * HOUR
                    && !matches!(play_status::of(game), Some(s) if s != PlayStatus::Playing)
            }
            Shelf::Pad => {
                game.is_installed()
                    && (game.shop() == "launchbox"
                        || is_recompilation(game)
                        || game.str("controllerSupport") == Some("full"))
            }
            Shelf::Almost => {
                let all = game.number("achievementCount").unwrap_or(0.);
                let done = game.number("unlockedAchievementCount").unwrap_or(0.);
                all > 0. && done < all && done / all >= 0.75
            }
            Shelf::Asleep => {
                game.is_installed() && last.is_some_and(|last| now - last > ASLEEP_DAYS * DAY)
            }
        }
    }
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// The shelves that hold something, with how many games.
pub fn filled<'a>(games: impl Iterator<Item = &'a Presentation> + Clone) -> Vec<(Shelf, usize)> {
    let now = now();
    Shelf::ALL
        .into_iter()
        .map(|shelf| {
            let count = games.clone().filter(|g| shelf.holds(&g.game, now)).count();
            (shelf, count)
        })
        .filter(|(_, count)| *count > 0)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn game(value: Value) -> LibraryGame {
        LibraryGame(std::sync::Arc::new(value.as_object().unwrap().clone()))
    }

    #[test]
    fn each_shelf_holds_its_own_games() {
        let now = parse_iso_millis("2026-12-01T00:00:00.000Z").unwrap();
        let on = |value: Value| -> Vec<&'static str> {
            let game = game(value);
            Shelf::ALL
                .into_iter()
                .filter(|s| s.holds(&game, now))
                .map(Shelf::id)
                .collect()
        };
        assert_eq!(on(json!({ "shop": "steam" })), ["auto:never"]);
        assert_eq!(
            on(json!({
                "shop": "steam", "executablePath": "C:\\a.exe", "controllerSupport": "full",
                "playTimeInMilliseconds": 3_600_000, "lastTimePlayed": "2026-01-01T00:00:00.000Z",
            })),
            ["auto:started", "auto:pad", "auto:asleep"]
        );
        assert_eq!(
            on(json!({
                "shop": "steam", "playStatus": "finished", "playTimeInMilliseconds": 3_600_000,
                "lastTimePlayed": "2026-11-01T00:00:00.000Z",
                "achievementCount": 20, "unlockedAchievementCount": 15,
            })),
            ["status:finished", "auto:almost"]
        );
    }

    #[test]
    fn ids_come_back() {
        for shelf in Shelf::ALL {
            assert_eq!(Shelf::parse(shelf.id()), Some(shelf));
        }
        assert_eq!(Shelf::parse("a-collection"), None);
    }
}
