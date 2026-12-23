//! The two sites ports have their mods on, Thunderstore and GameBanana:
//! what they offer for a game, and the files to download. Both answer
//! without an account. Worker thread.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use serde_json::Value;

use crate::mods::Plan;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Store {
    Thunderstore,
    GameBanana,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Popular,
    Newest,
}

/// How many come at a time.
pub const PAGE: usize = 30;
const TTL: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub name: String,
    pub words: String,
    pub size: u64,
    pub url: String,
    pub md5: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// As in `mods::Note`
    pub id: String,
    pub name: String,
    pub author: String,
    pub words: String,
    pub version: String,
    pub picture: Option<String>,
    pub page: String,
    pub downloads: Option<u64>,
    pub likes: Option<u64>,
    /// RFC 3339, or empty
    pub updated: String,
    /// Known at once on Thunderstore, asked for on GameBanana
    pub files: Vec<File>,
    /// Thunderstore ids that have to come along
    pub needs: Vec<String>,
}

pub fn stores(plan: &Plan) -> Vec<Store> {
    [
        plan.thunderstore.as_ref().map(|_| Store::Thunderstore),
        plan.gamebanana.map(|_| Store::GameBanana),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn get(client: &Client, url: &str, query: &[(&str, &str)]) -> Result<Value, String> {
    let url = reqwest::Url::parse_with_params(url, query).map_err(|e| e.to_string())?;
    client
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .map_err(|e| e.to_string())
}

fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().trim().to_string()
}

fn https(url: &str) -> bool {
    url.starts_with("https://")
}

// ---- Thunderstore ---------------------------------------------------------

/// "Author-Name-1.2.3" without its version.
fn without_version(full: &str) -> String {
    full.rsplit_once('-').map_or(full, |(id, _)| id).to_string()
}

fn thunderstore_mod(package: &Value) -> Option<Found> {
    let shown = |key: &str| package[key].as_bool() != Some(true);
    let latest = package["versions"].as_array()?.first()?;
    let pack = package["categories"]
        .as_array()
        .is_some_and(|c| c.iter().any(|c| c.as_str() == Some("Modpacks")));
    if !shown("is_deprecated") || !shown("has_nsfw_content") || pack {
        return None;
    }
    let url = text(latest, "download_url");
    let name = text(package, "name");
    if !https(&url) || name.is_empty() {
        return None;
    }
    Some(Found {
        id: format!("ts:{}", text(package, "full_name")),
        name: name.replace('_', " "),
        author: text(package, "owner"),
        words: text(latest, "description"),
        version: text(latest, "version_number"),
        picture: Some(text(latest, "icon")).filter(|u| https(u)),
        page: text(package, "package_url"),
        downloads: package["versions"]
            .as_array()
            .map(|v| v.iter().filter_map(|v| v["downloads"].as_u64()).sum()),
        likes: package["rating_score"].as_u64(),
        updated: text(package, "date_updated"),
        files: vec![File {
            name: format!("{}.zip", text(latest, "full_name")),
            words: String::new(),
            size: latest["file_size"].as_u64().unwrap_or(0),
            url,
            md5: None,
        }],
        needs: latest["dependencies"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|d| format!("ts:{}", without_version(d)))
            .collect(),
    })
}

type Shelves = HashMap<String, (Instant, Arc<Vec<Found>>)>;

/// Everything a community has: one answer, kept half an hour.
pub fn thunderstore(client: &Client, community: &str) -> Result<Arc<Vec<Found>>, String> {
    static KEPT: Mutex<Option<Shelves>> = Mutex::new(None);
    let kept = || KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, found)) = kept().get_or_insert_default().get(community)
        && at.elapsed() < TTL
    {
        return Ok(found.clone());
    }
    let url = format!("https://thunderstore.io/c/{community}/api/v1/package/");
    let answer = get(client, &url, &[])?;
    let found: Vec<Found> = answer
        .as_array()
        .ok_or("not a list")?
        .iter()
        .filter_map(thunderstore_mod)
        .collect();
    let found = Arc::new(found);
    kept()
        .get_or_insert_default()
        .insert(community.into(), (Instant::now(), found.clone()));
    Ok(found)
}

