//! Prefetches and caches covers, artwork, shop details, stats, and
//! screenshots for every game in the user's library so Library cards and Game
//! Details pages stay complete even offline.

use std::collections::HashSet;
use std::sync::{Arc, LazyLock, Mutex};

use gpui::App;
use hydra_core::api::{HydraApi, Options};
use hydra_core::library;
use hydra_db::{Db, keys};
use hydra_media::images::{self, Source};
use hydra_store::steam;
use serde_json::{Map, Value, json};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncStatus {
    Idle,
    Running,
    Completed,
    Cancelled,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub status: SyncStatus,
    pub processed: usize,
    pub total: usize,
    pub updated_games: usize,
    pub cached_images: usize,
    pub failed_images: usize,
    pub current_title: String,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            status: SyncStatus::Idle,
            processed: 0,
            total: 0,
            updated_games: 0,
            cached_images: 0,
            failed_images: 0,
            current_title: String::new(),
        }
    }
}

struct State {
    snapshot: Snapshot,
    cancel_requested: bool,
    generation: u64,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| {
    Mutex::new(State {
        snapshot: Snapshot::default(),
        cancel_requested: false,
        generation: 0,
    })
});

pub fn snapshot() -> Snapshot {
    STATE.lock().map(|s| s.snapshot.clone()).unwrap_or_default()
}

pub fn is_running() -> bool {
    STATE
        .lock()
        .is_ok_and(|s| s.snapshot.status == SyncStatus::Running)
}

pub fn cancel(cx: &mut App) {
    if let Ok(mut s) = STATE.lock()
        && s.snapshot.status == SyncStatus::Running
    {
        s.cancel_requested = true;
    }
    cx.refresh_windows();
}

pub fn start(cx: &mut App) {
    let run_id = {
        let Ok(mut s) = STATE.lock() else {
            return;
        };
        if s.snapshot.status == SyncStatus::Running {
            return;
        }
        s.generation += 1;
        s.cancel_requested = false;
        s.snapshot = Snapshot {
            status: SyncStatus::Running,
            ..Snapshot::default()
        };
        s.generation
    };
    cx.refresh_windows();

    let db = crate::app::db();
    let api = crate::app::api();
    let language = crate::app::i18n().language().to_string();
    std::thread::Builder::new()
        .name("offline-cache-sync".into())
        .spawn(move || run_worker(run_id, db, api, language))
        .ok();
}

fn cancelled(run_id: u64) -> bool {
    STATE
        .lock()
        .is_ok_and(|s| s.generation != run_id || s.cancel_requested)
}

fn update_progress<F: FnOnce(&mut Snapshot)>(run_id: u64, f: F) {
    let changed = STATE.lock().is_ok_and(|mut s| {
        if s.generation != run_id {
            return false;
        }
        f(&mut s.snapshot);
        true
    });
    if changed {
        crate::ui_thread::invoke(|cx| cx.refresh_windows());
    }
}

fn non_empty_str<'a>(obj: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    obj.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn resolve_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with("local:") || trimmed.starts_with("data:") {
        return None;
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Some(trimmed.to_string());
    }
    None
}

fn cache_url(
    http: &reqwest::blocking::Client,
    url: &str,
    seen: &mut HashSet<String>,
    cached_images: &mut usize,
    failed_images: &mut usize,
) -> bool {
    let Some(resolved) = resolve_url(url) else {
        return false;
    };
    if !seen.insert(resolved.clone()) {
        return true;
    }
    if images::fetch(http, &Source::Url(resolved)).is_some() {
        *cached_images += 1;
        true
    } else {
        *failed_images += 1;
        false
    }
}

