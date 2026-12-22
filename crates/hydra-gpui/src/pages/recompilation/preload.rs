use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use gpui::App;
use hydra_core::api::{ApiError, HydraApi, Options};
use hydra_core::api_gate;
use serde_json::Value;

use crate::app;
use crate::ui_thread;

#[derive(Clone)]
pub(super) struct Preloaded {
    pub details: Value,
    pub releases: Option<Value>,
    pub readme: Option<Value>,
    pub language: String,
}

thread_local! {
    static CACHE: RefCell<HashMap<String, Preloaded>> = RefCell::new(HashMap::new());
    /// Bumped by every preload batch: a game's late responses must not
    /// refill the cache of the next one.
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

pub(super) fn base(object_id: &str, slug: &str) -> String {
    format!("/games/launchbox/{object_id}/recompilations/{slug}")
}

fn parse_base(base: &str) -> Option<(&str, &str)> {
    let rest = base.strip_prefix("/games/launchbox/")?;
    let (object_id, slug) = rest.split_once("/recompilations/")?;
    Some((object_id, slug))
}

pub(super) fn find_catalog_item(
    object_id: &str,
    slug: &str,
) -> Option<hydra_recomp::model::CatalogItem> {
    let dir = hydra_recomp::default_cache_dir();
    let catalog = hydra_recomp::fetch::shared_or_disk(&dir)
        .map(|(c, _)| c)
        .or_else(|| hydra_recomp::fetch::refresh_shared(&hydra_store::http_client(), &dir).ok())?;
    catalog.find(slug).cloned().or_else(|| {
        catalog
            .items
            .iter()
            .find(|i| i.object_id == object_id)
            .cloned()
    })
}

fn repo_info(repo: &str) -> (String, String) {
    let trimmed = repo.trim().trim_end_matches('/');
    if let Some(rest) = trimmed.strip_prefix("https://github.com/") {
        (trimmed.to_string(), rest.to_string())
    } else if let Some(rest) = trimmed.strip_prefix("http://github.com/") {
        (format!("https://github.com/{rest}"), rest.to_string())
    } else if trimmed.contains('/') {
        (format!("https://github.com/{trimmed}"), trimmed.to_string())
    } else {
        (String::new(), String::new())
    }
}

fn synthesize_details(item: &hydra_recomp::model::CatalogItem) -> Value {
    let (repo_url, repo_full) = repo_info(&item.repo);
    let systems: Vec<Value> = item
        .systems
        .iter()
        .map(|s| {
            Value::String(
                match s {
                    hydra_recomp::model::RecompOs::Windows => "windows",
                    hydra_recomp::model::RecompOs::Linux => "linux",
                    hydra_recomp::model::RecompOs::Macos => "macos",
                }
                .to_string(),
            )
        })
        .collect();
    let hero = item.hero_url.as_ref().or(item.cover_url.as_ref());
    let icon = item.icon_url.as_ref().or(item.cover_url.as_ref());
    serde_json::json!({
        "name": item.name,
        "slug": item.slug,
        "version": item.version,
        "iconUrl": icon,
        // what the page of a catalog port shows (marelle_page.rs)
        "catalog": item,
        "downloadCount": item.downloads,
        "license": item.license,
        "systems": systems,
        "repository": {
            "url": repo_url,
            "fullName": repo_full,
            "defaultBranch": "main"
        },
        "game": {
            "objectId": item.object_id,
            "title": item.game_title,
            "coverImageUrl": item.cover_url,
            "libraryImageUrl": item.cover_url,
            "libraryHeroImageUrl": hero,
            "iconUrl": icon
        }
    })
}

/// The systems the port has a file for, as the page's install button reads
/// them (the install itself asks GitHub for the file).
fn synthesize_assets(item: &hydra_recomp::model::CatalogItem) -> Vec<Value> {
    use hydra_recomp::model::RecompOs;
    if item.status == Some(hydra_recomp::filters::RecompStatus::Soon) {
        return Vec::new();
    }
    let size = item
        .size_label
        .as_deref()
        .and_then(crate::pages::recomp_words::size_bytes);
    [
        ("windows", RecompOs::Windows),
        ("linux", RecompOs::Linux),
        ("macos", RecompOs::Macos),
    ]
    .into_iter()
    .filter(|(_, os)| item.systems.is_empty() || item.systems.contains(os))
    .map(|(os, _)| {
        serde_json::json!({
            "os": os,
            "name": item.assets.get(os),
            "size": size,
            "isInstallTarget": true
        })
    })
    .collect()
}

fn synthesize_releases(item: &hydra_recomp::model::CatalogItem) -> Value {
    let (repo_url, _) = repo_info(&item.repo);
    let release_name = item
        .tag
        .clone()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("v{}", item.version));
    let notes = item.blurb.clone().unwrap_or_default();
    serde_json::json!({
        "releases": [{
            "name": release_name,
            "tagName": format!("v{}", item.version),
            "publishedAt": item.released_at,
            "isLatest": true,
            "url": repo_url,
            "notesMarkdown": notes,
            "assets": synthesize_assets(item)
        }]
    })
}

