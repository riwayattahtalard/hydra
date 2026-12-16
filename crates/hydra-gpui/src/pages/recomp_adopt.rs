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
    added += scan_folders(&db, catalog, &library);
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
            executable_path: Some(executable.to_string_lossy().into_owned()),
            installed_at: hydra_core::library_actions::now_iso(),
            name: Some(name.clone()),
            icon_url: Some(item.icon_url.clone()),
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
    if let Some(m) = &marker {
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
