//! Filtering, counting, sorting and paging of the catalog (4.x `queryCatalog`).

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use crate::filters::{RecompFeatureId, RecompStatus, has_update, is_recently_added};
use crate::model::{Catalog, CatalogItem, Origin, RecompOs};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SortBy {
    #[default]
    Popular,
    /// Added or updated last ([`freshness`]).
    Fresh,
    Stars,
    Recent,
    Added,
    Name,
}

/// Ports, emulators or both.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    All,
    Games,
    Emulators,
}

/// The most rows one query gives: the whole catalog (3000 ports) and room.
pub const MAX_LIMIT: usize = 20_000;

/// When an item last changed: its last release, or its arrival in the
/// catalog when that came after. ISO dates, so they compare as text.
pub fn freshness(item: &CatalogItem) -> &str {
    item.released_at.as_str().max(item.added_at.as_str())
}

/// Ports that ask for nothing, or are marked easy.
pub fn is_easy_setup(item: &CatalogItem) -> bool {
    if item.emulator.is_some() {
        return false;
    }
    item.needs
        .as_deref()
        .is_none_or(|n| n.trim().is_empty() || n.to_lowercase().contains("nothing"))
        || item.tags.iter().any(|tag| tag.eq_ignore_ascii_case("easy"))
}

#[derive(Debug, Clone, Default)]
pub struct Query {
    pub search: String,
    pub kind: Kind,
    pub origin: Option<String>,
    /// Any of these consoles, genres (nothing: all), and all of these
    /// features, next to the single `origin`, `genre` and `feature`.
    pub origins: Vec<String>,
    pub genres: Vec<String>,
    pub features: Vec<RecompFeatureId>,
    pub easy_only: bool,
    pub new_only: bool,
    pub os: Option<RecompOs>,
    pub genre: Option<String>,
    pub feature: Option<RecompFeatureId>,
    pub handheld_only: bool,
    pub installed_only: bool,
    pub achievements_only: bool,
    pub multiplayer_only: bool,
    pub updates_only: bool,
    pub hide_upcoming: bool,
    pub sort_by: SortBy,
    pub offset: usize,
    /// 1..=[`MAX_LIMIT`], default 60.
    pub limit: Option<usize>,
}

