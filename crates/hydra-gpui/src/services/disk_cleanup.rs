//! Dev-OS fork: the disk cleanup: the installed games with the room they
//! take, the longest left alone first in line to go. A game is removed by
//! the ways the app already has (`Remove files`), or moved to another drive
//! with services/game_transfer.rs. Both modes draw it with cleanup_face.rs.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui::App;
use hydra_core::library::{LibraryGame, Presentation, is_recompilation, parse_iso_millis};
use hydra_downloads::transfer::Drive;
use serde_json::{Map, Value, json};

use crate::marelle::{french, say};

const DAY: i64 = 24 * 3_600_000;
/// The choices of "not launched for", in days.
pub const SINCE: [i64; 4] = [0, 90, 180, 365];

pub fn since_label(days: i64) -> &'static str {
    match days {
        0 => say("All games", "Tous les jeux"),
        90 => say("Untouched for 3 months", "Pas lancés depuis 3 mois"),
        180 => say("6 months", "6 mois"),
        _ => say("A year", "Un an"),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub folder: PathBuf,
    pub size: f64,
    /// Steam's own: Steam uninstalls it, and moves it
    pub steam: bool,
    pub movable: bool,
}

impl Place {
    /// "D:"
    pub fn drive(&self) -> String {
        drive_of(&self.folder)
    }
}

pub struct Row {
    pub group: Presentation,
    pub place: Place,
    /// Days since it was launched, or installed when it never was
    pub days: Option<i64>,
    pub never: bool,
}

impl Row {
    pub fn key(&self) -> String {
        key(&self.group.game)
    }

    /// "Pas lancé depuis 8 mois · D:"
    pub fn line(&self) -> String {
        let words = if self.never {
            say("Never launched", "Jamais lancé").to_string()
        } else {
            match self.days {
                None => String::new(),
                Some(days) if days < 1 => say("Played today", "Lancé aujourd’hui").into(),
                Some(days) => {
                    let (n, unit) = if days < 60 {
                        (
                            days,
                            if days > 1 {
                                say("days", "jours")
                            } else {
                                say("day", "jour")
                            },
                        )
                    } else if days < 730 {
                        (days / 30, say("months", "mois"))
                    } else {
                        (days / 365, say("years", "ans"))
                    };
                    if french() {
                        format!("Pas lancé depuis {n} {unit}")
                    } else {
                        format!("Not launched for {n} {unit}")
                    }
                }
            }
        };
        let drive = self.place.drive();
        match (words.is_empty(), drive.is_empty()) {
            (false, false) => format!("{words} · {drive}"),
            (false, true) => words,
            _ => drive,
        }
    }
}

thread_local! {
    /// Per game: its program, and where it stands.
    static PLACES: RefCell<HashMap<String, (String, Option<Place>)>> = RefCell::new(HashMap::new());
    static DRIVES: RefCell<Vec<Drive>> = const { RefCell::new(Vec::new()) };
    static LOOKING: Cell<bool> = const { Cell::new(false) };
}

fn key(game: &LibraryGame) -> String {
    hydra_db::keys::game(game.shop(), game.object_id())
}

pub fn drive_of(path: &Path) -> String {
    match path.components().next() {
        Some(std::path::Component::Prefix(prefix)) => prefix
            .as_os_str()
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_string(),
        _ => String::new(),
    }
}

/// Where a game stands, on a worker: its download's folder, Steam's
/// `common` folder, or the folder of its program.
fn locate(game: &LibraryGame, executable: &str) -> Option<(PathBuf, bool)> {
    if let Some(download) = game.download()
        && let Some(folder) = hydra_downloads::removal::folder_path(download)
        && folder.is_dir()
    {
        return Some((folder, false));
    }
    if let Some(folder) = steam_folder(Path::new(executable)) {
        return folder.is_dir().then_some((folder, true));
    }
    crate::game::option_actions::safe_local_game_folder(executable).map(|folder| (folder, false))
}

/// `…\steamapps\common\<game>`
fn steam_folder(executable: &Path) -> Option<PathBuf> {
    let mut parts = executable.components();
    let mut folder = PathBuf::new();
    while let Some(part) = parts.next() {
        folder.push(part);
        if part.as_os_str().eq_ignore_ascii_case("steamapps") {
            folder.push(parts.next()?);
            folder.push(parts.next()?);
            // the program itself follows
            return parts.next().is_some().then_some(folder);
        }
    }
    None
}

pub fn looking() -> bool {
    LOOKING.with(Cell::get)
}

pub fn drives() -> Vec<Drive> {
    DRIVES.with(|d| d.borrow().clone())
}

