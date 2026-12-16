//! Dev-OS fork: HowLongToBeat by title, for the games Hydra's API has no
//! times for (recompilations, LaunchBox). Only the game's title is sent.

use std::{collections::HashMap, sync::Mutex};

use hydra_db::keys;
use serde_json::{Value, json};

use super::data::Hltb;

const SITE: &str = "https://howlongtobeat.com";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";

static CACHE: Mutex<Option<HashMap<String, Vec<(String, u64)>>>> = Mutex::new(None);

/// The game's title in the library or its shop assets.
pub fn title_of(shop: &str, object_id: &str) -> Option<String> {
    let db = crate::app::db();
    let key = keys::game(shop, object_id);
    [keys::GAMES, keys::GAME_SHOP_ASSETS]
        .iter()
        .find_map(|level| {
            db.get_in::<Value>(level, &key)?
                .get("title")?
                .as_str()
                .map(str::to_string)
        })
        .filter(|t| !t.trim().is_empty())
}

fn clean(title: &str) -> String {
    // drop the port's suffixes: "Zelda 64: Recompiled" -> "Zelda 64"
    let lower = title.to_lowercase();
    let mut t = title.to_string();
    for suffix in [" recompiled", " recomp", " pc port", " (pc port)"] {
        if let Some(i) = lower.find(suffix) {
            t.truncate(i);
        }
    }
    t.trim().trim_end_matches([':', '-']).trim().to_string()
}

fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn search(title: &str) -> Option<Vec<(String, u64)>> {
    let client = crate::emulation_saves::http();
    let token = client
        .get(format!("{SITE}/api/search/site/init?t=1"))
        .header("User-Agent", UA)
        .header("Referer", format!("{SITE}/"))
        .send()
        .ok()?
        .json::<Value>()
        .ok()?
        .get("token")?
        .as_str()?
        .to_string();
    let terms: Vec<&str> = title.split_whitespace().collect();
    let body = json!({
        "searchType": "games", "searchTerms": terms, "searchPage": 1, "size": 10,
        "searchOptions": {
            "games": {"userId": 0, "platform": "", "sortCategory": "popular",
                "rangeCategory": "main", "rangeTime": {"min": null, "max": null},
                "gameplay": {"perspective": "", "flow": "", "genre": "", "difficulty": ""},
                "rangeYear": {"min": "", "max": ""}, "modifier": ""},
            "users": {"sortCategory": "postcount"}, "lists": {"sortCategory": "follows"},
            "filter": "", "sort": 0, "randomizer": 0
        },
        "useCache": true
    });
    let result = client
        .post(format!("{SITE}/api/search/site"))
        .header("User-Agent", UA)
        .header("Referer", format!("{SITE}/"))
        .header("Origin", SITE)
        .header("x-auth-token", token)
        .json(&body)
        .send()
        .ok()?
        .json::<Value>()
        .ok()?;
    let data = result.get("data")?.as_array()?;
    let wanted = normalize(title);
    // the exact title first, else the most popular result
    let game = data
        .iter()
        .find(|g| g.get("game_name").and_then(Value::as_str).map(normalize) == Some(wanted.clone()))
        .or_else(|| data.first())?;
    let secs = |k: &str| game.get(k).and_then(Value::as_u64).unwrap_or(0);
    Some(
        [
            ("Main Story", "comp_main"),
            ("Main + Sides", "comp_plus"),
            ("Completionist", "comp_100"),
            ("All Styles", "comp_all"),
        ]
        .into_iter()
        .filter(|(_, k)| secs(k) > 0)
        .map(|(label, k)| (label.to_string(), secs(k)))
        .collect(),
    )
}

/// The HowLongToBeat categories for the game, by its title (cached).
pub fn by_title(shop: &str, object_id: &str, hours: &str, minutes: &str) -> Vec<Hltb> {
    let Some(title) = title_of(shop, object_id).map(|t| clean(&t)) else {
        return Vec::new();
    };
    let cached = CACHE
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .get(&title)
        .cloned();
    let times = match cached {
        Some(times) => times,
        None => {
            let times = search(&title).unwrap_or_default();
            log::info!("[hltb] '{title}': {} categories by title", times.len());
            CACHE
                .lock()
                .unwrap()
                .get_or_insert_with(HashMap::new)
                .insert(title, times.clone());
            times
        }
    };
    times
        .into_iter()
        .map(|(label, secs)| {
            let duration = if secs >= 3600 {
                let h = secs as f64 / 3600.0;
                let h = (h * 2.0).round() / 2.0;
                format!("{h} {hours}")
            } else {
                format!("{} {minutes}", secs / 60)
            };
            Hltb {
                title: label,
                duration,
                accuracy: String::new(),
            }
        })
        .collect()
}
