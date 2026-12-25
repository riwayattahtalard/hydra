//! Dev-OS fork: the games RecompLauncher already installed show up as
//! installed catalog ports (their install marker, the installs list and the
//! library disc), as in the 4.x fork. Every decision is logged with
//! `[recomp-scan]`.

use std::path::{Path, PathBuf};

use hydra_db::keys;
use hydra_emulators::recompilation as recomp;
use hydra_recomp::folder_matcher;
use hydra_recomp::launcher_library::{self, KnownInstall};
use hydra_recomp::model::{Catalog, sanitize_slug};

/// Adopts what RecompLauncher's `library.json` lists. Worker thread.
/// Returns how many ports were added.
pub fn adopt_launcher_library(catalog: &Catalog) -> usize {
    // it writes a marker into the real game folders
    if hydra_core::test_mode::block("RecompLauncher installs adoption") {
        return 0;
    }
    let library = launcher_library::read(&launcher_library::default_roots());
    let db = crate::app::db();
    let mut added = 0;
    for install in &library.installs {
        match adopt_one(&db, catalog, install) {
            Ok(true) => added += 1,
            Ok(false) => {}
            Err(reason) => log::info!("[recomp-scan] skip {}: {reason}", install.id),
        }
    }
    undo_generic_matches(&db, &library);
    undo_weak_adoptions(&db, catalog, &library);
    added += scan_folders(&db, catalog, &library);
    ensure_library_entries(&db, catalog);
    if added > 0 {
        log::info!("[recomp-scan] adopted {added} RecompLauncher installs");
    }
    added
}

fn adopt_one(db: &hydra_db::Db, catalog: &Catalog, install: &KnownInstall) -> Result<bool, String> {
    let slug = sanitize_slug(&install.id);
    let item = catalog.find(&slug).ok_or("not in the catalog")?;
    if !install.folder.is_dir() {
        return Err(format!("folder missing: {}", install.folder.display()));
    }
    let r = recomp::Ref::parse(&item.object_id, &item.slug).ok_or("bad ref")?;
    let known: Option<String> = db.get_in(keys::RECOMPILATION_INSTALLS, &item.slug);
    if let Some(marker) = recomp::read_marker(&install.folder)
        && marker.slug == item.slug
        && known.as_deref().map(Path::new) == Some(install.folder.as_path())
    {
        return Ok(false);
    }
    let executable = launcher_library::executable_path(install)
        .ok_or_else(|| format!("no program at {:?}", install.executable))?;
    let name = install
        .names
        .first()
        .cloned()
        .unwrap_or_else(|| item.name.clone());
    recomp::write_marker(
        &install.folder,
        &recomp::Marker {
            slug: item.slug.clone(),
            object_id: item.object_id.clone(),
            version: install
                .version
                .clone()
                .unwrap_or_else(|| item.version.clone()),
            asset_name: "recomplauncher".into(),
            linked: false,
            executable_path: Some(executable.to_string_lossy().into_owned()),
            installed_at: hydra_core::library_actions::now_iso(),
            name: Some(name.clone()),
            icon_url: Some(item.icon_url.clone()),
            ..recomp::Marker::default()
        },
    )
    .map_err(|e| format!("marker: {e}"))?;
    let _ = db.put_in(
        keys::RECOMPILATION_INSTALLS,
        &item.slug,
        &install.folder.to_string_lossy().into_owned(),
    );
    recomp::add_disc(db, &r, &install.folder, &name, item.icon_url.as_deref());
    log::info!(
        "[recomp-scan] adopted {} from RecompLauncher at {}",
        item.slug,
        install.folder.display()
    );
    Ok(true)
}

/// Folders that only hold RecompLauncher games: a name match is trusted there.
fn launcher_dirs(library: &launcher_library::Library) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = library.library_dirs.clone();
    for root in launcher_library::default_roots() {
        dirs.push(root.join("games"));
    }
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join("Games").join("RecompLauncher"));
        dirs.push(home.join("RecompLauncher"));
        dirs.push(home.join("Recomp Library"));
    }
    for drive in ["C:", "D:"] {
        dirs.push(PathBuf::from(format!("{drive}\\Games\\RecompLauncher")));
        dirs.push(PathBuf::from(format!("{drive}\\Recomp Library")));
    }
    dirs
}

