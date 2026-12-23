//! The PC emulators the app knows how to install, listed next to the ports
//! with the date of their last release. RecompLauncher's PC catalog has
//! none, so the names are here and the dates come from GitHub (kept on disk
//! for [`TTL`]). Blocking: call it from a worker thread.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::fetch::{now_secs, read_json, write_json};
use crate::model::{Catalog, CatalogItem};

pub const TTL: Duration = Duration::from_secs(6 * 60 * 60);
const API: &str = "https://api.github.com/repos";
const FILE: &str = "emulators.json";

struct Known {
    /// The app's id for it (`/emulators?system=<system>`).
    system: &'static str,
    name: &'static str,
    origin: Option<&'static str>,
    console: &'static str,
    repo: &'static str,
    /// The release to look at; `None`: the project only has tags.
    release: Option<&'static str>,
}

const KNOWN: [Known; 7] = [
    Known {
        system: "ps1",
        name: "DuckStation",
        origin: Some("ps1"),
        console: "PlayStation",
        repo: "stenzek/duckstation",
        release: Some("tags/latest"),
    },
    Known {
        system: "ps2",
        name: "PCSX2",
        origin: Some("ps2"),
        console: "PlayStation 2",
        repo: "PCSX2/pcsx2",
        release: Some("latest"),
    },
    Known {
        system: "ps3",
        name: "RPCS3",
        origin: Some("ps3"),
        console: "PlayStation 3",
        repo: "RPCS3/rpcs3-binaries-win",
        release: Some("latest"),
    },
    Known {
        system: "ps4",
        name: "shadPS4",
        origin: Some("ps4"),
        console: "PlayStation 4",
        repo: "shadps4-emu/shadPS4",
        release: Some("latest"),
    },
    Known {
        system: "psp",
        name: "PPSSPP",
        origin: Some("psp"),
        console: "PSP",
        repo: "hrydgard/ppsspp",
        release: Some("latest"),
    },
    Known {
        system: "dolphin",
        name: "Dolphin",
        origin: Some("gc"),
        console: "GameCube, Wii",
        repo: "dolphin-emu/dolphin",
        release: None,
    },
    Known {
        system: "retroarch",
        name: "RetroArch",
        origin: None,
        console: "NES, SNES, N64, GB, GBA",
        repo: "libretro/RetroArch",
        release: Some("latest"),
    },
];

/// An emulator's slug in the lists: never a port's, their ids have no `:`.
pub fn slug(system: &str) -> String {
    format!("emulator:{system}")
}

/// The last release of an emulator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub system: String,
    pub version: String,
    pub released_at: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Cache {
    fetched_at: u64,
    releases: Vec<Release>,
}

/// The releases kept on disk, and whether they are due for a refresh.
pub fn load_disk(cache_dir: &Path) -> (Vec<Release>, bool) {
    let cache: Cache = read_json(&cache_dir.join(FILE)).unwrap_or_default();
    let stale = now_secs().saturating_sub(cache.fetched_at) >= TTL.as_secs();
    (cache.releases, stale)
}

/// Asks GitHub again. An emulator that doesn't answer keeps what was known.
pub fn refresh(client: &reqwest::blocking::Client, cache_dir: &Path) -> Vec<Release> {
    let known = load_disk(cache_dir).0;
    let fresh: Vec<Option<Release>> = std::thread::scope(|scope| {
        let jobs: Vec<_> = KNOWN
            .iter()
            .map(|emulator| scope.spawn(move || last_release(client, emulator)))
            .collect();
        jobs.into_iter()
            .map(|job| job.join().ok().flatten())
            .collect()
    });
    let answered = fresh.iter().any(Option::is_some);
    let releases: Vec<Release> = KNOWN
        .iter()
        .zip(fresh)
        .filter_map(|(emulator, release)| {
            release.or_else(|| known.iter().find(|r| r.system == emulator.system).cloned())
        })
        .collect();
    if answered {
        let cache = Cache {
            fetched_at: now_secs(),
            releases: releases.clone(),
        };
        if let Err(error) = write_json(&cache_dir.join(FILE), &cache) {
            log::warn!("[recomp-catalog] emulators cache write failed: {error}");
        }
    }
    releases
}

fn get(client: &reqwest::blocking::Client, url: &str) -> Option<Value> {
    client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "Marelle")
        .timeout(Duration::from_secs(15))
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .map_err(|error| log::warn!("[recomp-catalog] {url} failed: {error}"))
        .ok()
}

fn last_release(client: &reqwest::blocking::Client, emulator: &Known) -> Option<Release> {
    let repo = emulator.repo;
    let text = |v: &Value| v.as_str().map(str::to_string);
    let (version, released_at) = match emulator.release {
        Some(which) => {
            let release = get(client, &format!("{API}/{repo}/releases/{which}"))?;
            (
                text(&release["tag_name"]).unwrap_or_default(),
                text(&release["published_at"])?,
            )
        }
        None => {
            let tags = get(client, &format!("{API}/{repo}/tags?per_page=30"))?;
            let names = tags.as_array()?.iter().filter_map(|t| t["name"].as_str());
            let tag = newest_tag(names)?.to_string();
            let commit = get(client, &format!("{API}/{repo}/commits/{tag}"))?;
            let date = text(&commit["commit"]["committer"]["date"])?;
            (tag, date)
        }
    };
    Some(Release {
        system: emulator.system.into(),
        version,
        released_at,
    })
}

/// The newest of Dolphin's tags: "2609", then its fixes "2609a", "2609b".
pub(crate) fn newest_tag<'a>(names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    names
        .filter(|name| {
            let digits = name.bytes().take_while(u8::is_ascii_digit).count();
            digits == 4 && name.len() <= 5 && name.bytes().skip(4).all(|b| b.is_ascii_lowercase())
        })
        .max()
}

/// The catalog with the emulators after its ports.
pub fn join(catalog: &Catalog, releases: &[Release]) -> Arc<Catalog> {
    let mut all = catalog.clone();
    all.items.extend(KNOWN.iter().map(|emulator| {
        let release = releases.iter().find(|r| r.system == emulator.system);
        CatalogItem {
            id: slug(emulator.system),
            slug: slug(emulator.system),
            object_id: String::new(),
            emulator: Some(emulator.system.into()),
            name: emulator.name.into(),
            game_title: emulator.console.into(),
            origin: emulator.origin.map(str::to_string),
            origin_name: Some(emulator.console.into()),
            repo: emulator.repo.into(),
            version: release.map(|r| r.version.clone()).unwrap_or_default(),
            released_at: release.map(|r| r.released_at.clone()).unwrap_or_default(),
            author: emulator.name.into(),
            systems: vec![crate::release::current_os()],
            tags: ["Emulator", "Émulateur"].map(String::from).to_vec(),
            ..CatalogItem::default()
        }
    }));
    Arc::new(all)
}
