//! Download the catalog (main + web), with a one-hour disk cache and offline fallback.
//! Blocking: call it from a worker thread.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::model::{Catalog, RawCatalog, merge, parse};

pub const CATALOG_URL: &str = "https://recomplauncher.com/pc-catalog.json";
pub const WEB_CATALOG_URL: &str = "https://recomplauncher.com/pc-catalog-web.json";
pub const CATALOG_TTL: Duration = Duration::from_secs(60 * 60);

/// What the kept catalog holds. Raise it when [`RawCatalog`] keeps more of
/// the published file: a copy written before that is then out of date.
const SHAPE: u32 = 2;

#[derive(Debug, Default, Serialize, Deserialize)]
struct CacheMeta {
    fetched_at: u64,
    #[serde(default)]
    shape: u32,
}

impl CacheMeta {
    fn fresh(&self) -> bool {
        self.shape == SHAPE && now_secs().saturating_sub(self.fetched_at) < CATALOG_TTL.as_secs()
    }
}

pub(crate) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub(crate) fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

pub(crate) fn write_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec(value)?)?;
    std::fs::rename(tmp, path)
}

fn download(client: &reqwest::blocking::Client, url: &str) -> Option<RawCatalog> {
    match client
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
    {
        Ok(raw) => Some(raw),
        Err(error) => {
            log::warn!("[recomp-catalog] {url} failed: {error}");
            None
        }
    }
}

/// `cache_dir` is where `pc-catalog.json` is kept (e.g. `<data>/recomp-catalog`).
pub fn load_catalog(
    client: &reqwest::blocking::Client,
    cache_dir: &Path,
    force_refresh: bool,
) -> Result<Catalog, String> {
    let catalog_file: PathBuf = cache_dir.join("pc-catalog.json");
    let meta_file = cache_dir.join("pc-catalog.meta.json");
    let disk: Option<RawCatalog> = read_json(&catalog_file);
    let meta: Option<CacheMeta> = read_json(&meta_file);

    if let (false, Some(raw), Some(meta)) = (force_refresh, &disk, &meta)
        && meta.fresh()
    {
        return Ok(parse(raw, false));
    }

    let primary = download(client, CATALOG_URL);
    let web = download(client, WEB_CATALOG_URL);
    if primary.is_none() && web.is_none() {
        return match disk {
            Some(raw) => {
                log::warn!("[recomp-catalog] offline, using the cached catalog");
                Ok(parse(&raw, true))
            }
            None => Err("RecompLauncher catalog unavailable".into()),
        };
    }

    let merged = merge(primary, web);
    if let Err(error) = write_json(&catalog_file, &merged).and_then(|_| {
        write_json(
            &meta_file,
            &CacheMeta {
                fetched_at: now_secs(),
                shape: SHAPE,
            },
        )
    }) {
        log::warn!("[recomp-catalog] cache write failed: {error}");
    }
    Ok(parse(&merged, false))
}

/// The cached catalog on disk, whatever its age, and whether it is older
/// than [`CATALOG_TTL`]. Fast: no network.
pub fn load_disk(cache_dir: &Path) -> Option<(Catalog, bool)> {
    let raw: RawCatalog = read_json(&cache_dir.join("pc-catalog.json"))?;
    let meta: Option<CacheMeta> = read_json(&cache_dir.join("pc-catalog.meta.json"));
    let stale = !meta.is_some_and(|m| m.fresh());
    Some((parse(&raw, false), stale))
}

/// The catalog the whole app shares (loaded once, refreshed in place).
fn shared_slot() -> &'static std::sync::Mutex<Option<(std::sync::Arc<Catalog>, bool)>> {
    static SLOT: std::sync::OnceLock<std::sync::Mutex<Option<(std::sync::Arc<Catalog>, bool)>>> =
        std::sync::OnceLock::new();
    SLOT.get_or_init(Default::default)
}

/// The shared catalog and whether it is stale.
pub fn shared() -> Option<(std::sync::Arc<Catalog>, bool)> {
    shared_slot().lock().ok()?.clone()
}

pub fn set_shared(catalog: std::sync::Arc<Catalog>, stale: bool) {
    if let Ok(mut slot) = shared_slot().lock() {
        *slot = Some((catalog, stale));
    }
}

/// The shared catalog, from memory or disk; `None` when neither has one.
/// Blocking (disk): worker thread.
pub fn shared_or_disk(cache_dir: &Path) -> Option<(std::sync::Arc<Catalog>, bool)> {
    if let Some(found) = shared() {
        return Some(found);
    }
    let t = std::time::Instant::now();
    let (catalog, stale) = load_disk(cache_dir)?;
    log::info!(
        "[recomp-catalog] disk cache read in {:?} ({} ports)",
        t.elapsed(),
        catalog.items.len()
    );
    let catalog = std::sync::Arc::new(catalog);
    set_shared(catalog.clone(), stale);
    Some((catalog, stale))
}

/// Downloads the catalog now and shares it. Blocking: worker thread.
pub fn refresh_shared(
    client: &reqwest::blocking::Client,
    cache_dir: &Path,
) -> Result<std::sync::Arc<Catalog>, String> {
    let t = std::time::Instant::now();
    let catalog = std::sync::Arc::new(load_catalog(client, cache_dir, true)?);
    log::info!(
        "[recomp-catalog] downloaded in {:?} ({} ports)",
        t.elapsed(),
        catalog.items.len()
    );
    set_shared(catalog.clone(), catalog.offline);
    Ok(catalog)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_written_by_an_older_version_is_out_of_date() {
        let now = now_secs();
        let kept = |text: String| serde_json::from_str::<CacheMeta>(&text).unwrap().fresh();
        assert!(!kept(format!(r#"{{"fetched_at":{now}}}"#)));
        assert!(kept(format!(r#"{{"fetched_at":{now},"shape":{SHAPE}}}"#)));
        assert!(!kept(format!(
            r#"{{"fetched_at":{},"shape":{SHAPE}}}"#,
            now - 3600
        )));
    }
}