/// Shared game folders: only an id or program match is trusted there.
fn general_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![PathBuf::from("C:\\Games"), PathBuf::from("D:\\Games")];
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join("Games"));
    }
    dirs
}

/// 4.x folder scan: game folders under the library and usual folders,
/// matched to the catalog. Ports already known are left alone.
fn scan_folders(
    db: &hydra_db::Db,
    catalog: &Catalog,
    library: &launcher_library::Library,
) -> usize {
    let index = folder_matcher::Index::new(&catalog.items);
    let mut seen = std::collections::HashSet::new();
    let mut added = 0;
    let groups = [(launcher_dirs(library), true), (general_dirs(), false)];
    for (dirs, trust_names) in groups {
        for base in dirs {
            if !seen.insert(base.to_string_lossy().to_lowercase()) || !base.is_dir() {
                continue;
            }
            log::info!("[recomp-scan] scanning {}", base.display());
            for folder in folder_matcher::candidate_folders(&base) {
                match adopt_folder(db, &index, &folder, trust_names) {
                    Ok(true) => added += 1,
                    Ok(false) => {}
                    Err(reason) => log::info!("[recomp-scan] {}: {reason}", folder.display()),
                }
            }
        }
    }
    added
}

fn adopt_folder(
    db: &hydra_db::Db,
    index: &folder_matcher::Index,
    folder: &Path,
    trust_names: bool,
) -> Result<bool, String> {
    let folder_name = folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut hints = folder_matcher::folder_hints(folder);
    let marker = recomp::read_marker(folder);
    // a marker an earlier scan wrote (4.x guessed from names) proves
    // nothing in a shared folder: a PC game there was taken for a port
    if let Some(m) = &marker
        && (trust_names || m.asset_name != "recomplauncher")
    {
        hints.ids.insert(0, m.slug.clone());
    }
    let (item, strength) = index.find(&folder_name, &hints).ok_or("no catalog match")?;
    if strength == folder_matcher::Strength::Name && !trust_names {
        return Err(format!("name-only match {} in a shared folder", item.slug));
    }
    let known: Option<String> = db.get_in(keys::RECOMPILATION_INSTALLS, &item.slug);
    if let Some(dir) = known.as_deref()
        && recomp::read_marker(Path::new(dir)).is_some_and(|m| m.slug == item.slug)
    {
        return Ok(false);
    }
    let override_name = recomp::executable_override(&item.slug);
    let executable = recomp::find_executable(folder, &item.name, override_name.as_deref())
        .ok_or_else(|| format!("matched {} but no program", item.slug))?;
    let install = KnownInstall {
        id: item.slug.clone(),
        names: vec![item.name.clone()],
        folder: folder.to_path_buf(),
        executable: executable
            .strip_prefix(folder)
            .ok()
            .map(|p| p.to_string_lossy().into_owned()),
        version: marker.map(|m| m.version),
    };
    let catalog_one = Catalog {
        items: vec![item.clone()],
        ..Catalog::default()
    };
    adopt_one(db, &catalog_one, &install)
}

/// Undoes a folder adopted only because a program's name held a generic
/// port id (the first folder scan took `PokopiaLauncher.exe` for the
/// "launcher" port). RecompLauncher's own list is left alone.
fn undo_generic_matches(db: &hydra_db::Db, library: &launcher_library::Library) {
    let entries: Vec<(String, String)> =
        db.entries(keys::RECOMPILATION_INSTALLS).unwrap_or_default();
    for (slug, dir) in entries {
        if !folder_matcher::is_generic(&folder_matcher::normalize(&slug))
            || library
                .installs
                .iter()
                .any(|i| sanitize_slug(&i.id) == slug)
        {
            continue;
        }
        let folder = Path::new(&dir);
        let Some(marker) = recomp::read_marker(folder) else {
            continue;
        };
        let folder_name = folder
            .file_name()
            .map(|n| folder_matcher::normalize(&n.to_string_lossy()))
            .unwrap_or_default();
        if marker.asset_name != "recomplauncher" || folder_name == folder_matcher::normalize(&slug)
        {
            continue;
        }
        let _ = std::fs::remove_file(folder.join(".hydra-recompilation.json"));
        let _ = db.delete_in(keys::RECOMPILATION_INSTALLS, &slug);
        if let Some(r) = recomp::Ref::parse(&marker.object_id, &slug) {
            recomp::remove_disc(db, &r);
        }
        log::info!(
            "[recomp-scan] undid the generic match {slug} at {}",
            folder.display()
        );
    }
}

