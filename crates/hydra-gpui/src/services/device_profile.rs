//! Dev-OS fork: what a game changes on the machine while it runs: the power
//! of a ROG Ally, the screen's refresh rate, a limit of frames a second. It
//! stands in the game's record (`deviceProfile`, this PC only), is applied
//! at the launch, and undone when the game closes. What was changed is also
//! kept in a file, so a crash of the app doesn't leave the machine changed.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use gpui::App;
use hydra_core::library::{LibraryGame, Presentation};
use hydra_db::keys;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{ally_power, screen_rate};
use crate::marelle::say;

pub const FIELD: &str = "deviceProfile";
const FRAMES: [u32; 7] = [30, 40, 45, 60, 90, 120, 144];
/// A launch the watcher never sees as a game: undone after this.
const NEVER_SEEN: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watts: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hertz: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<u32>,
}

impl Profile {
    fn read(value: Option<&Value>) -> Self {
        value
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default()
    }

    pub fn of(game: &LibraryGame) -> Self {
        Self::read(game.get(FIELD))
    }

    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// What has to be undone, as the file keeps it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Changed {
    /// The power mode that was on
    mode: Option<u32>,
    screen: bool,
}

struct Active {
    key: String,
    changed: Changed,
    seen: bool,
    since: Instant,
}

static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);

fn file() -> Option<PathBuf> {
    hydra_db::paths::native_user_data().map(|dir| dir.join("device-profile.json"))
}

fn undo(changed: &Changed) {
    if let Some(mode) = changed.mode {
        ally_power::restore(mode);
    }
    if changed.screen {
        screen_rate::restore();
    }
    if let Some(file) = file() {
        let _ = std::fs::remove_file(file);
    }
}

fn active() -> std::sync::MutexGuard<'static, Option<Active>> {
    ACTIVE.lock().unwrap_or_else(|e| e.into_inner())
}

fn stored(key: &str) -> Profile {
    let game: Option<Map<String, Value>> = crate::app::db().get_in(keys::GAMES, key);
    Profile::read(game.as_ref().and_then(|g| g.get(FIELD)))
}

/// Applies `key`'s profile, undoing another game's first. On a worker.
fn apply(key: &str, seen: bool) {
    let profile = stored(key);
    let mut active = active();
    if let Some(now) = active.as_mut().filter(|a| a.key == key) {
        now.seen |= seen;
        return;
    }
    if profile.watts.is_none() && profile.hertz.is_none() {
        return;
    }
    if let Some(other) = active.take() {
        undo(&other.changed);
    }
    let changed = Changed {
        mode: profile.watts.and_then(ally_power::set),
        screen: profile.hertz.is_some_and(screen_rate::set),
    };
    if changed.mode.is_none() && !changed.screen {
        return;
    }
    if let Some(file) = file() {
        let _ = std::fs::write(file, json!(changed).to_string());
    }
    *active = Some(Active {
        key: key.to_string(),
        changed,
        seen,
        since: Instant::now(),
    });
}

/// At startup: what a crash left changed.
pub fn recover() {
    std::thread::spawn(|| {
        let Some(changed) = file()
            .and_then(|file| std::fs::read(file).ok())
            .and_then(|bytes| serde_json::from_slice::<Changed>(&bytes).ok())
        else {
            return;
        };
        log::info!("[device-profile] undoing what the last session left");
        // a game that runs applies its profile again
        let active = active();
        if active.is_none() {
            undo(&changed);
        }
    });
}

/// On the launch's worker, just before the game starts: the screen is ready
/// when the game asks for it.
pub fn before_launch(key: &str) {
    apply(key, false);
    if active().as_ref().is_some_and(|a| a.key == key && !a.seen) {
        std::thread::spawn(|| {
            std::thread::sleep(NEVER_SEEN);
            let mut active = active();
            if active
                .as_ref()
                .is_some_and(|a| !a.seen && a.since.elapsed() >= NEVER_SEEN)
                && let Some(gone) = active.take()
            {
                undo(&gone.changed);
            }
        });
    }
}

/// The games that run now: one that has just started, or closed.
pub fn on_running(ids: &HashSet<String>) {
    let ids = ids.clone();
    std::thread::spawn(move || {
        {
            let mut active = active();
            if let Some(now) = active.as_mut() {
                if ids.contains(&now.key) {
                    now.seen = true;
                    return;
                }
                if !now.seen && now.since.elapsed() < NEVER_SEEN {
                    return;
                }
                if let Some(gone) = active.take() {
                    undo(&gone.changed);
                }
            }
        }
        for id in &ids {
            apply(id, true);
        }
    });
}

