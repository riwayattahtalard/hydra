//! Dev-OS fork: "To finish" on both homes: the games being played, then the
//! ones to play, with how long the story still takes (HowLongToBeat). A
//! length is asked for once per game and kept in the database.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use gpui::App;
use hydra_core::library::Presentation;
use hydra_core::play_status::{self, PlayStatus};
use hydra_db::keys;
use serde_json::Value;

use crate::marelle::{self, say};

const HOUR: f64 = 3_600_000.;

/// The story's hours by game key; `None`: asked, or not known.
static STORIES: LazyLock<Mutex<HashMap<String, Option<f64>>>> = LazyLock::new(Default::default);

pub struct Unfinished {
    pub shop: String,
    pub object_id: String,
    pub title: String,
    pub cover: Option<String>,
    pub line: String,
}

impl Unfinished {
    pub fn path(&self) -> String {
        format!(
            "/game/{}/{}?title={}",
            self.shop,
            self.object_id,
            crate::nav::encode(&self.title)
        )
    }
}

fn key(group: &Presentation) -> String {
    keys::game(&group.catalogue_shop, &group.catalogue_object_id)
}

fn status(group: &Presentation) -> Option<PlayStatus> {
    play_status::of(&group.game).filter(|s| matches!(s, PlayStatus::Playing | PlayStatus::Todo))
}

/// Hours left, or `None` when the length isn't known.
fn left(story: Option<f64>, played_ms: f64) -> Option<f64> {
    story.map(|story| (story - played_ms / HOUR).max(0.))
}

fn line(status: PlayStatus, story: Option<f64>, played_ms: f64) -> String {
    let about = |hours: f64| {
        // under ten hours the half still says something
        let hours = if hours < 10. {
            (hours * 2.).round() / 2.
        } else {
            hours.round()
        };
        marelle::hours(hours * HOUR)
    };
    match (status, left(story, played_ms)) {
        (PlayStatus::Playing, Some(left)) if left >= 0.5 => {
            format!("{} {}", say("About", "Encore environ"), about(left)) + say(" left", "")
        }
        (PlayStatus::Playing, Some(_)) => {
            say("Story surely over", "Histoire sûrement finie").into()
        }
        (PlayStatus::Todo, Some(left)) => {
            format!("{} {}", say("About", "Environ"), about(left))
        }
        (PlayStatus::Playing, None) if played_ms >= 60_000. => {
            format!("{} {}", marelle::hours(played_ms), say("played", "jouées"))
        }
        (PlayStatus::Playing, None) => say("Playing", "En cours").into(),
        _ => say("To play", "À faire").into(),
    }
}

/// The games to finish, the closest to their end first, then those to
/// start, the shortest first.
pub fn list(groups: &[Presentation], most: usize) -> Vec<Unfinished> {
    let stories = STORIES.lock().unwrap_or_else(|e| e.into_inner());
    let mut found: Vec<(bool, f64, &Presentation, PlayStatus, Option<f64>)> = groups
        .iter()
        .filter_map(|group| {
            let status = status(group)?;
            let story = stories.get(&key(group)).copied().flatten();
            let left = left(story, group.game.displayed_play_time()).unwrap_or(f64::MAX);
            Some((status == PlayStatus::Todo, left, group, status, story))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    found
        .into_iter()
        .take(most)
        .map(|(_, _, group, status, story)| Unfinished {
            shop: group.catalogue_shop.clone(),
            object_id: group.catalogue_object_id.clone(),
            title: group.game.title().to_string(),
            cover: marelle::portrait_url(&group.game),
            line: line(status, story, group.game.displayed_play_time()),
        })
        .collect()
}

/// "60 Hours", "38½ h", "45 min" as hours.
fn parse_hours(duration: &str) -> Option<f64> {
    let mut words = duration.split_whitespace();
    let number = words.next()?;
    let minutes = words
        .next()
        .is_some_and(|w| w.to_lowercase().starts_with('m'));
    let half = number.ends_with('½');
    let whole = number.trim_end_matches('½');
    let value = if whole.is_empty() {
        0.
    } else {
        whole.replace(',', ".").parse::<f64>().ok()?
    } + if half { 0.5 } else { 0. };
    let hours = if minutes { value / 60. } else { value };
    (hours > 0.).then_some(hours)
}

fn story_of(db: &hydra_db::Db, shop: &str, object_id: &str) -> Option<f64> {
    let kept = format!("story:{shop}:{object_id}");
    if let Some(hours) = db.get_in::<f64>(keys::GAME_SHOP_CACHE, &kept) {
        return (hours > 0.).then_some(hours);
    }
    let listed = db
        .get_in::<Value>(keys::GAME_SHOP_CACHE, &format!("hltb:{shop}:{object_id}"))
        .and_then(|list| {
            list.as_array()?
                .first()?
                .get("duration")?
                .as_str()
                .and_then(parse_hours)
        });
    let hours = listed.or_else(|| {
        crate::game::hltb_search::by_title(shop, object_id, "h", "min")
            .first()
            .and_then(|main| parse_hours(&main.duration))
    });
    if let Some(hours) = hours {
        let _ = db.put_in(keys::GAME_SHOP_CACHE, &kept, &hours);
    }
    hours
}

/// The library was (re)loaded: asks for the lengths not known yet.
pub fn library_loaded(groups: &[Presentation], _cx: &mut App) {
    let wanted: Vec<(String, String, String)> = {
        let mut stories = STORIES.lock().unwrap_or_else(|e| e.into_inner());
        groups
            .iter()
            .filter(|g| status(g).is_some())
            .filter_map(|g| {
                let key = key(g);
                if stories.contains_key(&key) {
                    return None;
                }
                stories.insert(key.clone(), None);
                Some((key, g.catalogue_shop.clone(), g.catalogue_object_id.clone()))
            })
            .collect()
    };
    if wanted.is_empty() {
        return;
    }
    let db = crate::app::db();
    crate::ui_thread::spawn(
        "to-finish",
        move || {
            for (key, shop, object_id) in wanted {
                let hours = story_of(&db, &shop, &object_id);
                STORIES
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(key, hours);
            }
        },
        |(), cx| cx.refresh_windows(),
    );
}

#[cfg(test)]
mod tests {
    use super::parse_hours;

    #[test]
    fn lengths_are_read_in_hours() {
        assert_eq!(parse_hours("60 Hours"), Some(60.));
        assert_eq!(parse_hours("38½ h"), Some(38.5));
        assert_eq!(parse_hours("8.5 h"), Some(8.5));
        assert_eq!(parse_hours("45 min"), Some(0.75));
        assert_eq!(parse_hours("-- "), None);
        assert_eq!(parse_hours(""), None);
    }
}