/// 4.x `ensureRecompilationLibraryEntry`: every installed catalog port gets
/// its game in the library (title, art, "PC Recompilation"), and its disc
/// in it. Neo only adds a port's disc to a game already there, and nothing
/// adds the game of an `ext_` port. Worker thread.
pub fn ensure_library_entries(db: &hydra_db::Db, catalog: &Catalog) {
    let installs: Vec<(String, String)> =
        db.entries(keys::RECOMPILATION_INSTALLS).unwrap_or_default();
    for (slug, dir) in installs {
        let folder = Path::new(&dir);
        let Some(marker) = recomp::read_marker(folder).filter(|m| m.slug == slug) else {
            continue;
        };
        if !hydra_recomp::is_catalog_object_id(&marker.object_id) {
            continue;
        }
        let Some(r) = recomp::Ref::parse(&marker.object_id, &slug) else {
            continue;
        };
        let item = catalog.find(&slug);
        let title = marker
            .name
            .clone()
            .or_else(|| item.map(|i| i.name.clone()))
            .unwrap_or_else(|| slug.clone());
        let icon = item
            .and_then(|i| i.icon_url.clone())
            .or_else(|| marker.icon_url.clone().flatten());
        if ensure_game(db, &marker.object_id, &title, icon.as_deref(), item) {
            log::info!("[recomp-scan] added {slug} to the library");
        }
        recomp::add_disc(db, &r, folder, &title, icon.as_deref());
    }
    if restore_art(db, catalog) > 0 {
        // the library may be on screen already
        crate::ui_thread::invoke(crate::shell::reload_library);
    }
}

/// The pictures of the library's ports, installed or not, where they are
/// missing: up to 5.0.8 a library sync emptied them. Returns how many.
fn restore_art(db: &hydra_db::Db, catalog: &Catalog) -> usize {
    use serde_json::{Map, Value};
    let mut restored = 0;
    let games: Vec<(String, Map<String, Value>)> = db.entries(keys::GAMES).unwrap_or_default();
    for (_, game) in games {
        let Some(object_id) = game.get("objectId").and_then(Value::as_str) else {
            continue;
        };
        if game.get("isDeleted").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let Some(item) = object_id
            .strip_prefix(hydra_recomp::OBJECT_ID_PREFIX)
            .and_then(|slug| catalog.find(slug))
        else {
            continue;
        };
        let assets: Option<Map<String, Value>> =
            db.get_in(keys::GAME_SHOP_ASSETS, &keys::game("launchbox", object_id));
        let has_cover = assets
            .as_ref()
            .and_then(|a| a.get("coverImageUrl"))
            .is_some_and(|url| !url.is_null());
        if has_cover || item.cover_url.is_none() {
            continue;
        }
        let title = game
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or(&item.name);
        fill_art(db, object_id, title, item.icon_url.as_deref(), Some(item));
        restored += 1;
    }
    restored
}

