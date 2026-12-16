//! Feature buckets, project status, "new" and "update available" rules.

use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RecompFeatureId {
    Widescreen,
    HighResolution,
    HighFramerate,
    KeyboardMouse,
    Controller,
    Mods,
    HdTextures,
    SaveStates,
    Achievements,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecompStatus {
    Soon,
    Archived,
    Complete,
    Ended,
    Paused,
}

impl RecompStatus {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "soon" => Some(Self::Soon),
            "archived" => Some(Self::Archived),
            "complete" => Some(Self::Complete),
            "ended" => Some(Self::Ended),
            "paused" => Some(Self::Paused),
            _ => None,
        }
    }
}

/// Catalog features are free text: each bucket matches its wordings.
fn patterns() -> &'static [(RecompFeatureId, Regex)] {
    static PATTERNS: OnceLock<Vec<(RecompFeatureId, Regex)>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        use RecompFeatureId::*;
        [
            (Widescreen, r"(?i)wide\s*screen|ultra\s*wide|21:9|32:9|16:9"),
            (HighResolution, r"(?i)\b4k\b|\b8k\b|high[- ]res|resolution"),
            (
                HighFramerate,
                r"(?i)\b(60|120|144|240)\s*fps\b|frame\s*rate|unlocked fps",
            ),
            (KeyboardMouse, r"(?i)keyboard|mouse"),
            (Controller, r"(?i)controller|gamepad"),
            (Mods, r"(?i)\bmods?\b|mod support"),
            (HdTextures, r"(?i)texture"),
            (SaveStates, r"(?i)save\s*states?|rewind"),
            (Achievements, r"(?i)achievement|trophies"),
        ]
        .into_iter()
        .map(|(id, re)| (id, Regex::new(re).expect("feature pattern")))
        .collect()
    })
}

pub fn feature_ids(features: &[String]) -> Vec<RecompFeatureId> {
    patterns()
        .iter()
        .filter(|(_, re)| features.iter().any(|f| re.is_match(f)))
        .map(|(id, _)| *id)
        .collect()
}

pub const NEW_WINDOW_DAYS: i64 = 30;

/// `added_at` is an ISO date or date-time; "new" means at most 30 days old.
pub fn is_recently_added(added_at: &str, now: chrono::DateTime<chrono::Utc>) -> bool {
    let added = chrono::DateTime::parse_from_rfc3339(added_at)
        .map(|d| d.with_timezone(&chrono::Utc))
        .ok()
        .or_else(|| {
            chrono::NaiveDate::parse_from_str(added_at, "%Y-%m-%d")
                .ok()
                .and_then(|d| d.and_hms_opt(0, 0, 0))
                .map(|d| d.and_utc())
        });
    added.is_some_and(|added| now - added <= chrono::Duration::days(NEW_WINDOW_DAYS))
}

fn normalize_version(value: &str) -> String {
    let trimmed = value.trim();
    trimmed
        .strip_prefix(['v', 'V'])
        .unwrap_or(trimmed)
        .to_lowercase()
}

/// An installed port whose catalog release differs from the installed one.
pub fn has_update(installed: Option<&str>, catalog: &str) -> bool {
    let installed = normalize_version(installed.unwrap_or(""));
    let latest = normalize_version(catalog);
    !installed.is_empty() && !latest.is_empty() && latest != "latest" && installed != latest
}
