//! The release file to install for a catalog port: the latest GitHub release
//! of its repo, and the asset for this OS (catalog pattern first, then a guess
//! from the file name). Same rules as 4.x `mapGitHubAssets`.

use regex::Regex;
use serde::Deserialize;

use crate::model::{CatalogItem, RecompOs};

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubAsset {
    pub name: String,
    #[serde(default)]
    pub size: u64,
    pub browser_download_url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubRelease {
    pub tag_name: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub assets: Vec<GitHubAsset>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReleaseFile {
    pub version: String,
    pub tag: String,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: u64,
}

pub fn current_os() -> RecompOs {
    if cfg!(target_os = "windows") {
        RecompOs::Windows
    } else if cfg!(target_os = "macos") {
        RecompOs::Macos
    } else {
        RecompOs::Linux
    }
}

fn os_key(os: &RecompOs) -> &'static str {
    match os {
        RecompOs::Windows => "windows",
        RecompOs::Linux => "linux",
        RecompOs::Macos => "macos",
    }
}

/// Glob (`*`, `?`) match, case-insensitive, on the whole name.
pub fn match_asset_pattern(pattern: &str, file_name: &str) -> bool {
    let mut re = String::from("(?i)^");
    for ch in pattern.chars() {
        match ch {
            '*' => re.push_str(".*"),
            '?' => re.push('.'),
            c => re.push_str(&regex::escape(&c.to_string())),
        }
    }
    re.push('$');
    Regex::new(&re).is_ok_and(|r| r.is_match(file_name))
}

pub fn infer_asset_os(file_name: &str) -> Option<RecompOs> {
    let lower = file_name.to_lowercase();
    let any = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
    if any(&["win32", "win64", "windows", "msvc"]) || lower.ends_with(".exe") {
        Some(RecompOs::Windows)
    } else if any(&["linux", "appimage", "ubuntu"]) {
        Some(RecompOs::Linux)
    } else if any(&["macos", "darwin", "osx", "apple"]) || lower.ends_with(".dmg") {
        Some(RecompOs::Macos)
    } else {
        None
    }
}

pub fn is_usable_asset(file_name: &str) -> bool {
    let lower = file_name.to_lowercase();
    let ignored = [
        "debug",
        "symbols",
        ".pdb",
        "source",
        ".sha256",
        ".sig",
        ".asc",
        ".blockmap",
    ];
    let installable = [
        ".zip",
        ".7z",
        ".rar",
        ".tar.gz",
        ".tar.xz",
        ".tar.zst",
        ".tgz",
        ".appimage",
        ".dmg",
        ".exe",
    ];
    !ignored.iter().any(|s| lower.ends_with(s)) && installable.iter().any(|s| lower.ends_with(s))
}

/// Debug symbols, sources and checksums: never the game.
fn is_side_file(file_name: &str) -> bool {
    let lower = file_name.to_lowercase();
    [
        "pdb",
        "debug",
        "symbols",
        "dbgsym",
        "source",
        "src.",
        "sha256",
        ".sig",
        ".asc",
        ".blockmap",
    ]
    .iter()
    .any(|n| lower.contains(n))
}

/// The CPU a file is built for, from its name.
fn asset_arch(file_name: &str) -> Option<&'static str> {
    let lower = file_name.to_lowercase();
    if lower.contains("arm64") || lower.contains("aarch64") {
        Some("arm64")
    } else if ["x64", "x86_64", "amd64", "win64"]
        .iter()
        .any(|n| lower.contains(n))
    {
        Some("x64")
    } else if ["x86", "win32", "i686", "i386"]
        .iter()
        .any(|n| lower.contains(n))
    {
        Some("x86")
    } else {
        None
    }
}

fn host_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    }
}

/// Higher is better; `None`: this PC can't run it.
fn asset_score(file_name: &str) -> Option<i32> {
    let arch = asset_arch(file_name);
    let host = host_arch();
    let mut score = match arch {
        Some(a) if a == host => 3,
        None => 2,
        // 32-bit x86 runs on x64 Windows
        Some("x86") if host == "x64" => 1,
        Some(_) => return None,
    };
    let lower = file_name.to_lowercase();
    if lower.contains("installer") || lower.contains("setup") {
        score -= 2;
    }
    if lower.contains("portable") {
        score += 1;
    }
    Some(score)
}