fn synthesize_readme(item: &hydra_recomp::model::CatalogItem, language: &str) -> Value {
    let fr = language.starts_with("fr");
    let (repo_url, repo_full) = repo_info(&item.repo);
    if !repo_full.is_empty() {
        let http = hydra_store::http_client();
        for branch in ["main", "master"] {
            let url = format!("https://raw.githubusercontent.com/{repo_full}/{branch}/README.md");
            if let Ok(resp) = http.get(&url).send()
                && resp.status().is_success()
                && let Ok(text) = resp.text()
                && !text.trim().is_empty()
            {
                return serde_json::json!({
                    "markdown": text,
                    "defaultBranch": branch
                });
            }
        }
    }

    let mut md = format!("# {}\n\n", item.name);
    if let Some(blurb) = item.blurb.as_deref().filter(|s| !s.trim().is_empty()) {
        md.push_str(blurb);
        md.push_str("\n\n");
    }
    if let Some(note) = item.status_note.as_deref().filter(|s| !s.trim().is_empty()) {
        md.push_str(&format!("> {note}\n\n"));
    }
    if fr {
        md.push_str("## Informations\n\n");
        if !item.game_title.is_empty() {
            md.push_str(&format!("- **Jeu d'origine** : {}\n", item.game_title));
        }
        if let Some(origin) = &item.origin_name {
            md.push_str(&format!("- **Plateforme** : {origin}\n"));
        }
        if !item.author.is_empty() {
            md.push_str(&format!("- **Auteur** : {}\n", item.author));
        }
        if !item.version.is_empty() {
            md.push_str(&format!("- **Version** : v{}\n", item.version));
        }
        if let Some(needs) = item.needs.as_deref().filter(|s| !s.trim().is_empty()) {
            md.push_str(&format!("- **Fichiers requis** : {needs}\n"));
        }
        if !repo_url.is_empty() {
            md.push_str(&format!("- **Dépôt GitHub** : {repo_url}\n"));
        }
    } else {
        md.push_str("## Details\n\n");
        if !item.game_title.is_empty() {
            md.push_str(&format!("- **Original game**: {}\n", item.game_title));
        }
        if let Some(origin) = &item.origin_name {
            md.push_str(&format!("- **Platform**: {origin}\n"));
        }
        if !item.author.is_empty() {
            md.push_str(&format!("- **Author**: {}\n", item.author));
        }
        if !item.version.is_empty() {
            md.push_str(&format!("- **Version**: v{}\n", item.version));
        }
        if let Some(needs) = item.needs.as_deref().filter(|s| !s.trim().is_empty()) {
            md.push_str(&format!("- **Required files**: {needs}\n"));
        }
        if !repo_url.is_empty() {
            md.push_str(&format!("- **GitHub repository**: {repo_url}\n"));
        }
    }
    serde_json::json!({
        "markdown": md,
        "defaultBranch": "main"
    })
}