// ---- GameBanana -----------------------------------------------------------

const GAMEBANANA: &str = "https://gamebanana.com/apiv11";

fn date(seconds: Option<i64>) -> String {
    seconds
        .and_then(|s| chrono::DateTime::from_timestamp(s, 0))
        .map(|d| d.to_rfc3339())
        .unwrap_or_default()
}

fn gamebanana_mod(record: &Value) -> Option<Found> {
    let hidden = text(record, "_sInitialVisibility");
    if record["_sModelName"] != "Mod"
        || record["_bHasFiles"].as_bool() == Some(false)
        || record["_bIsObsolete"].as_bool() == Some(true)
        || !(hidden.is_empty() || hidden == "show")
    {
        return None;
    }
    let picture = record
        .pointer("/_aPreviewMedia/_aImages/0")
        .and_then(|image| {
            let file = [("_sFile530"), ("_sFile220"), ("_sFile")]
                .into_iter()
                .find_map(|key| image[key].as_str())?;
            Some(format!("{}/{file}", image["_sBaseUrl"].as_str()?))
        });
    let changed = record["_tsDateUpdated"]
        .as_i64()
        .filter(|d| *d > 0)
        .or_else(|| record["_tsDateAdded"].as_i64());
    Some(Found {
        id: format!("gb:{}", record["_idRow"].as_u64()?),
        name: text(record, "_sName"),
        author: text(&record["_aSubmitter"], "_sName"),
        words: String::new(),
        version: text(record, "_sVersion"),
        picture: picture.filter(|u| https(u)),
        page: text(record, "_sProfileUrl"),
        downloads: None,
        likes: record["_nLikeCount"].as_u64(),
        updated: date(changed),
        files: Vec::new(),
        needs: Vec::new(),
    })
}

fn gamebanana(
    client: &Client,
    game: u64,
    sort: Sort,
    search: &str,
    page: usize,
) -> Result<(Vec<Found>, bool), String> {
    let (game, page) = (game.to_string(), (page + 1).to_string());
    let answer = if search.is_empty() {
        get(
            client,
            &format!("{GAMEBANANA}/Mod/Index"),
            &[
                ("_nPage", &page),
                ("_nPerpage", &PAGE.to_string()),
                ("_aFilters[Generic_Game]", &game),
                (
                    "_sSort",
                    match sort {
                        Sort::Popular => "Generic_MostDownloaded",
                        Sort::Newest => "Generic_LatestUpdated",
                    },
                ),
            ],
        )?
    } else {
        get(
            client,
            &format!("{GAMEBANANA}/Util/Search/Results"),
            &[
                ("_sModelName", "Mod"),
                ("_sSearchString", search),
                ("_idGameRow", &game),
                ("_nPage", &page),
            ],
        )?
    };
    let records = answer["_aRecords"].as_array().ok_or("no list")?;
    let more = answer.pointer("/_aMetadata/_bIsComplete") == Some(&Value::Bool(false))
        && !records.is_empty();
    Ok((records.iter().filter_map(gamebanana_mod).collect(), more))
}

fn gamebanana_files(answer: &Value) -> Vec<File> {
    answer["_aFiles"]
        .as_array()
        .into_iter()
        .flatten()
        // only what the site has checked
        .filter(|f| {
            f["_sAvResult"] == "clean"
                && f["_sAnalysisResult"] == "ok"
                && f["_bIsArchived"].as_bool() != Some(true)
        })
        .filter_map(|f| {
            let url = text(f, "_sDownloadUrl");
            https(&url).then(|| File {
                name: text(f, "_sFile"),
                words: text(f, "_sDescription"),
                size: f["_nFilesize"].as_u64().unwrap_or(0),
                url,
                md5: f["_sMd5Checksum"].as_str().map(str::to_lowercase),
            })
        })
        .collect()
}