pub fn pick_asset<'a>(
    item: &CatalogItem,
    assets: &'a [GitHubAsset],
    os: &RecompOs,
) -> Option<&'a GitHubAsset> {
    let candidates = |filter: &dyn Fn(&GitHubAsset) -> bool| {
        assets
            .iter()
            .filter(|a| !is_side_file(&a.name) && filter(a))
            .filter_map(|a| asset_score(&a.name).map(|score| (score, a)))
            // first of the best: `max_by_key` keeps the last of equals
            .fold(
                None::<(i32, &'a GitHubAsset)>,
                |best, (score, a)| match best {
                    Some((b, _)) if b >= score => best,
                    _ => Some((score, a)),
                },
            )
            .map(|(_, a)| a)
    };
    if let Some(pattern) = item.assets.get(os_key(os))
        && let Some(found) = candidates(&|a| match_asset_pattern(pattern, &a.name))
    {
        return Some(found);
    }
    candidates(&|a| is_usable_asset(&a.name) && infer_asset_os(&a.name).as_ref() == Some(os))
}

/// `owner/name` only: GitHub is the host the Rust port handles for now.
fn github_repo(repo: &str) -> Option<&str> {
    let repo = repo
        .trim()
        .trim_start_matches("https://github.com/")
        .trim_end_matches('/')
        .trim_end_matches(".git");
    let mut parts = repo.split('/');
    let ok = matches!((parts.next(), parts.next(), parts.next()), (Some(a), Some(b), None) if !a.is_empty() && !b.is_empty());
    ok.then_some(repo)
}

pub fn select(
    item: &CatalogItem,
    releases: &[GitHubRelease],
    os: &RecompOs,
) -> Option<ReleaseFile> {
    // the release the catalog names, else the newest stable one, else the
    // newest at all: a beta newer than the catalog would never match it and
    // the port would ask for an update forever
    let release = item
        .tag
        .as_deref()
        .and_then(|tag| releases.iter().find(|r| !r.draft && r.tag_name == tag))
        .or_else(|| releases.iter().find(|r| !r.draft && !r.prerelease))
        .or_else(|| releases.iter().find(|r| !r.draft))?;
    let asset = pick_asset(item, &release.assets, os)?;
    let tag = release.tag_name.clone();
    let names_catalog_release = item.tag.as_deref() == Some(tag.as_str());
    Some(ReleaseFile {
        // the catalog's own version string, so "update available" compares
        // like with like
        version: if names_catalog_release && item.version != "latest" {
            item.version.clone()
        } else {
            tag.strip_prefix(['v', 'V'])
                .filter(|v| !v.is_empty())
                .unwrap_or(&tag)
                .to_string()
        },
        tag,
        asset_name: asset.name.clone(),
        asset_url: asset.browser_download_url.clone(),
        asset_size: asset.size,
    })
}

/// Blocking: call it from a worker thread.
pub fn fetch(
    client: &reqwest::blocking::Client,
    item: &CatalogItem,
) -> Result<ReleaseFile, String> {
    let repo = github_repo(&item.repo).ok_or("no_release_file: unsupported host")?;
    let get = |path: String| {
        client
            .get(format!("https://api.github.com/repos/{repo}/{path}"))
            .header("Accept", "application/vnd.github+json")
            .send()
            .and_then(|r| r.error_for_status())
    };
    let mut releases: Vec<GitHubRelease> = get("releases?per_page=30".into())
        .and_then(|r| r.json())
        .map_err(|e| format!("install_failed: {e}"))?;
    // the catalog's release can be older than the 30 newest
    if let Some(tag) = &item.tag
        && !releases.iter().any(|r| &r.tag_name == tag)
        && let Ok(release) = get(format!("releases/tags/{tag}")).and_then(|r| r.json())
    {
        releases.insert(0, release);
    }
    select(item, &releases, &current_os()).ok_or_else(|| "no_release_file".into())
}