pub(super) fn details(api: &HydraApi, base: &str) -> Result<Value, ApiError> {
    if let Some((object_id, slug)) = parse_base(base)
        && object_id.starts_with("ext_")
        && let Some(item) = find_catalog_item(object_id, slug)
    {
        return Ok(synthesize_details(&item));
    }
    match api.get(base, &[], Options::public()) {
        Ok(value) => Ok(value),
        Err(err) => {
            if let Some((object_id, slug)) = parse_base(base)
                && let Some(item) = find_catalog_item(object_id, slug)
            {
                return Ok(synthesize_details(&item));
            }
            Err(err)
        }
    }
}

pub(super) fn releases(api: &HydraApi, base: &str) -> Option<Value> {
    if let Some((object_id, slug)) = parse_base(base)
        && object_id.starts_with("ext_")
        && let Some(item) = find_catalog_item(object_id, slug)
    {
        return Some(synthesize_releases(&item));
    }
    api.get(&format!("{base}/releases"), &[], Options::public())
        .ok()
        .or_else(|| {
            let (object_id, slug) = parse_base(base)?;
            let item = find_catalog_item(object_id, slug)?;
            Some(synthesize_releases(&item))
        })
}

pub(super) fn readme(api: &HydraApi, base: &str, language: String) -> Option<Value> {
    if let Some((object_id, slug)) = parse_base(base)
        && object_id.starts_with("ext_")
        && let Some(item) = find_catalog_item(object_id, slug)
    {
        return Some(synthesize_readme(&item, &language));
    }
    api.get(
        &format!("{base}/readme"),
        &[("language", language.clone())],
        Options::public(),
    )
    .ok()
    .or_else(|| {
        let (object_id, slug) = parse_base(base)?;
        let item = find_catalog_item(object_id, slug)?;
        Some(synthesize_readme(&item, &language))
    })
}

pub(super) fn all(
    api: &HydraApi,
    base: &str,
    language: String,
) -> (Result<Value, ApiError>, Option<Value>, Option<Value>) {
    let priority = api_gate::priority();
    std::thread::scope(|s| {
        let details = s.spawn(|| api_gate::with_priority(priority, || details(api, base)));
        let releases = s.spawn(|| api_gate::with_priority(priority, || releases(api, base)));
        let readme = readme(api, base, language);
        let details = details
            .join()
            .unwrap_or_else(|_| Err(ApiError::Network("details worker panicked".into())));
        (details, releases.join().ok().flatten(), readme)
    })
}

pub(super) fn cached(base: &str) -> Option<Preloaded> {
    CACHE.with(|c| c.borrow().get(base).cloned())
}

pub fn preload_ports(object_id: &str, ports: &[Value], _cx: &mut App) {
    CACHE.with(|c| c.borrow_mut().clear());
    let generation = GENERATION.with(|g| {
        let generation = g.get().wrapping_add(1);
        g.set(generation);
        generation
    });
    if !crate::services::features::enabled("RECOMPILATIONS") {
        return;
    }
    let language = app::i18n().language().to_string();
    for port in ports {
        let Some(slug) = port.get("slug").and_then(Value::as_str) else {
            continue;
        };
        let base = base(object_id, slug);
        let api = app::api();
        let language = language.clone();
        ui_thread::background(|| {
            ui_thread::spawn(
                "recompilation-preload",
                {
                    let base = base.clone();
                    let language = language.clone();
                    move || all(&api, &base, language)
                },
                move |(details, releases, readme), _cx| {
                    if GENERATION.with(Cell::get) != generation {
                        return;
                    }
                    let Ok(details) = details else {
                        return;
                    };
                    for pointer in ["/iconUrl", "/game/libraryHeroImageUrl"] {
                        if let Some(url) = details.pointer(pointer).and_then(Value::as_str)
                            && !url.is_empty()
                        {
                            crate::images::warm(url.to_string());
                        }
                    }
                    CACHE.with(|c| {
                        c.borrow_mut().insert(
                            base,
                            Preloaded {
                                details,
                                releases,
                                readme,
                                language,
                            },
                        )
                    });
                },
            )
        });
    }
}
