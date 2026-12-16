//! Matches a game folder to a catalog port by its id, program names or
//! title. Port of 4.x `recomp-folder-matcher.ts`.

use std::collections::HashMap;
use std::path::Path;

use crate::model::CatalogItem;

pub const SKIPPED_FOLDERS: &[&str] = &[
    "__macosx",
    "$recycle.bin",
    "system volume information",
    "hydra",
    "rom",
    "roms",
];

pub const METADATA_FILES: &[&str] = &[
    "recomplauncher.json",
    "manifest.json",
    ".recomp.json",
    "app.json",
];

#[derive(Debug, Default, Clone)]
pub struct Hints {
    pub ids: Vec<String>,
    pub names: Vec<String>,
    pub executables: Vec<String>,
}

/// How sure a match is: by id it is exact, by name it is a guess.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strength {
    Id,
    Executable,
    Name,
}

pub fn normalize(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

fn strip_variants(value: &str) -> String {
    let words =
        regex::Regex::new(r"(?i)\b(pc port|pc|recompiled|recomp|decompilation|decomp|hd)\b")
            .unwrap();
    let versions = regex::Regex::new(r"(?i)\bv?\d+(\.\d+)+\b").unwrap();
    let a = words.replace_all(value, "");
    versions.replace_all(&a, "").trim().to_string()
}

fn score(item: &CatalogItem) -> u64 {
    item.downloads * 10 + item.stars
}

fn keep_better<'a>(map: &mut HashMap<String, &'a CatalogItem>, key: String, item: &'a CatalogItem) {
    if key.is_empty() {
        return;
    }
    match map.get(&key) {
        Some(current) if score(current) >= score(item) => {}
        _ => {
            map.insert(key, item);
        }
    }
}

pub struct Index<'a> {
    by_id: HashMap<String, &'a CatalogItem>,
    by_name: HashMap<String, &'a CatalogItem>,
    by_title: HashMap<String, &'a CatalogItem>,
    by_stripped: HashMap<String, &'a CatalogItem>,
}

impl<'a> Index<'a> {
    pub fn new(items: &'a [CatalogItem]) -> Self {
        let mut index = Index {
            by_id: HashMap::new(),
            by_name: HashMap::new(),
            by_title: HashMap::new(),
            by_stripped: HashMap::new(),
        };
        for item in items {
            index.by_id.insert(item.slug.to_lowercase(), item);
            if !item.id.is_empty() {
                index.by_id.insert(item.id.to_lowercase(), item);
            }
            keep_better(&mut index.by_name, normalize(&item.name), item);
            keep_better(&mut index.by_title, normalize(&item.game_title), item);
            for raw in [&item.name, &item.game_title] {
                keep_better(
                    &mut index.by_stripped,
                    normalize(&strip_variants(raw)),
                    item,
                );
            }
        }
        index
    }

    pub fn find(&self, folder_name: &str, hints: &Hints) -> Option<(&'a CatalogItem, Strength)> {
        for id in hints.ids.iter().map(String::as_str).chain([folder_name]) {
            let id = id.trim().to_lowercase();
            if let Some(hit) = (!id.is_empty()).then(|| self.by_id.get(&id)).flatten() {
                return Some((hit, Strength::Id));
            }
        }
        let exe_keys: Vec<String> = hints
            .executables
            .iter()
            .map(|e| {
                let lower = e.to_lowercase();
                normalize(lower.strip_suffix(".exe").unwrap_or(&lower))
            })
            .filter(|k| k.len() >= 4)
            .collect();
        if !exe_keys.is_empty() {
            let mut best: Option<&CatalogItem> = None;
            for (slug, item) in &self.by_id {
                let slug = normalize(slug);
                // a generic id ("launcher", "game") only matches a program
                // of exactly that name; others may be part of a longer name
                let hit = exe_keys.iter().any(|k| {
                    *k == slug || (slug.len() >= 6 && !is_generic(&slug) && k.contains(&slug))
                });
                if slug.len() >= 4 && hit {
                    if best.is_none_or(|b| score(item) > score(b)) {
                        best = Some(item);
                    }
                }
            }
            if let Some(best) = best {
                return Some((best, Strength::Executable));
            }
        }
        let names: Vec<&str> = hints
            .names
            .iter()
            .map(String::as_str)
            .chain([folder_name])
            .collect();
        for name in &names {
            let key = normalize(name);
            if key.is_empty() {
                continue;
            }
            if let Some(hit) = self.by_name.get(&key).or_else(|| self.by_title.get(&key)) {
                return Some((hit, Strength::Name));
            }
        }
        for name in &names {
            let key = normalize(&strip_variants(name));
            if let Some(hit) = (!key.is_empty())
                .then(|| self.by_stripped.get(&key))
                .flatten()
            {
                return Some((hit, Strength::Name));
            }
        }
        None
    }
}

/// Words too common in program names to tell a port by.
pub fn is_generic(key: &str) -> bool {
    const WORDS: &[&str] = &[
        "launcher",
        "game",
        "games",
        "setup",
        "install",
        "installer",
        "update",
        "updater",
        "client",
        "engine",
        "editor",
        "server",
        "config",
        "player",
        "loader",
        "main",
        "start",
        "play",
        "runtime",
        "crash",
        "unins",
    ];
    WORDS.iter().any(|w| key == *w)
}

fn is_program(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".exe") || lower.ends_with(".appimage") || lower.ends_with(".app")
}

fn skipped(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.starts_with('.') || SKIPPED_FOLDERS.contains(&lower.as_str())
}

/// Ids and names from metadata files, and the program names one level deep.
pub fn folder_hints(folder: &Path) -> Hints {
    let mut hints = Hints::default();
    for file in METADATA_FILES {
        let Ok(raw) = std::fs::read_to_string(folder.join(file)) else {
            continue;
        };
        let Ok(serde_json::Value::Object(map)) = serde_json::from_str(&raw) else {
            continue;
        };
        for key in ["id", "slug", "appId", "portId"] {
            if let Some(v) = map.get(key).and_then(|v| v.as_str()) {
                hints.ids.push(v.to_string());
            }
        }
        for key in ["name", "game", "title", "gameTitle"] {
            if let Some(v) = map.get(key).and_then(|v| v.as_str()) {
                hints.names.push(v.to_string());
            }
        }
    }
    let Ok(entries) = std::fs::read_dir(folder) else {
        return hints;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_file() && is_program(&name) {
            hints.executables.push(name);
        } else if kind.is_dir() && !skipped(&name) {
            if let Ok(sub) = std::fs::read_dir(entry.path()) {
                for s in sub.flatten() {
                    let n = s.file_name().to_string_lossy().into_owned();
                    if s.file_type().is_ok_and(|t| t.is_file()) && is_program(&n) {
                        hints.executables.push(n);
                    }
                }
            }
        }
    }
    hints
}

/// The game folders directly under `base` worth matching.
pub fn candidate_folders(base: &Path) -> Vec<std::path::PathBuf> {
    let Ok(entries) = std::fs::read_dir(base) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| !skipped(&e.file_name().to_string_lossy()))
        .map(|e| e.path())
        .collect()
}
