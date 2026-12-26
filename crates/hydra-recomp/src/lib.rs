//! Dev-OS fork: RecompLauncher's PC-port catalog ("recompilations").
//!
//! Port of the Electron 4.x fork (`src/main/services/recomp-catalog`,
//! `src/shared/recomp-catalog-filters.ts`). Kept in its own crate so upstream
//! Neo merges stay easy.
//!
//! - [`model`]: raw `pc-catalog.json` types, parsing and merge.
//! - [`filters`]: feature buckets, status, "new" and "update available".
//! - [`query`]: filters, counts, sort and paging for the catalog page.
//! - [`fetch`]: download with disk cache and offline fallback.
//! - [`own_launcher`]: the game version a port's own launcher has built.
//! - [`setup`]: the step that builds a port's game, and when to run it again.
//! - [`emulators`]: the PC emulators listed next to the ports.

pub mod emulators;
pub mod fetch;
pub mod filters;
pub mod folder_matcher;
pub mod hosts;
pub mod launcher_library;
pub mod manifest;
pub mod mod_stores;
pub mod model;
pub mod mods;
pub mod own_launcher;
pub mod query;

pub mod release;
pub mod setup;
#[cfg(test)]
mod tests;

/// Object ids of catalog ports: `ext_<slug>`.
pub const OBJECT_ID_PREFIX: &str = "ext_";

pub fn is_catalog_object_id(object_id: &str) -> bool {
    object_id
        .strip_prefix(OBJECT_ID_PREFIX)
        .is_some_and(|slug| !slug.is_empty())
}

/// Where the catalog is cached between runs.
pub fn default_cache_dir() -> std::path::PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("hydra")
        .join("recomp-catalog")
}

/// A catalog port's install file, with its display name and icon.
pub struct CatalogRelease {
    pub file: release::ReleaseFile,
    pub name: String,
    pub icon_url: Option<String>,
    /// The port's own launcher, which keeps itself and the game up to date
    pub own_launcher: bool,
}

/// The hook `hydra-emulators` calls for `ext_` ports. Blocking.
pub fn catalog_release(
    client: &reqwest::blocking::Client,
    slug: &str,
) -> Result<CatalogRelease, String> {
    let catalog = fetch::load_catalog(client, &default_cache_dir(), false)?;
    let item = catalog.find(slug).ok_or("not_in_catalog")?;
    Ok(CatalogRelease {
        file: release::fetch(client, item)?,
        name: item.name.clone(),
        icon_url: item.icon_url.clone(),
        own_launcher: item.own_launcher,
    })
}