/// The port's shop art, only where there is none; its banner and its logo.
fn fill_art(
    db: &hydra_db::Db,
    object_id: &str,
    title: &str,
    icon: Option<&str>,
    item: Option<&hydra_recomp::model::CatalogItem>,
) -> (Option<String>, Option<String>) {
    use serde_json::{Map, Value, json};
    let key = keys::game("launchbox", object_id);
    let cover = item.and_then(|i| i.cover_url.clone());
    let hero = item
        .and_then(|i| i.hero_url.clone())
        .or_else(|| cover.clone());
    let logo = item.and_then(|i| i.logo_url.clone());
    let mut assets: Map<String, Value> =
        db.get_in(keys::GAME_SHOP_ASSETS, &key).unwrap_or_default();
    let mut fill = |field: &str, value: Option<String>| {
        if assets.get(field).is_none_or(Value::is_null)
            && let Some(value) = value
        {
            assets.insert(field.into(), json!(value));
        }
    };
    fill("iconUrl", icon.map(str::to_string));
    fill("coverImageUrl", cover.clone());
    fill("libraryImageUrl", cover);
    fill("libraryHeroImageUrl", hero.clone());
    fill("logoImageUrl", logo.clone());
    assets.insert("objectId".into(), json!(object_id));
    assets.insert("shop".into(), json!("launchbox"));
    assets.entry("title").or_insert_with(|| json!(title));
    let _ = db.put_in(keys::GAME_SHOP_ASSETS, &key, &assets);
    (hero, logo)
}

/// The game and its shop art; true when the game was added (or restored).
fn ensure_game(
    db: &hydra_db::Db,
    object_id: &str,
    title: &str,
    icon: Option<&str>,
    item: Option<&hydra_recomp::model::CatalogItem>,
) -> bool {
    use serde_json::{Map, Value, json};
    let key = keys::game("launchbox", object_id);
    let (hero, logo) = fill_art(db, object_id, title, icon, item);

    let existing: Option<Map<String, Value>> = db.get_in(keys::GAMES, &key);
    if existing
        .as_ref()
        .is_some_and(|g| g.get("isDeleted").and_then(Value::as_bool) != Some(true))
    {
        return false;
    }
    let mut game = existing.unwrap_or_default();
    game.insert("isDeleted".into(), json!(false));
    game.entry("title").or_insert_with(|| json!(title));
    game.entry("iconUrl").or_insert_with(|| json!(icon));
    game.entry("libraryHeroImageUrl")
        .or_insert_with(|| json!(hero));
    game.entry("logoImageUrl").or_insert_with(|| json!(logo));
    game.insert("objectId".into(), json!(object_id));
    game.insert("shop".into(), json!("launchbox"));
    game.entry("remoteId").or_insert(Value::Null);
    game.entry("playTimeInMilliseconds").or_insert(json!(0));
    game.entry("lastTimePlayed").or_insert(Value::Null);
    game.insert(
        "addedToLibraryAt".into(),
        json!(hydra_core::library_actions::now_iso()),
    );
    game.insert("platform".into(), json!("PC Recompilation"));
    game.insert("source".into(), json!("hydra"));
    db.put_in(keys::GAMES, &key, &game).is_ok()
}

/// After an install: the new port's game and disc, on a worker.
pub fn refresh_library_entries() {
    std::thread::spawn(|| {
        if let Some((catalog, _)) = hydra_recomp::fetch::shared() {
            ensure_library_entries(&crate::app::db(), &catalog);
        }
    });
}

/// The port's game in the library, with the catalog's artwork. Worker
/// thread.
pub(crate) fn add_catalog_item_to_library(
    db: &hydra_db::Db,
    api: &hydra_core::api::HydraApi,
    item: &hydra_recomp::model::CatalogItem,
) {
    let key = hydra_db::keys::game("launchbox", &item.object_id);
    let _ = hydra_core::library_actions::add_to_library(
        db,
        api,
        "launchbox",
        &item.object_id,
        &item.name,
        item.origin_name.as_deref(),
    );
    let _ = hydra_core::library_actions::update_game_record(db, &key, |game| {
        game.insert("title".into(), serde_json::json!(item.name));
        game.insert(
            "platform".into(),
            serde_json::json!(item.origin_name.as_deref().unwrap_or("Recomp")),
        );
        if let Some(url) = &item.icon_url {
            game.insert("iconUrl".into(), serde_json::json!(url));
        }
        if let Some(url) = item.cover_url.as_ref().or(item.hero_url.as_ref()) {
            game.insert("coverImageUrl".into(), serde_json::json!(url));
            game.insert("libraryImageUrl".into(), serde_json::json!(url));
        }
        if let Some(url) = item.hero_url.as_ref().or(item.cover_url.as_ref()) {
            game.insert("libraryHeroImageUrl".into(), serde_json::json!(url));
        }
        game.insert("recompCatalogSlug".into(), serde_json::json!(item.slug));
    });
}

