//! Dev-OS fork: the games RecompLauncher already installed show up as
//! installed catalog ports (their install marker, the installs list and the
//! library disc), as in the 4.x fork. Every decision is logged with
//! `[recomp-scan]`.

use std::path::Path;

use hydra_db::keys;
use hydra_emulators::recompilation as recomp;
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