// ---- both -----------------------------------------------------------------

/// One page of what `store` has for the port, and whether more follow.
pub fn browse(
    client: &Client,
    plan: &Plan,
    store: Store,
    sort: Sort,
    search: &str,
    page: usize,
) -> Result<(Vec<Found>, bool), String> {
    let search = search.trim();
    match store {
        Store::GameBanana => {
            let game = plan.gamebanana.ok_or("no page")?;
            // the site wants two letters
            let search = if search.chars().count() < 2 {
                ""
            } else {
                search
            };
            gamebanana(client, game, sort, search, page)
        }
        Store::Thunderstore => {
            let all = thunderstore(client, plan.thunderstore.as_deref().ok_or("no page")?)?;
            let wanted = search.to_lowercase();
            let mut found: Vec<&Found> = all
                .iter()
                .filter(|m| {
                    wanted.is_empty()
                        || m.name.to_lowercase().contains(&wanted)
                        || m.words.to_lowercase().contains(&wanted)
                        || m.author.to_lowercase().contains(&wanted)
                })
                .collect();
            match sort {
                Sort::Popular => found.sort_by_key(|m| std::cmp::Reverse(m.downloads)),
                Sort::Newest => found.sort_by(|a, b| b.updated.cmp(&a.updated)),
            }
            let more = found.len() > (page + 1) * PAGE;
            let shown = found.into_iter().skip(page * PAGE).take(PAGE);
            Ok((shown.cloned().collect(), more))
        }
    }
}

/// The files of a mod.
pub fn files(client: &Client, found: &Found) -> Result<Vec<File>, String> {
    let Some(id) = found.id.strip_prefix("gb:") else {
        return Ok(found.files.clone());
    };
    let answer = get(client, &format!("{GAMEBANANA}/Mod/{id}/DownloadPage"), &[])?;
    Ok(gamebanana_files(&answer))
}