fn search_catalogue_fallback(
    api: &HydraApi,
    title: &str,
    classics: bool,
) -> Option<Map<String, Value>> {
    let title = title.trim();
    if title.is_empty() {
        return None;
    }
    let mut body = Map::new();
    body.insert("title".into(), json!(title));
    body.insert("sortBy".into(), json!("popularity"));
    body.insert("sortOrder".into(), json!("desc"));
    body.insert("downloadSourceFingerprints".into(), json!([]));
    body.insert("publishers".into(), json!([]));
    body.insert("genres".into(), json!([]));
    body.insert("developers".into(), json!([]));
    body.insert("protondbSupportBadges".into(), json!([]));
    body.insert("deckCompatibility".into(), json!([]));
    if classics {
        body.insert("shops".into(), json!(["launchbox"]));
        body.insert("platforms".into(), json!([]));
    } else {
        body.insert("tags".into(), json!([]));
    }
    body.insert("downloadSourceIds".into(), json!([]));
    body.insert("take".into(), json!(5));
    body.insert("skip".into(), json!(0));

    let res = api
        .post("/catalogue/search", &Value::Object(body), Options::public())
        .ok()?;
    let edges = res.get("edges").and_then(Value::as_array)?;
    let target = library::search_key(title);
    edges
        .iter()
        .filter_map(Value::as_object)
        .find(|edge| {
            edge.get("title")
                .and_then(Value::as_str)
                .is_some_and(|t| library::search_key(t) == target)
        })
        .or_else(|| edges.first().and_then(Value::as_object))
        .cloned()
}

fn collect_game_urls(obj: &Map<String, Value>, urls: &mut Vec<String>) {
    for key in [
        "customCoverImageUrl",
        "coverImageUrl",
        "libraryImageUrl",
        "customHeroImageUrl",
        "libraryHeroImageUrl",
        "customLogoImageUrl",
        "logoImageUrl",
        "customIconUrl",
        "iconUrl",
    ] {
        if let Some(u) = non_empty_str(obj, key) {
            let s = u.to_string();
            if !urls.contains(&s) {
                urls.push(s);
            }
        }
    }
}

fn has_cover_url(game: &Map<String, Value>, assets: Option<&Map<String, Value>>) -> bool {
    let has_in = |m: &Map<String, Value>| {
        non_empty_str(m, "customCoverImageUrl").is_some()
            || non_empty_str(m, "coverImageUrl").is_some()
            || non_empty_str(m, "libraryImageUrl").is_some()
    };
    has_in(game) || assets.is_some_and(has_in)
}

fn cache_stats_and_hltb(db: &Db, api: &HydraApi, shop: &str, object_id: &str) {
    if shop == "custom" {
        return;
    }
    let game_key = keys::game(shop, object_id);
    if db
        .get_in::<Value>(keys::GAME_STATS_CACHE, &game_key)
        .is_none()
        && let Ok(stats) = api.get(
            &format!("/games/{shop}/{object_id}/stats"),
            &[],
            Options::public(),
        )
        && stats.is_object()
    {
        let mut stored = stats;
        if let Some(map) = stored.as_object_mut() {
            map.insert(
                "updatedAt".into(),
                json!(chrono::Utc::now().timestamp_millis()),
            );
        }
        let _ = db.put_in(keys::GAME_STATS_CACHE, &game_key, &stored);
    }

    let hltb_key = format!("hltb:{shop}:{object_id}");
    if db
        .get_in::<Value>(keys::GAME_SHOP_CACHE, &hltb_key)
        .is_none()
        && let Ok(list) = api.get(
            &format!("/games/{shop}/{object_id}/how-long-to-beat"),
            &[],
            Options::public(),
        )
        && list.is_array()
    {
        let _ = db.put_in(keys::GAME_SHOP_CACHE, &hltb_key, &list);
    }
}