/// What the app knows about an installed port.
#[derive(Debug, Clone, Default)]
pub struct InstallInfo {
    pub version: Option<String>,
    pub adopted: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultItem {
    #[serde(flatten)]
    pub item: CatalogItem,
    pub installed: bool,
    pub installed_version: Option<String>,
    pub adopted: bool,
    pub update_available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Count {
    pub id: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct QueryResult {
    pub items: Vec<ResultItem>,
    pub total: usize,
    /// The emulators among `total`.
    pub emulators: usize,
    pub all_count: usize,
    pub origins: Vec<Origin>,
    pub genres: Vec<Count>,
    pub features: Vec<Count>,
    pub new_count: usize,
    pub updated_at: Option<String>,
    pub offline: bool,
}

fn to_counts(counts: BTreeMap<String, usize>) -> Vec<Count> {
    let mut out: Vec<Count> = counts
        .into_iter()
        .map(|(id, count)| Count { id, count })
        .collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.id.cmp(&b.id)));
    out
}

fn origin_key(item: &CatalogItem) -> &str {
    item.origin
        .as_deref()
        .filter(|o| !o.is_empty())
        .unwrap_or("other")
}

pub fn run(
    catalog: &Catalog,
    installed: &HashMap<String, InstallInfo>,
    query: &Query,
    now: chrono::DateTime<chrono::Utc>,
) -> QueryResult {
    let search = query.search.trim().to_lowercase();
    let origin = query.origin.as_deref().filter(|o| *o != "all");
    let genre = query.genre.as_deref().filter(|g| *g != "all");
    let update_of = |item: &CatalogItem| {
        installed
            .get(&item.slug)
            .is_some_and(|i| has_update(i.version.as_deref(), &item.version))
    };

    let base: Vec<&CatalogItem> = catalog
        .items
        .iter()
        .filter(|item| {
            match query.kind {
                Kind::Games if item.emulator.is_some() => return false,
                Kind::Emulators if item.emulator.is_none() => return false,
                _ => {}
            }
            // an announced port has no system yet
            let announced = item.systems.is_empty() && item.status == Some(RecompStatus::Soon);
            if !announced
                && query
                    .os
                    .as_ref()
                    .is_some_and(|os| !item.systems.contains(os))
            {
                return false;
            }
            if query.handheld_only && !item.handheld.as_ref().is_some_and(|h| h.ok) {
                return false;
            }
            if query.installed_only && !installed.contains_key(&item.slug) {
                return false;
            }
            if genre.is_some_and(|g| item.genre.as_deref() != Some(g)) {
                return false;
            }
            if !query.genres.is_empty()
                && !item
                    .genre
                    .as_ref()
                    .is_some_and(|g| query.genres.contains(g))
            {
                return false;
            }
            if !query.features.iter().all(|f| item.feature_ids.contains(f)) {
                return false;
            }
            if query.easy_only && !is_easy_setup(item) {
                return false;
            }
            if query
                .feature
                .is_some_and(|f| !item.feature_ids.contains(&f))
            {
                return false;
            }
            if query.achievements_only
                && item.achievements_folder.is_none()
                && !item.feature_ids.contains(&RecompFeatureId::Achievements)
            {
                return false;
            }
            if query.multiplayer_only && item.multiplayer.is_none() {
                return false;
            }
            if query.updates_only && !update_of(item) {
                return false;
            }
            if query.hide_upcoming && item.status == Some(RecompStatus::Soon) {
                return false;
            }
            if !search.is_empty() {
                let mut haystack = vec![
                    item.name.as_str(),
                    item.game_title.as_str(),
                    item.author.as_str(),
                    item.repo.as_str(),
                    item.origin_name.as_deref().unwrap_or(""),
                ];
                haystack.extend(item.tags.iter().map(String::as_str));
                if !haystack.join(" ").to_lowercase().contains(&search) {
                    return false;
                }
            }
            true
        })
        .collect();

    let mut origin_counts: HashMap<&str, usize> = HashMap::new();
    let mut genre_counts = BTreeMap::new();
    let mut feature_counts = BTreeMap::new();
    let mut new_count = 0;
    for item in &base {
        *origin_counts.entry(origin_key(item)).or_default() += 1;
        if let Some(g) = &item.genre {
            *genre_counts.entry(g.clone()).or_default() += 1;
        }
        for f in &item.feature_ids {
            let key = serde_json::to_value(f)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string));
            *feature_counts.entry(key.unwrap_or_default()).or_default() += 1;
        }
        if is_recently_added(&item.added_at, now) {
            new_count += 1;
        }
    }

    let mut origins: Vec<Origin> = catalog
        .origins
        .iter()
        .map(|o| Origin {
            count: origin_counts.get(o.id.as_str()).copied().unwrap_or(0),
            ..o.clone()
        })
        .filter(|o| o.count > 0 || Some(o.id.as_str()) == origin || query.origins.contains(&o.id))
        .collect();
    origins.sort_by(|a, b| {
        (a.id == "other")
            .cmp(&(b.id == "other"))
            .then_with(|| b.count.cmp(&a.count))
            .then_with(|| a.name.cmp(&b.name))
    });

    let mut filtered: Vec<&CatalogItem> = match origin {
        Some(o) => base
            .iter()
            .copied()
            .filter(|item| origin_key(item) == o)
            .collect(),
        None => base.clone(),
    };
    if !query.origins.is_empty() {
        filtered.retain(|item| query.origins.iter().any(|o| o == origin_key(item)));
    }
    if query.new_only {
        filtered.retain(|item| is_recently_added(&item.added_at, now));
    }
    filtered.sort_by(|a, b| {
        if query.installed_only {
            let ord = installed
                .contains_key(&b.slug)
                .cmp(&installed.contains_key(&a.slug));
            if ord.is_ne() {
                return ord;
            }
        }
        match query.sort_by {
            SortBy::Fresh => freshness(b)
                .cmp(freshness(a))
                .then_with(|| b.downloads.cmp(&a.downloads)),
            SortBy::Stars => b.stars.cmp(&a.stars),
            SortBy::Recent => b.released_at.cmp(&a.released_at),
            SortBy::Added => b
                .added_at
                .cmp(&a.added_at)
                .then_with(|| b.downloads.cmp(&a.downloads)),
            SortBy::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortBy::Popular => b.downloads.cmp(&a.downloads),
        }
    });

    let total = filtered.len();
    let emulators = filtered
        .iter()
        .filter(|item| item.emulator.is_some())
        .count();
    let limit = query.limit.unwrap_or(60).clamp(1, MAX_LIMIT);
    let items = filtered
        .into_iter()
        .skip(query.offset)
        .take(limit)
        .map(|item| {
            let install = installed.get(&item.slug);
            ResultItem {
                item: item.clone(),
                installed: install.is_some(),
                installed_version: install.and_then(|i| i.version.clone()),
                adopted: install.is_some_and(|i| i.adopted),
                update_available: update_of(item),
            }
        })
        .collect();

    QueryResult {
        items,
        total,
        emulators,
        all_count: base.len(),
        origins,
        genres: to_counts(genre_counts),
        features: to_counts(feature_counts),
        new_count,
        updated_at: catalog.updated_at.clone(),
        offline: catalog.offline,
    }
}