/// The app quits: nothing would undo it later.
pub fn quit() {
    if let Some(now) = active().take() {
        undo(&now.changed);
    }
}

/// Gives each running game its frame limit (the overlay's sessions).
pub fn limit_sessions() {
    std::thread::spawn(|| {
        for session in hydra_launch::overlay::sessions() {
            session.set_fps_limit(stored(session.key()).fps.unwrap_or(0));
        }
    });
}

/// One thing to choose, as both modes show it.
pub struct Dial {
    pub id: &'static str,
    pub title: &'static str,
    pub note: &'static str,
    /// The value, and its words; `None` leaves the machine as it is.
    pub choices: Vec<(Option<u32>, String)>,
    pub now: Option<u32>,
}

/// Whether the overlay, which holds the frames back, is on for the game.
fn overlay_on(game: &LibraryGame) -> bool {
    hydra_launch::overlay::enabled_for(Some(&game.0))
}

pub fn dials(game: &LibraryGame) -> Vec<Dial> {
    let profile = Profile::of(game);
    let choices = |values: &[u32], now: Option<u32>, unit: &str, none: &str| {
        let mut all: Vec<u32> = values.to_vec();
        // a rate of another screen stays shown
        all.extend(now.filter(|n| !values.contains(n)));
        all.sort_unstable();
        std::iter::once((None, none.to_string()))
            .chain(all.into_iter().map(|n| (Some(n), format!("{n} {unit}"))))
            .collect::<Vec<_>>()
    };
    let untouched = say("Unchanged", "Inchangée");
    let mut dials = Vec::new();
    if ally_power::available() {
        dials.push(Dial {
            id: "watts",
            title: say("Power", "Puissance"),
            note: say(
                "Fewer watts, more battery. The fans follow.",
                "Moins de watts, plus d’autonomie. Les ventilateurs suivent.",
            ),
            choices: choices(&ally_power::WATTS, profile.watts, "W", untouched),
            now: profile.watts,
        });
    }
    let rates = screen_rate::rates();
    if rates.len() > 1 || profile.hertz.is_some() {
        dials.push(Dial {
            id: "hertz",
            title: say("Screen refresh rate", "Fréquence de l’écran"),
            note: say(
                "Of the main screen, at its current definition.",
                "Celle de l’écran principal, à sa définition actuelle.",
            ),
            choices: choices(&rates, profile.hertz, "Hz", untouched),
            now: profile.hertz,
        });
    }
    dials.push(Dial {
        id: "fps",
        title: say("Frame limit", "Limite d’images par seconde"),
        note: if overlay_on(game) {
            say(
                "Held by Marelle’s overlay in the game.",
                "Tenue par l’overlay de Marelle dans le jeu.",
            )
        } else {
            say(
                "Needs Marelle’s overlay: turn it on in the game’s properties.",
                "Demande l’overlay de Marelle : activez-le dans les propriétés du jeu.",
            )
        },
        choices: choices(
            &FRAMES,
            profile.fps,
            say("fps", "i/s"),
            say("None", "Aucune"),
        ),
        now: profile.fps,
    });
    dials
}

/// Sets one dial, on every copy of the game.
pub fn turn(group: &Presentation, dial: &str, value: Option<u32>, cx: &mut App) {
    let mut profile = Profile::of(&group.game);
    match dial {
        "watts" => profile.watts = value,
        "hertz" => profile.hertz = value,
        _ => profile.fps = value,
    }
    let members: Vec<String> = group
        .members
        .iter()
        .map(|m| keys::game(m.shop(), m.object_id()))
        .collect();
    let db = crate::app::db();
    let _ = cx;
    crate::ui_thread::spawn(
        "device-profile",
        move || {
            for key in members {
                let saved = hydra_core::library_actions::update_game_record(&db, &key, |game| {
                    if profile.is_empty() {
                        game.remove(FIELD);
                    } else {
                        game.insert(FIELD.into(), json!(profile));
                    }
                });
                if saved.is_err() {
                    log::error!("[device-profile] {key} could not be saved");
                }
            }
        },
        |(), cx| {
            limit_sessions();
            crate::shell::reload_library(cx);
            if crate::big_picture::root().is_some() {
                crate::big_picture::library::reload(cx);
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::Profile;
    use serde_json::json;

    #[test]
    fn a_profile_reads_what_it_wrote() {
        let profile = Profile {
            watts: Some(13),
            hertz: None,
            fps: Some(40),
        };
        assert_eq!(json!(profile), json!({ "watts": 13, "fps": 40 }));
        assert_eq!(Profile::read(Some(&json!(profile))), profile);
        assert!(Profile::read(Some(&json!("x"))).is_empty());
    }
}