fn sync_one_game(
    db: &Arc<Db>,
    api: &Arc<HydraApi>,
    http: &reqwest::blocking::Client,
    language: &str,
    game_key: &str,
    game: &Map<String, Value>,
    seen_urls: &mut HashSet<String>,
    cached_images: &mut usize,
    failed_images: &mut usize,
) -> bool {
    let mut updated = false;
    let title = non_empty_str(game, "title").unwrap_or_default();
    let shop = non_empty_str(game, "shop").unwrap_or_default().to_string();
    let object_id = non_empty_str(game, "objectId")
        .unwrap_or_default()
        .to_string();

    let (mut cat_shop, mut cat_id) = match game.get("catalogueGame").and_then(Value::as_object) {
        Some(c) => (
            non_empty_str(c, "shop").unwrap_or(&shop).to_string(),
            non_empty_str(c, "objectId")
                .unwrap_or(&object_id)
                .to_string(),
        ),
        None => (shop.clone(), object_id.clone()),
    };
    let asset_key = keys::game(&cat_shop, &cat_id);
    let mut stored_assets: Map<String, Value> = db
        .get_in::<Map<String, Value>>(keys::GAME_SHOP_ASSETS, &asset_key)
        .unwrap_or_default();

    // 1. Fetch official shop assets + details
    if cat_shop == "launchbox" {
        let (_, lb_assets) =
            crate::game::classics_data::fetch(Some(db), Some(api), &cat_id, language);
        if let Some(map) = lb_assets.and_then(|v| v.as_object().cloned()) {
            for (k, v) in map {
                if !v.is_null() {
                    stored_assets.insert(k, v);
                }
            }
            updated = true;
        }
    } else if !cat_shop.is_empty() && cat_shop != "custom" {
        if let Some(assets) =
            crate::services::game_assets::get_game_assets(db, api, &cat_shop, &cat_id, false)
        {
            for (k, v) in assets {
                if !v.is_null() {
                    stored_assets.insert(k, v);
                }
            }
            updated = true;
        }
        if cat_shop == "steam"
            && let Ok(app_id) = cat_id.parse::<u64>()
        {
            if let Some(details) = crate::game::data::load_details(db, app_id, language) {
                for shot in details.screenshots.iter().take(6) {
                    cache_url(
                        http,
                        &shot.thumbnail,
                        seen_urls,
                        cached_images,
                        failed_images,
                    );
                    cache_url(http, &shot.full, seen_urls, cached_images, failed_images);
                }
            }
            // Supplement missing Steam CDN covers if API omitted them
            if !has_cover_url(game, Some(&stored_assets))
                || non_empty_str(&stored_assets, "libraryHeroImageUrl").is_none()
            {
                let cdn = steam::steam_cdn_assets(app_id);
                let mut touched = false;
                for (field, candidate) in [
                    ("coverImageUrl", cdn.cover),
                    ("libraryImageUrl", cdn.library),
                    ("libraryHeroImageUrl", cdn.hero),
                    ("logoImageUrl", cdn.logo),
                ] {
                    if non_empty_str(&stored_assets, field).is_none()
                        && let Some(url) = candidate
                        && cache_url(http, &url, seen_urls, cached_images, failed_images)
                    {
                        stored_assets.insert(field.into(), Value::String(url));
                        touched = true;
                    }
                }
                if touched {
                    let _ = db.put_in(keys::GAME_SHOP_ASSETS, &asset_key, &stored_assets);
                    updated = true;
                }
            }
        }
        cache_stats_and_hltb(db, api, &cat_shop, &cat_id);
    }

    // 2. Fallback title search for custom games or games still missing a cover
    if !has_cover_url(game, Some(&stored_assets)) && !title.is_empty() {
        let found = search_catalogue_fallback(api, title, cat_shop == "launchbox")
            .or_else(|| search_catalogue_fallback(api, title, false));
        if let Some(edge) = found {
            for field in [
                "coverImageUrl",
                "libraryImageUrl",
                "libraryHeroImageUrl",
                "logoImageUrl",
                "iconUrl",
            ] {
                if non_empty_str(&stored_assets, field).is_none()
                    && let Some(u) = non_empty_str(&edge, field)
                {
                    stored_assets.insert(field.into(), Value::String(u.to_string()));
                }
            }
            if cat_shop == "custom" {
                let matched_shop = non_empty_str(&edge, "shop").unwrap_or_default().to_string();
                let matched_id = non_empty_str(&edge, "objectId")
                    .unwrap_or_default()
                    .to_string();
                if !matched_shop.is_empty() && !matched_id.is_empty() {
                    cat_shop = matched_shop;
                    cat_id = matched_id;
                    if let Some(extra) = crate::services::game_assets::get_game_assets(
                        db, api, &cat_shop, &cat_id, false,
                    ) {
                        for (k, v) in extra {
                            if !v.is_null() {
                                stored_assets.entry(k).or_insert(v);
                            }
                        }
                    }
                    if cat_shop == "steam"
                        && let Ok(app_id) = cat_id.parse::<u64>()
                    {
                        let _ = crate::game::data::load_details(db, app_id, language);
                    }
                }
            }
            let _ = db.put_in(keys::GAME_SHOP_ASSETS, &asset_key, &stored_assets);
            updated = true;
        }
    }

    // 3. Prefetch all images (cover, hero, logo, icon, artwork selection)
    let mut urls = Vec::new();
    collect_game_urls(game, &mut urls);
    collect_game_urls(&stored_assets, &mut urls);
    if let Some(selection) = db.get_in::<Map<String, Value>>(keys::ARTWORK_SELECTION, game_key)
        && let Some(selected) = selection.get("selected").and_then(Value::as_object)
    {
        for kind in ["icon", "logo", "hero", "grid"] {
            if let Some(url) = selected
                .get(kind)
                .and_then(Value::as_object)
                .and_then(|o| non_empty_str(o, "url"))
            {
                let s = url.to_string();
                if !urls.contains(&s) {
                    urls.push(s);
                }
            }
        }
    }
    for url in urls {
        cache_url(http, &url, seen_urls, cached_images, failed_images);
    }
    updated
}