/// Looks again at the drives, and at the games not measured yet.
pub fn look(cx: &mut App) {
    if LOOKING.with(|l| l.replace(true)) {
        return;
    }
    let games: Vec<(LibraryGame, String)> = crate::app::library()
        .iter()
        .filter(|g| g.game.shop() != "launchbox")
        .filter_map(|g| {
            let executable = g.game.executable_path().filter(|p| !p.is_empty())?;
            Some((g.game.clone(), executable.to_string()))
        })
        .filter(|(game, executable)| {
            PLACES.with(|p| p.borrow().get(&key(game)).map(|(exe, _)| exe) != Some(executable))
        })
        .collect();
    let db = crate::app::db();
    let _ = cx;
    crate::ui_thread::spawn(
        "disk-cleanup",
        move || {
            let drives = hydra_downloads::transfer::available_drives();
            crate::ui_thread::invoke(move |cx| {
                DRIVES.with(|d| *d.borrow_mut() = drives);
                cx.refresh_windows();
            });
            for (game, executable) in games {
                let id = key(&game);
                let place = locate(&game, &executable).map(|(folder, steam)| {
                    let known = game.number("installedSizeInBytes").filter(|b| *b > 0.);
                    let size = known.unwrap_or_else(|| {
                        let size = hydra_downloads::extraction::directory_size(&folder);
                        let _ = hydra_core::library_actions::update_game_record(
                            &db,
                            &id,
                            |record: &mut Map<String, Value>| {
                                record.insert("installedSizeInBytes".into(), json!(size));
                            },
                        );
                        size as f64
                    });
                    Place {
                        // a port is known to RecompLauncher by its folder,
                        // and Epic's games to Legendary
                        movable: !steam && !is_recompilation(&game) && !by_epic(&game),
                        folder,
                        size,
                        steam,
                    }
                });
                crate::ui_thread::invoke(move |cx| {
                    PLACES.with(|p| p.borrow_mut().insert(id, (executable, place)));
                    cx.refresh_windows();
                });
            }
        },
        |_, cx| {
            LOOKING.with(|l| l.set(false));
            cx.refresh_windows();
        },
    );
}

fn by_epic(game: &LibraryGame) -> bool {
    game.shop() == "epic"
        || game
            .download()
            .and_then(|d| d.get("downloader"))
            .and_then(Value::as_i64)
            == Some(hydra_core::repacks::Downloader::Epic as i64)
}

/// The games left alone for `since` days, the largest first.
pub fn rows(since: i64) -> Vec<Row> {
    let now = hydra_core::smart_shelves::now();
    let mut rows: Vec<Row> = PLACES.with(|places| {
        let places = places.borrow();
        crate::app::library()
            .iter()
            .filter_map(|group| {
                let game = &group.game;
                let (executable, place) = places.get(&key(game))?;
                if game.executable_path() != Some(executable.as_str()) {
                    return None;
                }
                let place = place.clone()?;
                let at = |field| game.str(field).and_then(parse_iso_millis);
                let last = at("lastTimePlayed");
                let never = last.is_none() && game.displayed_play_time() <= 0.;
                let days = last
                    .or_else(|| at("executablePathUpdatedAt"))
                    .map(|at| (now - at).max(0) / DAY);
                (since == 0 || days.is_none_or(|days| days >= since)).then(|| Row {
                    group: Presentation::clone(group),
                    place,
                    days,
                    never,
                })
            })
            .collect()
    });
    rows.sort_by(|a, b| b.place.size.total_cmp(&a.place.size));
    rows
}

/// The drives a game can go to, the roomiest first.
pub fn destinations(place: &Place) -> Vec<Drive> {
    if !place.movable {
        return Vec::new();
    }
    let own = place.drive();
    let mut drives: Vec<Drive> = drives()
        .into_iter()
        .filter(|d| !d.root.starts_with(&own) && d.free as f64 > place.size * 1.02)
        .collect();
    drives.sort_by_key(|d| std::cmp::Reverse(d.free));
    drives
}

/// Moves a game to `root`'s "Hydra Games", as the game's options do.
pub fn move_to(
    game: &LibraryGame,
    root: &str,
    cx: &mut App,
    done: impl FnOnce(Result<(), hydra_downloads::transfer::Failure>, &mut App) + 'static,
) {
    let parent = Path::new(root).join("Hydra Games");
    super::game_transfer::start(
        game.shop(),
        game.object_id(),
        parent.to_string_lossy().into_owned(),
        cx,
        move |result, cx| {
            look(cx);
            done(result.map(|_| ()), cx);
        },
    );
}

#[cfg(all(test, windows))]
mod tests {
    use super::{drive_of, steam_folder};
    use std::path::{Path, PathBuf};

    #[test]
    fn steam_games_stand_in_common() {
        assert_eq!(
            steam_folder(Path::new(
                r"D:\SteamLibrary\steamapps\common\Portal\bin\a.exe"
            )),
            Some(PathBuf::from(r"D:\SteamLibrary\steamapps\common\Portal"))
        );
        assert_eq!(steam_folder(Path::new(r"D:\steamapps\common\a.exe")), None);
        assert_eq!(steam_folder(Path::new(r"D:\Games\Portal\a.exe")), None);
        assert_eq!(drive_of(Path::new(r"D:\Games")), "D:");
    }
}
