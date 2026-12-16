//! Download the catalog (main + web), with a one-hour disk cache and offline fallback.
//! Blocking: call it from a worker thread.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::model::{Catalog, RawCatalog, merge, parse};

pub const CATALOG_URL: &str = "https://recomplauncher.com/pc-catalog.json";
pub const WEB_CATALOG_URL: &str = "https://recomplauncher.com/pc-catalog-web.json";
pub const CATALOG_TTL: Duration = Duration::from_secs(60 * 60);

#[derive(Debug, Default, Serialize, Deserialize)]
struct CacheMeta {
    fetched_at: u64,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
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
        && now_secs().saturating_sub(meta.fetched_at) < CATALOG_TTL.as_secs() {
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
            },
        )
    }) {
        log::warn!("[recomp-catalog] cache write failed: {error}");
    }
    Ok(parse(&merged, false))
}
