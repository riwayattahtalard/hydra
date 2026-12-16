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

pub fn pick_asset<'a>(
    item: &CatalogItem,
    assets: &'a [GitHubAsset],
    os: &RecompOs,
) -> Option<&'a GitHubAsset> {
    if let Some(pattern) = item.assets.get(os_key(os))
        && let Some(found) = assets
            .iter()
            .find(|a| match_asset_pattern(pattern, &a.name))
    {
        return Some(found);
    }
    assets
        .iter()
        .find(|a| is_usable_asset(&a.name) && infer_asset_os(&a.name).as_ref() == Some(os))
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
    let release = releases.iter().find(|r| !r.draft)?;
    let asset = pick_asset(item, &release.assets, os)?;
    let tag = release.tag_name.clone();
    Some(ReleaseFile {
        version: tag
            .strip_prefix(['v', 'V'])
            .filter(|v| !v.is_empty())
            .unwrap_or(&tag)
            .to_string(),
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
    let releases: Vec<GitHubRelease> = client
        .get(format!(
            "https://api.github.com/repos/{repo}/releases?per_page=10"
        ))
        .header("Accept", "application/vnd.github+json")
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .map_err(|e| format!("install_failed: {e}"))?;
    select(item, &releases, &current_os()).ok_or_else(|| "no_release_file".into())
}
