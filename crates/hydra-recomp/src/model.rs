//! Catalog types: the raw `pc-catalog.json` shape and the parsed items.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::filters::{RecompFeatureId, RecompStatus, feature_ids};

pub const MEDIA_BASE_URL: &str = "https://recompstore.com";

/// A field of the wrong type (the catalog is hand-edited: `assets` is
/// sometimes `[]`) is dropped instead of failing the whole catalog.
fn lenient<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).ok())
}

/// The entries that parse; a broken one is skipped, not the catalog.
fn lenient_list<'de, D, T>(d: D) -> Result<Option<Vec<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let value = serde_json::Value::deserialize(d)?;
    Ok(value.as_array().map(|apps| {
        apps.iter()
            .filter_map(|app| serde_json::from_value(app.clone()).ok())
            .collect()
    }))
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct RawOrigin {
    #[serde(default, deserialize_with = "lenient")]
    pub id: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct RawHandheld {
    #[serde(default, deserialize_with = "lenient")]
    pub ok: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    pub devices: Option<Vec<String>>,
    #[serde(default, deserialize_with = "lenient")]
    pub n: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct RawPackGame {
    #[serde(default, deserialize_with = "lenient")]
    pub id: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub cover: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct RawAbout {
    #[serde(default, deserialize_with = "lenient")]
    pub summary: Option<String>,
}

/// One `apps[]` entry. Every field is optional: the catalog is hand-edited.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct RawApp {
    #[serde(default, deserialize_with = "lenient")]
    pub id: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub game: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub origin: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub repo: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub version: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub tag: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub released: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub released_at: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub size: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub downloads: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub stars: Option<f64>,
    #[serde(default, deserialize_with = "lenient")]
    pub blurb: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub description: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub needs: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub author: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub icon: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub cover: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub hero: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub hero_4k: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub logo: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub systems: Option<Vec<String>>,
    #[serde(default, deserialize_with = "lenient")]
    pub assets: Option<BTreeMap<String, String>>,
    #[serde(default, deserialize_with = "lenient")]
    pub tags: Option<Vec<String>>,
    #[serde(default, deserialize_with = "lenient")]
    pub features: Option<Vec<String>>,
    #[serde(default, deserialize_with = "lenient")]
    pub license: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub handheld: Option<RawHandheld>,
    #[serde(default, deserialize_with = "lenient")]
    pub title_id: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub achievements_folder: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub genre: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub added: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub multiplayer: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub soon: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    pub archived: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    pub status: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub status_note: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub games: Option<Vec<RawPackGame>>,
    #[serde(default, deserialize_with = "lenient")]
    pub about: Option<RawAbout>,
    #[serde(default, deserialize_with = "lenient")]
    pub ours: Option<RawOurs>,
    /// Where the repo is, when it isn't GitHub: `gitlab`, `forgejo`
    #[serde(default, deserialize_with = "lenient")]
    pub host: Option<String>,
    /// The files the catalog checked, by system
    #[serde(default, deserialize_with = "lenient")]
    pub files: Option<BTreeMap<String, RawFile>>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct RawFile {
    #[serde(default, deserialize_with = "lenient")]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub sha256: Option<String>,
}

/// The apps only a recent enough RecompLauncher lists (`apps_min`): the ports
/// that aren't on GitHub are there.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct RawNewer {
    #[serde(default, deserialize_with = "lenient_list")]
    pub apps: Option<Vec<RawApp>>,
}

/// RecompLauncher's own profile of a port: what is read of it, its mods.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct RawOurs {
    #[serde(default, deserialize_with = "lenient")]
    pub profile: Option<RawProfile>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct RawProfile {
    #[serde(default)]
    pub mods: Option<serde_json::Value>,
    #[serde(default, deserialize_with = "lenient")]
    pub folders: Option<RawFolders>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct RawFolders {
    #[serde(default)]
    pub mods: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct RawCatalog {
    #[serde(default, deserialize_with = "lenient")]
    pub updated: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    pub origins: Option<Vec<RawOrigin>>,
    #[serde(default, deserialize_with = "lenient_list")]
    pub apps: Option<Vec<RawApp>>,
    /// Joined to `apps` by [`merge`]
    #[serde(
        default,
        deserialize_with = "lenient_list",
        skip_serializing_if = "Option::is_none"
    )]
    pub apps_min: Option<Vec<RawNewer>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecompOs {
    Windows,
    Linux,
    Macos,
}

impl RecompOs {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "windows" => Some(Self::Windows),
            "linux" => Some(Self::Linux),
            "macos" => Some(Self::Macos),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Handheld {
    pub ok: bool,
    pub devices: Vec<String>,
    pub n: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PackGame {
    pub id: String,
    pub name: String,
    pub cover_url: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct CatalogItem {
    pub id: String,
    pub slug: String,
    /// Hydra object id: `ext_<slug>`.
    pub object_id: String,
    /// An emulator and not a port: the app's id for it (`emulators`).
    pub emulator: Option<String>,
    pub name: String,
    pub game_title: String,
    pub origin: Option<String>,
    pub origin_name: Option<String>,
    pub repo: String,
    /// The catalog's word for a repo that isn't on GitHub
    pub host: Option<String>,
    /// SHA-256 of the files the catalog checked, by name
    pub hashes: BTreeMap<String, String>,
    /// It installs the authors' launcher (`hosts::use_own_launcher`)
    pub own_launcher: bool,
    /// The game's last version, when `version` is about its launcher
    pub game_version: Option<String>,
    pub version: String,
    pub tag: Option<String>,
    pub released_at: String,
    pub size_label: Option<String>,
    pub downloads: u64,
    pub stars: u64,
    pub blurb: Option<String>,
    pub needs: Option<String>,
    pub author: String,
    pub icon_url: Option<String>,
    pub cover_url: Option<String>,
    pub hero_url: Option<String>,
    /// The catalog's smaller hero, when `hero_url` is another picture.
    pub other_hero_url: Option<String>,
    pub logo_url: Option<String>,
    pub systems: Vec<RecompOs>,
    pub assets: BTreeMap<String, String>,
    pub tags: Vec<String>,
    pub features: Vec<String>,
    pub license: Option<String>,
    pub handheld: Option<Handheld>,
    pub title_id: Option<String>,
    pub achievements_folder: Option<String>,
    pub genre: Option<String>,
    pub added_at: String,
    pub multiplayer: Option<String>,
    pub status: Option<RecompStatus>,
    pub status_note: Option<String>,
    pub feature_ids: Vec<RecompFeatureId>,
    pub games: Vec<PackGame>,
    /// Where its mods go and come from
    pub mods: Option<crate::mods::Plan>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Origin {
    pub id: String,
    pub name: String,
    pub count: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Catalog {
    pub items: Vec<CatalogItem>,
    pub origins: Vec<Origin>,
    pub updated_at: Option<String>,
    pub offline: bool,
}

impl CatalogItem {
    pub fn project(&self) -> Option<crate::hosts::Host> {
        crate::hosts::Host::of(&self.repo, self.host.as_deref())
    }

    /// The newer version of a port installed in `installed`: to install, or
    /// for its own launcher to do.
    pub fn update_for(&self, installed: Option<&str>) -> Option<&str> {
        if self.own_launcher {
            return crate::own_launcher::update(self, installed);
        }
        crate::filters::has_update(installed, &self.version).then_some(self.version.as_str())
    }

    /// The project's page; none when the catalog names no usable one.
    pub fn page_url(&self) -> Option<String> {
        self.project().map(|host| host.page())
    }
}

impl Catalog {
    pub fn find(&self, slug: &str) -> Option<&CatalogItem> {
        let slug = slug.to_lowercase();
        self.items.iter().find(|item| item.slug == slug)
    }
}

/// Same rules as 4.x `sanitizeCatalogSlug`.
pub fn sanitize_slug(value: &str) -> String {
    let lower = value.trim().to_lowercase();
    let mut out = String::new();
    let mut in_bad_run = false;
    for ch in lower.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
            out.push(ch);
            in_bad_run = false;
        } else if !in_bad_run {
            out.push('-');
            in_bad_run = true;
        }
    }
    let trimmed = out.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    trimmed.chars().take(99).collect()
}

pub fn object_id(slug: &str) -> String {
    format!("ext_{slug}")
}

pub fn media_url(url: Option<&str>) -> Option<String> {
    let trimmed = url?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Some(trimmed.to_string());
    }
    Some(match trimmed.strip_prefix('/') {
        Some(rest) => format!("{MEDIA_BASE_URL}/{rest}"),
        None => format!("{MEDIA_BASE_URL}/{trimmed}"),
    })
}

fn non_empty(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

fn resolve_status(app: &RawApp) -> Option<RecompStatus> {
    if app.soon == Some(true) {
        return Some(RecompStatus::Soon);
    }
    if app.archived == Some(true) {
        return Some(RecompStatus::Archived);
    }
    app.status.as_deref().and_then(RecompStatus::parse)
}

/// Merge the main and web catalogs: first origin and first slug win.
pub fn merge(primary: Option<RawCatalog>, web: Option<RawCatalog>) -> RawCatalog {
    let mut origins: Vec<RawOrigin> = Vec::new();
    let mut apps: Vec<RawApp> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let updated = primary
        .as_ref()
        .and_then(|p| non_empty(&p.updated))
        .or_else(|| web.as_ref().and_then(|w| w.updated.clone()));
    for payload in [primary, web].into_iter().flatten() {
        for origin in payload.origins.unwrap_or_default() {
            if origin.id.is_some()
                && origin.name.is_some()
                && !origins.iter().any(|o| o.id == origin.id)
            {
                origins.push(origin);
            }
        }
        let newer = payload.apps_min.into_iter().flatten();
        let apps_of = payload
            .apps
            .into_iter()
            .chain(newer.filter_map(|group| group.apps))
            .flatten();
        for app in apps_of {
            let Some(id) = app.id.as_deref() else {
                continue;
            };
            let slug = sanitize_slug(id);
            if slug.is_empty() || !seen.insert(slug) {
                continue;
            }
            apps.push(app);
        }
    }
    RawCatalog {
        updated,
        origins: Some(origins),
        apps: Some(apps),
        apps_min: None,
    }
}

pub fn parse(raw: &RawCatalog, offline: bool) -> Catalog {
    let origins: Vec<Origin> = raw
        .origins
        .iter()
        .flatten()
        .filter_map(|o| match (&o.id, &o.name) {
            (Some(id), Some(name)) if !id.is_empty() && !name.is_empty() => Some(Origin {
                id: id.clone(),
                name: name.clone(),
                count: 0,
            }),
            _ => None,
        })
        .collect();

    let mut items: Vec<CatalogItem> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for app in raw.apps.iter().flatten() {
        let (Some(id), Some(name), Some(repo)) = (
            non_empty(&app.id),
            non_empty(&app.name),
            non_empty(&app.repo),
        ) else {
            continue;
        };
        let slug = sanitize_slug(&id);
        if slug.is_empty() || !seen.insert(slug.clone()) {
            continue;
        }
        let origin = app.origin.clone();
        let origin_name = origin.as_ref().map(|o| {
            origins
                .iter()
                .find(|entry| &entry.id == o)
                .map(|entry| entry.name.clone())
                .unwrap_or_else(|| o.to_uppercase())
        });
        let features = app.features.clone().unwrap_or_default();
        let version = non_empty(&app.version)
            .or_else(|| {
                app.tag
                    .as_deref()
                    .map(|t| t.strip_prefix(['v', 'V']).unwrap_or(t).to_string())
            })
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "latest".into());
        let assets = app
            .assets
            .iter()
            .flatten()
            .filter(|(os, _)| RecompOs::parse(os).is_some())
            .map(|(os, pattern)| (os.clone(), pattern.clone()))
            .collect();

        let mut item = CatalogItem {
            object_id: object_id(&slug),
            emulator: None,
            slug,
            game_title: non_empty(&app.game).unwrap_or_else(|| name.clone()),
            name,
            origin,
            origin_name,
            author: non_empty(&app.author).unwrap_or_else(|| {
                repo.split('/')
                    .next()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Unknown")
                    .to_string()
            }),
            repo,
            host: non_empty(&app.host),
            hashes: app
                .files
                .iter()
                .flatten()
                .filter_map(|(_, file)| Some((non_empty(&file.name)?, non_empty(&file.sha256)?)))
                .collect(),
            own_launcher: false,
            game_version: None,
            version,
            tag: app.tag.clone(),
            released_at: non_empty(&app.released_at)
                .or_else(|| non_empty(&app.released))
                .unwrap_or_default(),
            size_label: app.size.clone(),
            downloads: app.downloads.unwrap_or(0.0).max(0.0) as u64,
            stars: app.stars.unwrap_or(0.0).max(0.0) as u64,
            blurb: non_empty(&app.blurb)
                .or_else(|| app.about.as_ref().and_then(|a| non_empty(&a.summary)))
                .or_else(|| non_empty(&app.description)),
            needs: non_empty(&app.needs),
            icon_url: media_url(app.icon.as_deref()),
            cover_url: media_url(app.cover.as_deref()),
            hero_url: media_url(
                non_empty(&app.hero_4k)
                    .or_else(|| app.hero.clone())
                    .as_deref(),
            ),
            other_hero_url: non_empty(&app.hero_4k)
                .filter(|large| Some(large) != app.hero.as_ref())
                .and_then(|_| media_url(app.hero.as_deref())),
            logo_url: media_url(app.logo.as_deref()),
            systems: app
                .systems
                .iter()
                .flatten()
                .filter_map(|s| RecompOs::parse(s))
                .collect(),
            assets,
            tags: app.tags.clone().unwrap_or_default(),
            feature_ids: feature_ids(&features),
            features,
            license: app.license.clone(),
            handheld: app.handheld.as_ref().map(|h| Handheld {
                ok: h.ok.unwrap_or(false),
                devices: h.devices.clone().unwrap_or_default(),
                n: h.n.unwrap_or(0.0).max(0.0) as u32,
            }),
            title_id: app.title_id.clone(),
            achievements_folder: app.achievements_folder.clone(),
            genre: app.genre.clone().filter(|g| !g.is_empty() && g != "other"),
            added_at: app.added.clone().unwrap_or_default(),
            multiplayer: non_empty(&app.multiplayer),
            status: resolve_status(app),
            status_note: non_empty(&app.status_note),
            mods: app
                .ours
                .as_ref()
                .and_then(|o| o.profile.as_ref())
                .and_then(|p| {
                    crate::mods::Plan::read(
                        p.mods.as_ref(),
                        p.folders.as_ref().and_then(|f| f.mods.as_ref()),
                    )
                }),
            games: app
                .games
                .iter()
                .flatten()
                .filter_map(|g| match (non_empty(&g.id), non_empty(&g.name)) {
                    (Some(id), Some(name)) => Some(PackGame {
                        id,
                        name,
                        cover_url: media_url(g.cover.as_deref()),
                    }),
                    _ => None,
                })
                .collect(),
            id,
        };
        crate::hosts::use_own_launcher(&mut item);
        items.push(item);
    }

    Catalog {
        items,
        origins,
        updated_at: raw.updated.clone(),
        offline,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smaller_hero_is_kept_when_it_is_another_picture() {
        let raw = serde_json::from_value(serde_json::json!({ "apps": [
            { "id": "two", "name": "Two", "repo": "o/two",
              "hero": "https://x.org/web.jpg", "hero_4k": "https://x.org/4k.jpg" },
            { "id": "one", "name": "One", "repo": "o/one", "hero": "https://x.org/web.jpg" },
            { "id": "same", "name": "Same", "repo": "o/same",
              "hero": "https://x.org/a.jpg", "hero_4k": "https://x.org/a.jpg" }
        ] }))
        .unwrap();
        let catalog = parse(&raw, false);
        let heroes = |id: &str| {
            let item = catalog.find(id).unwrap();
            (item.hero_url.clone().unwrap(), item.other_hero_url.clone())
        };
        let (large, other) = heroes("two");
        assert!(large.ends_with("4k.jpg"));
        assert!(other.unwrap().ends_with("web.jpg"));
        assert_eq!(heroes("one").1, None);
        assert_eq!(heroes("same").1, None);
    }
}