fn cache_recomp_assets(
    db: &Db,
    http: &reqwest::blocking::Client,
    seen_urls: &mut HashSet<String>,
    cached_images: &mut usize,
    failed_images: &mut usize,
) {
    let dir = hydra_recomp::default_cache_dir();
    let Some((catalog, _)) = hydra_recomp::fetch::shared_or_disk(&dir) else {
        return;
    };
    let installed_slugs: HashSet<String> = db
        .entries::<Value>(keys::RECOMPILATION_INSTALLS)
        .unwrap_or_default()
        .into_iter()
        .map(|(slug, _)| slug)
        .collect();
    for item in &catalog.items {
        if !installed_slugs.contains(&item.slug) {
            continue;
        }
        for url in [
            item.cover_url.as_deref(),
            item.hero_url.as_deref(),
            item.logo_url.as_deref(),
            item.icon_url.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            cache_url(http, url, seen_urls, cached_images, failed_images);
        }
    }
}

fn run_worker(run_id: u64, db: Arc<Db>, api: Arc<HydraApi>, language: String) {
    let http = hydra_store::http_client();
    let entries: Vec<(String, Map<String, Value>)> =
        match db.entries::<Map<String, Value>>(keys::GAMES) {
            Ok(list) => list
                .into_iter()
                .filter(|(_, g)| !g.get("isDeleted").and_then(Value::as_bool).unwrap_or(false))
                .collect(),
            Err(err) => {
                update_progress(run_id, |s| {
                    s.status = SyncStatus::Failed(err.to_string());
                });
                return;
            }
        };

    let total = entries.len();
    update_progress(run_id, |s| {
        s.total = total;
    });

    let mut seen_urls = HashSet::new();
    let mut updated_games = 0usize;
    let mut cached_images = 0usize;
    let mut failed_images = 0usize;

    for (idx, (game_key, game)) in entries.iter().enumerate() {
        if cancelled(run_id) {
            update_progress(run_id, |s| {
                s.status = SyncStatus::Cancelled;
            });
            crate::ui_thread::invoke(|cx| {
                crate::shell::reload_library(cx);
                crate::big_picture::library::reload(cx);
            });
            return;
        }
        let title = non_empty_str(game, "title").unwrap_or("").to_string();
        update_progress(run_id, |s| {
            s.processed = idx;
            s.current_title = title;
            s.updated_games = updated_games;
            s.cached_images = cached_images;
            s.failed_images = failed_images;
        });

        if sync_one_game(
            &db,
            &api,
            &http,
            &language,
            game_key,
            game,
            &mut seen_urls,
            &mut cached_images,
            &mut failed_images,
        ) {
            updated_games += 1;
        }

        update_progress(run_id, |s| {
            s.processed = idx + 1;
            s.updated_games = updated_games;
            s.cached_images = cached_images;
            s.failed_images = failed_images;
        });
    }

    if !cancelled(run_id) {
        cache_recomp_assets(
            &db,
            &http,
            &mut seen_urls,
            &mut cached_images,
            &mut failed_images,
        );
    }

    update_progress(run_id, |s| {
        s.processed = total;
        s.updated_games = updated_games;
        s.cached_images = cached_images;
        s.failed_images = failed_images;
        s.current_title.clear();
        s.status = if cancelled(run_id) {
            SyncStatus::Cancelled
        } else {
            SyncStatus::Completed
        };
    });

    crate::ui_thread::invoke(|cx| {
        crate::shell::reload_library(cx);
        crate::big_picture::library::reload(cx);
        cx.refresh_windows();
    });
}
