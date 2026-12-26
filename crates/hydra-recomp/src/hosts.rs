//! Where a port is published: GitHub, GitLab, or its authors' own Forgejo
//! server (`git.example.org/owner/name` in the catalog). Same releases, three
//! ways to ask for them.

use serde::Deserialize;

use crate::model::CatalogItem;
use crate::release::{GitHubAsset, GitHubRelease};

#[derive(Debug, Clone, PartialEq)]
pub enum Host {
    /// `owner/name`
    GitHub(String),
    /// Its path, groups included
    GitLab(String),
    /// The server and `owner/name`
    Forgejo(String, String),
}

fn plain(part: &str) -> bool {
    !part.is_empty()
        && !part.starts_with('.')
        && part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

impl Host {
    /// `host` is the catalog's word for it, nothing for GitHub.
    pub fn of(repo: &str, host: Option<&str>) -> Option<Host> {
        let repo = repo
            .trim()
            .trim_start_matches("https://")
            .trim_end_matches('/')
            .trim_end_matches(".git");
        let path = |prefix: &str| repo.strip_prefix(prefix).unwrap_or(repo).to_string();
        let parts = |path: &str| {
            let parts: Vec<&str> = path.split('/').collect();
            parts.iter().all(|p| plain(p)).then_some(parts.len())
        };
        match host.unwrap_or_default() {
            "" | "github" => {
                let path = path("github.com/");
                (parts(&path)? == 2).then_some(Host::GitHub(path))
            }
            "gitlab" => {
                let path = path("gitlab.com/");
                (parts(&path)? >= 2).then_some(Host::GitLab(path))
            }
            "forgejo" | "gitea" => {
                let (server, path) = repo.split_once('/')?;
                (plain(server) && server.contains('.') && parts(path)? == 2)
                    .then(|| Host::Forgejo(server.into(), path.into()))
            }
            _ => None,
        }
    }

    pub fn page(&self) -> String {
        match self {
            Host::GitHub(path) => format!("https://github.com/{path}"),
            Host::GitLab(path) => format!("https://gitlab.com/{path}"),
            Host::Forgejo(server, path) => format!("https://{server}/{path}"),
        }
    }

    /// Where the files of a branch are, for a README and its pictures.
    pub fn raw(&self, branch: &str) -> String {
        match self {
            Host::GitHub(path) => format!("https://raw.githubusercontent.com/{path}/{branch}/"),
            Host::GitLab(_) => format!("{}/-/raw/{branch}/", self.page()),
            Host::Forgejo(..) => format!("{}/raw/branch/{branch}/", self.page()),
        }
    }

    /// The pages of a branch's files, for the links of a README.
    pub fn files(&self, branch: &str) -> String {
        match self {
            Host::GitHub(_) => format!("{}/blob/{branch}/", self.page()),
            Host::GitLab(_) => format!("{}/-/blob/{branch}/", self.page()),
            Host::Forgejo(..) => format!("{}/src/branch/{branch}/", self.page()),
        }
    }

    /// The releases to choose from: the catalog's own first, then the last
    /// stable one. Blocking.
    pub(crate) fn releases(
        &self,
        client: &reqwest::blocking::Client,
        item: &CatalogItem,
        tag: Option<&str>,
    ) -> Result<Vec<GitHubRelease>, String> {
        let get = |url: String| {
            client
                .get(url)
                .header("Accept", "application/json")
                .send()
                .and_then(|r| r.error_for_status())
        };
        let failed = |e: reqwest::Error| format!("install_failed: {e}");
        match self {
            Host::GitHub(path) => {
                let api = format!("https://api.github.com/repos/{path}/releases");
                let mut releases: Vec<GitHubRelease> = get(format!("{api}?per_page=30"))
                    .and_then(|r| r.json())
                    .map_err(failed)?;
                // the catalog's release can be older than the 30 newest
                if let Some(tag) = tag
                    && !releases.iter().any(|r| r.tag_name == tag)
                    && let Ok(release) = get(format!("{api}/tags/{tag}")).and_then(|r| r.json())
                {
                    releases.insert(0, release);
                }
                Ok(releases)
            }
            Host::Forgejo(server, path) => {
                let api = format!("https://{server}/api/v1/repos/{path}/releases");
                if let Some(tag) = tag
                    && let Ok(release) = get(format!("{api}/tags/{}", encode(tag)))
                        .and_then(|r| r.json::<GitHubRelease>())
                {
                    return Ok(vec![release]);
                }
                // the newest ones can all be nightlies: the last stable one
                // is asked for by name
                if let Ok(release) =
                    get(format!("{api}/latest")).and_then(|r| r.json::<GitHubRelease>())
                {
                    return Ok(vec![release]);
                }
                get(format!("{api}?limit=30"))
                    .and_then(|r| r.json())
                    .map_err(failed)
            }
            Host::GitLab(path) => {
                let api = format!(
                    "https://gitlab.com/api/v4/projects/{}/releases",
                    encode(path)
                );
                let release = tag
                    .and_then(|tag| {
                        get(format!("{api}/{}", encode(tag)))
                            .and_then(|r| r.json::<GitLabRelease>())
                            .ok()
                    })
                    .map(|release| vec![release]);
                let releases = match release {
                    Some(releases) => releases,
                    None => get(format!("{api}?per_page=30"))
                        .and_then(|r| r.json())
                        .map_err(failed)?,
                };
                Ok(releases.into_iter().map(|r| r.read(item)).collect())
            }
        }
    }
}

fn encode(part: &str) -> String {
    part.bytes()
        .map(|b| match b {
            b if b.is_ascii_alphanumeric() => (b as char).to_string(),
            b'.' | b'_' | b'-' => (b as char).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
}

#[derive(Debug, Deserialize)]
pub(crate) struct GitLabRelease {
    pub tag_name: String,
    #[serde(default)]
    pub upcoming_release: bool,
    #[serde(default)]
    pub assets: GitLabAssets,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct GitLabAssets {
    #[serde(default)]
    pub links: Vec<GitLabLink>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct GitLabLink {
    pub name: String,
    pub direct_asset_url: String,
}

impl GitLabRelease {
    /// A link's name is free text ("Windows"): the file's own is at the end
    /// of its address, or in the catalog. GitLab doesn't tell sizes. Links to
    /// other sites are left out.
    pub(crate) fn read(self, item: &CatalogItem) -> GitHubRelease {
        let named = |name: &str| crate::release::is_usable_asset(name);
        let assets = self
            .assets
            .links
            .into_iter()
            .filter(|link| link.direct_asset_url.starts_with("https://gitlab.com/"))
            .map(|link| {
                let last = link.direct_asset_url.rsplit('/').next().unwrap_or_default();
                let known = item.hashes.keys().find(|file| {
                    file.strip_prefix(&link.name)
                        .is_some_and(|rest| rest.starts_with('.'))
                });
                let name = if named(&link.name) {
                    link.name.clone()
                } else if let Some(known) = known {
                    known.clone()
                } else if named(last) {
                    last.to_string()
                } else {
                    link.name.clone()
                };
                GitHubAsset {
                    name,
                    size: 0,
                    browser_download_url: link.direct_asset_url,
                }
            })
            .collect();
        GitHubRelease {
            tag_name: self.tag_name,
            draft: false,
            prerelease: self.upcoming_release,
            assets,
        }
    }
}

/// Ports whose file in the catalog is only the builder RecompLauncher runs
/// from the command line. Their authors have a program of their own to
/// install instead: it asks for the player's copy, builds the game, starts it
/// and keeps the game and itself up to date.
struct OwnLauncher {
    slug: &'static str,
    repo: &'static str,
    host: &'static str,
    assets: [(&'static str, &'static str); 2],
}

const OWN_LAUNCHERS: [OwnLauncher; 1] = [OwnLauncher {
    slug: "longshot",
    repo: "git.magicbean.dev/MagicBeanDev/LongshotLauncher",
    host: "forgejo",
    assets: [
        ("windows", "LongshotLauncher-*-windows-x64-portable.zip"),
        ("linux", "LongshotLauncher-*-linux-x64.AppImage"),
    ],
}];

/// Whether the port's authors have a launcher that Marelle installs.
pub fn has_own_launcher(slug: &str) -> bool {
    OWN_LAUNCHERS.iter().any(|own| own.slug == slug)
}

/// Points a port at its own launcher. "latest": Marelle has no update to
/// install, and one would put a second launcher beside the player's. The
/// game's own version is kept, to tell when it is behind (`own_launcher`).
pub(crate) fn use_own_launcher(item: &mut CatalogItem) {
    let Some(own) = OWN_LAUNCHERS.iter().find(|own| own.slug == item.slug) else {
        return;
    };
    item.repo = own.repo.into();
    item.host = Some(own.host.into());
    item.assets = own
        .assets
        .iter()
        .map(|(os, pattern)| (os.to_string(), pattern.to_string()))
        .collect();
    item.game_version = Some(std::mem::replace(&mut item.version, "latest".into()));
    item.tag = None;
    item.size_label = None;
    item.hashes.clear();
    item.own_launcher = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{RawCatalog, RecompOs, merge, parse};
    use crate::release::select;

    #[test]
    fn each_repo_is_asked_where_it_is() {
        let of = |repo: &str, host: Option<&str>| Host::of(repo, host).map(|h| h.page());
        let github = Some("https://github.com/a/b".to_string());
        assert_eq!(of("a/b", None), github);
        assert_eq!(of("https://github.com/a/b.git", None), github);
        assert_eq!(of("a/b", Some("gitlab")).unwrap(), "https://gitlab.com/a/b");
        assert_eq!(
            of("git.example.org/a/b", Some("forgejo")).unwrap(),
            "https://git.example.org/a/b"
        );
        for (repo, host) in [
            ("git.example.org/a/b", None),
            ("a/b", Some("forgejo")),
            ("a/b/c", Some("forgejo")),
            ("user@evil.org/a/b", Some("forgejo")),
            ("git.example.org:81/a/b", Some("forgejo")),
            ("git.example.org/a/..", Some("forgejo")),
            ("a/b", Some("elsewhere")),
            ("", None),
        ] {
            assert_eq!(of(repo, host), None, "{repo}");
        }
    }

    fn catalog() -> crate::model::Catalog {
        let main: RawCatalog = serde_json::from_value(serde_json::json!({
            "apps": [],
            "apps_min": [{ "min": "0.90", "apps": [
                { "id": "longshot", "name": "Longshot", "host": "forgejo", "version": "4.3.1", "tag": "v4.3.1",
                  "repo": "git.magicbean.dev/MagicBeanDev/Longshot", "size": "283 MB",
                  "assets": { "windows": "longshot-builder-*.zip" } },
                { "id": "kart", "name": "Kart", "host": "gitlab", "repo": "o/kart", "version": "2", "tag": "v2",
                  "assets": { "windows": "Kart-Windows.7z" },
                  "files": { "windows": { "name": "Kart-Windows.7z", "sha256": "abc" } } }
            ] }, "broken"]
        }))
        .unwrap();
        let web = serde_json::from_value(serde_json::json!({
            "apps": [{ "id": "kart", "name": "Kart", "repo": "o/kart", "host": "gitlab" }]
        }))
        .unwrap();
        // what is kept on disk has them too
        let kept = serde_json::to_string(&merge(Some(main), Some(web))).unwrap();
        parse(&serde_json::from_str(&kept).unwrap(), false)
    }

    #[test]
    fn longshot_installs_its_own_launcher_and_leaves_it_the_updates() {
        let catalog = catalog();
        let item = catalog.find("longshot").unwrap();
        assert!(item.own_launcher);
        assert!(!crate::filters::has_update(Some("4.1.0"), &item.version));
        // told, for its launcher to do
        assert_eq!(item.update_for(Some("v4.1.0")), Some("4.3.1"));
        assert_eq!(item.update_for(Some("v4.3.1")), None);
        let kart = catalog.find("kart").unwrap();
        assert_eq!(kart.update_for(Some("1")), Some("2"));
        assert_eq!(kart.update_for(Some("v2")), None);
        let asset = |name: &str| GitHubAsset {
            name: name.into(),
            size: 1,
            browser_download_url: format!("https://dl/{name}"),
        };
        let release = GitHubRelease {
            tag_name: "v2.3.0".into(),
            draft: false,
            prerelease: false,
            assets: [
                "LongshotLauncher-v2.3.0-linux-x64.AppImage",
                "LongshotLauncher-v2.3.0-windows-x64-setup.exe",
                "LongshotLauncher-v2.3.0-windows-x64-portable.zip",
                "SHA256SUMS",
            ]
            .map(asset)
            .to_vec(),
        };
        let file = select(item, &[release], &RecompOs::Windows).unwrap();
        assert_eq!(
            (file.asset_name.as_str(), file.version.as_str()),
            ("LongshotLauncher-v2.3.0-windows-x64-portable.zip", "2.3.0")
        );
    }

    #[test]
    fn a_gitlab_file_gets_its_own_name() {
        let catalog = catalog();
        let item = catalog.find("kart").unwrap();
        let release: GitLabRelease = serde_json::from_value(serde_json::json!({
            "tag_name": "v2",
            "assets": { "links": [
                { "name": "Elsewhere-Windows.7z", "direct_asset_url": "https://files.example.org/Kart-Windows.7z" },
                { "name": "Kart-Windows", "direct_asset_url": "https://gitlab.com/o/kart/-/package_files/1/download" },
                { "name": "Linux", "direct_asset_url": "https://gitlab.com/-/project/1/uploads/a/Kart.AppImage" }
            ] }
        }))
        .unwrap();
        let release = release.read(item);
        let names: Vec<&str> = release.assets.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Kart-Windows.7z", "Kart.AppImage"]);
    }

    /// Asks the real sites, downloads nothing:
    /// `cargo test -p hydra-recomp real_hosts -- --ignored --nocapture`
    #[test]
    #[ignore = "needs the network"]
    fn real_hosts_have_a_file_for_windows() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::blocking::Client::builder()
            .user_agent("Marelle")
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .unwrap();
        let dir = std::env::temp_dir().join(format!("recomp-hosts-{}", std::process::id()));
        let catalog = crate::fetch::load_catalog(&client, &dir, true).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let without = catalog.items.iter().filter(|i| i.project().is_none());
        eprintln!(
            "no usable repo: {:?}",
            without.map(|i| &i.repo).collect::<Vec<_>>()
        );
        for item in catalog.items.iter().filter(|i| i.host.is_some()) {
            let found = crate::release::fetch(&client, item);
            eprintln!(
                "{}: {:?}",
                item.slug,
                found.map(|f| (
                    f.version,
                    f.asset_name,
                    f.asset_url,
                    f.asset_sha256.is_some()
                ))
            );
        }
        let longshot = catalog.find("longshot").unwrap();
        assert!(crate::release::fetch(&client, longshot).is_ok());
    }
}