/// Downloads `file` into `dir`, and checks it when the site gives its sum.
pub fn download(
    client: &Client,
    file: &File,
    dir: &std::path::Path,
    progress: &dyn Fn(f32),
) -> Result<std::path::PathBuf, String> {
    use md5::Digest;
    use std::io::{Read, Write};
    let name = file.name.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = name
        .chars()
        .map(|c| {
            if "<>:\"|?*".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    if name.trim_matches(['.', ' ']).is_empty() {
        return Err("no name".into());
    }
    let mut answer = client
        .get(&file.url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let total = answer.content_length().unwrap_or(file.size).max(1);
    let path = dir.join(name);
    let mut out = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    let mut sum = md5::Md5::new();
    let mut buffer = vec![0u8; 128 * 1024];
    let mut done = 0u64;
    loop {
        let read = answer.read(&mut buffer).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        out.write_all(&buffer[..read]).map_err(|e| e.to_string())?;
        sum.update(&buffer[..read]);
        done += read as u64;
        progress((done as f32 / total as f32).min(1.));
    }
    out.flush().map_err(|e| e.to_string())?;
    if let Some(wanted) = &file.md5 {
        let got: String = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if &got != wanted {
            return Err(format!("damaged: {got}, not {wanted}"));
        }
    }
    Ok(path)
}

/// `found` and what it can't do without, the needed first.
pub fn with_needs(all: &[Found], found: &Found) -> Vec<Found> {
    fn add(all: &[Found], found: &Found, out: &mut Vec<Found>, depth: usize) {
        if depth > 8 || out.iter().any(|m| m.id == found.id) {
            return;
        }
        for need in &found.needs {
            if let Some(need) = all.iter().find(|m| &m.id == need)
                && need.id != found.id
            {
                add(all, need, out, depth + 1);
            }
        }
        if !out.iter().any(|m| m.id == found.id) {
            out.push(found.clone());
        }
    }
    let mut out = Vec::new();
    add(all, found, &mut out, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn thunderstore_packages_and_their_needs() {
        let package = |name: &str, needs: Value| {
            json!({ "name": name, "full_name": format!("Me-{name}"), "owner": "Me",
                "package_url": "https://x/p", "date_updated": "2026-01-02T00:00:00Z",
                "categories": ["Mods"], "rating_score": 3,
                "versions": [
                    { "full_name": format!("Me-{name}-1.1.0"), "version_number": "1.1.0",
                      "description": "d", "icon": "https://x/i.png", "downloads": 5,
                      "download_url": "https://x/d", "dependencies": needs, "file_size": 9 },
                    { "downloads": 7 }] })
        };
        let base = thunderstore_mod(&package("Base_Lib", json!([]))).unwrap();
        assert_eq!((base.name.as_str(), base.downloads), ("Base Lib", Some(12)));
        // a loop between two mods ends
        let loops = json!(["Me-Base_Lib-1.0.0", "Me-Top-1.0.0", "Gone-Away-2.0.0"]);
        let top = thunderstore_mod(&package("Top", loops)).unwrap();
        let ids: Vec<_> = with_needs(&[base, top.clone()], &top)
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(ids, ["ts:Me-Base_Lib", "ts:Me-Top"]);
        let mut old = package("Old", json!([]));
        old["is_deprecated"] = json!(true);
        assert_eq!(thunderstore_mod(&old), None);
    }

    #[test]
    fn gamebanana_shows_what_is_checked() {
        let record = json!({ "_idRow": 5, "_sModelName": "Mod", "_sName": "A",
            "_sProfileUrl": "https://gamebanana.com/mods/5", "_bHasFiles": true,
            "_sInitialVisibility": "show", "_tsDateAdded": 1741525517,
            "_aSubmitter": { "_sName": "Z" }, "_nLikeCount": 4,
            "_aPreviewMedia": { "_aImages": [
                { "_sBaseUrl": "https://i/m", "_sFile": "a.jpg", "_sFile220": "220_a.jpg" }] } });
        let found = gamebanana_mod(&record).unwrap();
        assert_eq!(found.picture.as_deref(), Some("https://i/m/220_a.jpg"));
        assert!(found.updated.starts_with("2025-03-09"));
        let mut adult = record.clone();
        adult["_sInitialVisibility"] = json!("warn");
        assert_eq!(gamebanana_mod(&adult), None);
        let file = |av: &str| {
            json!({ "_sFile": "a.7z", "_nFilesize": 3, "_sAvResult": av, "_sAnalysisResult": "ok",
                "_sDownloadUrl": "https://gamebanana.com/dl/1", "_sMd5Checksum": "AB" })
        };
        let files = gamebanana_files(&json!({ "_aFiles": [file("clean"), file("infected")] }));
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].md5.as_deref(), Some("ab"));
    }

    /// The two sites as they are today: `cargo test -p hydra-recomp -- --ignored sites`.
    #[test]
    #[ignore]
    fn the_sites_answer() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = Client::builder()
            .user_agent("Marelle")
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap();
        let mods = json!({ "loader": "nrm", "data": "x",
            "stores": { "thunderstore": "starfox-64-recompiled", "gamebanana": 16121 } });
        let plan = Plan::read(Some(&mods), None).unwrap();
        for store in stores(&plan) {
            for sort in [Sort::Popular, Sort::Newest] {
                let (found, _) = browse(&client, &plan, store, sort, "", 0).unwrap();
                assert!(!found.is_empty(), "{store:?} {sort:?}");
                // the newest may still wait for the site's check
                let any = found
                    .iter()
                    .take(6)
                    .any(|m| !files(&client, m).unwrap().is_empty());
                assert!(any, "{store:?} {sort:?}: no file");
            }
        }
        let (found, _) =
            browse(&client, &plan, Store::GameBanana, Sort::Popular, "link", 0).unwrap();
        assert!(!found.is_empty());
    }
}