/// "I already have it": the port installed in `path` becomes this app's.
/// False when no program is found there. Worker thread.
pub(crate) fn link_folder(
    h: &super::recompilation::Handles,
    item: &hydra_recomp::model::CatalogItem,
    path: &Path,
) -> bool {
    let Some(r) = recomp::Ref::parse(&item.object_id, &item.slug) else {
        return false;
    };
    if !path.is_dir() {
        return false;
    }
    let Some(program) = recomp::find_executable(path, &item.name, None) else {
        return false;
    };
    let marker = recomp::Marker {
        slug: item.slug.clone(),
        object_id: item.object_id.clone(),
        version: item.version.clone(),
        asset_name: recomp::LINKED_ASSET.into(),
        linked: true,
        executable_path: Some(program.to_string_lossy().into_owned()),
        installed_at: hydra_core::library_actions::now_iso(),
        name: Some(item.name.clone()),
        icon_url: Some(item.icon_url.clone()),
        verified: true,
        ..recomp::Marker::default()
    };
    if let Err(error) = recomp::write_marker(path, &marker) {
        log::warn!("[recomp-scan] link {}: {error}", item.slug);
        return false;
    }
    let _ = h.db.put_in(
        keys::RECOMPILATION_INSTALLS,
        &item.slug,
        &path.to_string_lossy().into_owned(),
    );
    add_catalog_item_to_library(&h.db, &h.api, item);
    recomp::add_disc(&h.db, &r, path, &item.name, item.icon_url.as_deref());
    true
}

/// Resolves `/recompilation/{object_id}/{slug}` for any library entry or `/game/...`
/// target that belongs to a PC Recompilation port.
pub fn recompilation_path_for_id(shop: &str, object_id: &str, title: &str) -> Option<String> {
    if object_id.is_empty() {
        return None;
    }
    let db = crate::app::db();
    let key = keys::game(shop, object_id);
    let game_obj = db.get_in::<serde_json::Map<String, serde_json::Value>>(keys::GAMES, &key);

    if let Some(slug) = game_obj
        .as_ref()
        .and_then(|g| g.get("discs"))
        .and_then(serde_json::Value::as_array)
        .and_then(|discs| {
            discs.iter().find_map(|d| {
                d.get("recompilationSlug")
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            })
        })
    {
        return Some(format!("/recompilation/{object_id}/{slug}"));
    }

    let is_recomp = object_id.starts_with("ext_")
        || game_obj
            .as_ref()
            .and_then(|g| g.get("platform"))
            .and_then(serde_json::Value::as_str)
            == Some("PC Recompilation");
    if !is_recomp {
        return None;
    }

    let dir = hydra_recomp::default_cache_dir();
    if let Some((catalog, _)) = hydra_recomp::fetch::shared_or_disk(&dir) {
        let title_slug = sanitize_slug(title);
        let obj_slug = sanitize_slug(object_id.trim_start_matches("ext_"));
        if let Some(item) = catalog
            .items
            .iter()
            .find(|i| i.object_id == object_id)
            .or_else(|| {
                catalog
                    .items
                    .iter()
                    .find(|i| !obj_slug.is_empty() && sanitize_slug(&i.slug) == obj_slug)
            })
            .or_else(|| {
                catalog.items.iter().find(|i| {
                    !title_slug.is_empty()
                        && (sanitize_slug(&i.name) == title_slug
                            || sanitize_slug(&i.game_title) == title_slug)
                })
            })
        {
            return Some(format!("/recompilation/{}/{}", item.object_id, item.slug));
        }
    }

    let fallback_slug = sanitize_slug(object_id.trim_start_matches("ext_"));
    if !fallback_slug.is_empty() {
        Some(format!("/recompilation/{object_id}/{fallback_slug}"))
    } else {
        None
    }
}

/// Undoes a port adopted in a shared folder (C:\\Games) on a guess: a
/// marker from an earlier scan, with nothing in the folder (its id files or
/// program names) to back it, and not in RecompLauncher's list. The 4.x
/// scan took the PC game Final Fantasy Resonance for "resonance-recomp".
/// The game's files stay; its marker, install entry, disc and library game
/// go.
fn undo_weak_adoptions(db: &hydra_db::Db, catalog: &Catalog, library: &launcher_library::Library) {
    let trusted: Vec<String> = launcher_dirs(library)
        .iter()
        .map(|d| d.to_string_lossy().to_lowercase())
        .collect();
    let index = folder_matcher::Index::new(&catalog.items);
    let entries: Vec<(String, String)> =
        db.entries(keys::RECOMPILATION_INSTALLS).unwrap_or_default();
    for (slug, dir) in entries {
        if library
            .installs
            .iter()
            .any(|i| sanitize_slug(&i.id) == slug)
        {
            continue;
        }
        let folder = Path::new(&dir);
        let Some(marker) = recomp::read_marker(folder) else {
            continue;
        };
        if marker.asset_name != "recomplauncher" {
            continue;
        }
        let parent = folder
            .parent()
            .map(|p| p.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if trusted.contains(&parent) {
            continue;
        }
        let folder_name = folder
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let hints = folder_matcher::folder_hints(folder);
        let backed = index
            .find(&folder_name, &hints)
            .is_some_and(|(item, strength)| {
                item.slug == slug && strength != folder_matcher::Strength::Name
            });
        if backed {
            continue;
        }
        let _ = std::fs::remove_file(folder.join(".hydra-recompilation.json"));
        let _ = db.delete_in(keys::RECOMPILATION_INSTALLS, &slug);
        if let Some(r) = recomp::Ref::parse(&marker.object_id, &slug) {
            recomp::remove_disc(db, &r);
        }
        let key = keys::game("launchbox", &marker.object_id);
        if let Some(mut game) =
            db.get_in::<serde_json::Map<String, serde_json::Value>>(keys::GAMES, &key)
        {
            game.insert("isDeleted".into(), serde_json::Value::Bool(true));
            let _ = db.put_in(keys::GAMES, &key, &game);
        }
        log::info!(
            "[recomp-scan] undid the guessed adoption {slug} at {}",
            folder.display()
        );
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn ports_without_a_picture_get_the_catalog_s_back() {
        let dir = std::env::temp_dir().join(format!("hydra-port-art-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = hydra_db::Db::open(&dir).unwrap();
        let game = |id: &str, deleted: bool, cover: Value| {
            let key = keys::game("launchbox", id);
            let game = json!({ "objectId": id, "title": "Mine", "isDeleted": deleted });
            db.put_in(keys::GAMES, &key, &game).unwrap();
            let assets = json!({ "coverImageUrl": cover, "title": "Mine" });
            db.put_in(keys::GAME_SHOP_ASSETS, &key, &assets).unwrap();
        };
        game("ext_longshot", false, Value::Null);
        game("ext_other", false, json!("https://own/cover.jpg"));
        game("ext_gone", true, Value::Null);
        game("123", false, Value::Null);
        let item = |slug: &str| hydra_recomp::model::CatalogItem {
            slug: slug.into(),
            name: slug.into(),
            cover_url: Some(format!("https://catalog/{slug}.jpg")),
            ..Default::default()
        };
        let catalog = Catalog {
            items: ["longshot", "other", "gone"].map(item).to_vec(),
            origins: Vec::new(),
            updated_at: None,
            offline: false,
        };
        assert_eq!(restore_art(&db, &catalog), 1);
        let cover = |id: &str| {
            let key = keys::game("launchbox", id);
            db.get_in::<Value>(keys::GAME_SHOP_ASSETS, &key).unwrap()["coverImageUrl"].clone()
        };
        assert_eq!(cover("ext_longshot"), "https://catalog/longshot.jpg");
        assert_eq!(cover("ext_other"), "https://own/cover.jpg");
        assert_eq!(cover("ext_gone"), Value::Null);
        assert_eq!(cover("123"), Value::Null);
        assert_eq!(restore_art(&db, &catalog), 0);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
