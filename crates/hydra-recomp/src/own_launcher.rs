//! What a port's own launcher (`hosts::OWN_LAUNCHERS`) has built. The launcher
//! updates the game itself, so the marker written when it was installed or
//! linked says nothing of the game's version: it is read here, never written.
//!
//! LongshotLauncher keeps, in its data folder (`docs/paths.md` of its repo):
//! `library.json` (the id of the version Play starts), `launcher-settings.json`
//! (`buildsFolder`, when the versions are kept elsewhere) and
//! `versions/<id>/version.json` (`version`: "v4.2.0", "nightly-…").

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::fetch::read_json;
use crate::model::CatalogItem;

/// The launcher's settings folder and the one with its versions: beside a
/// portable launcher, else where its installer puts them.
fn homes(program: &Path) -> Option<(PathBuf, PathBuf)> {
    let portable = program.parent()?.join("Longshot");
    if portable.is_dir() {
        let data = portable.join("data");
        return Some((data.clone(), data));
    }
    let local = dirs::data_local_dir()?;
    Some(if cfg!(windows) {
        (
            local.join("LongshotLauncher"),
            local.join("Longshot").join("data"),
        )
    } else {
        let data = local.join("longshot");
        (data.join("launcher"), data)
    })
}

fn version_in(folder: &Path) -> Option<String> {
    let about: Value = read_json(&folder.join("version.json"))?;
    let version = about.get("version")?.as_str()?.trim();
    (!version.is_empty()).then(|| version.to_string())
}

/// The version of the game that `program`, the port's launcher, starts.
/// None before it built one.
pub fn built_version(program: &Path) -> Option<String> {
    let (settings, data) = homes(program)?;
    let versions = read_json::<Value>(&settings.join("launcher-settings.json"))
        .and_then(|s| Some(PathBuf::from(s.get("buildsFolder")?.as_str()?)))
        .filter(|folder| folder.is_dir())
        .unwrap_or_else(|| data.join("versions"));
    let chosen = read_json::<Value>(&settings.join("library.json"))
        .and_then(|l| Some(l.get("default")?.as_str()?.to_string()))
        // an id, never a path
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric()));
    if let Some(version) = chosen.and_then(|id| version_in(&versions.join(id))) {
        return Some(version);
    }
    // the choice is lost: only a single version says which one is played
    let mut built = std::fs::read_dir(&versions)
        .ok()?
        .flatten()
        .filter_map(|entry| version_in(&entry.path()));
    let only = built.next()?;
    built.next().is_none().then_some(only)
}

/// "v4.3.1" as numbers; none for a nightly or a build of the player's own.
fn stable(version: &str) -> Option<Vec<u32>> {
    let version = version.trim();
    let version = version.strip_prefix(['v', 'V']).unwrap_or(version);
    version.split('.').map(|part| part.parse().ok()).collect()
}

/// The game's last version, when the launcher has an older one: it is then
/// the launcher that updates it.
pub fn update<'a>(item: &'a CatalogItem, built: Option<&str>) -> Option<&'a str> {
    let latest = item.game_version.as_deref().filter(|_| item.own_launcher)?;
    (stable(built?)? < stable(latest)?).then_some(latest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: PathBuf, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn reads_the_version_the_launcher_plays() {
        let dir = std::env::temp_dir().join(format!("own-launcher-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let program = dir.join("LongshotLauncher.exe");
        let data = dir.join("Longshot").join("data");
        std::fs::create_dir_all(&data).unwrap();
        // just installed, nothing built
        assert_eq!(built_version(&program), None);
        write(
            data.join("versions/aa11/version.json"),
            r#"{"version":"v4.2.0","channel":"stable"}"#,
        );
        assert_eq!(built_version(&program).as_deref(), Some("v4.2.0"));
        // a second one, and no word on which is played
        write(
            data.join("versions/bb22/version.json"),
            r#"{"version":"nightly-1987-36a0e240"}"#,
        );
        assert_eq!(built_version(&program), None);
        write(data.join("library.json"), r#"{"default":"bb22"}"#);
        assert_eq!(
            built_version(&program).as_deref(),
            Some("nightly-1987-36a0e240")
        );
        write(data.join("library.json"), r#"{"default":"../aa11"}"#);
        assert_eq!(built_version(&program), None);
        // the versions kept on another drive
        let other = dir.join("other");
        write(other.join("cc33/version.json"), r#"{"version":"v4.3.1"}"#);
        write(
            data.join("launcher-settings.json"),
            &serde_json::json!({ "buildsFolder": other }).to_string(),
        );
        assert_eq!(built_version(&program).as_deref(), Some("v4.3.1"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_an_older_stable_version_is_behind() {
        let item = CatalogItem {
            own_launcher: true,
            game_version: Some("4.3.1".into()),
            ..CatalogItem::default()
        };
        assert_eq!(update(&item, Some("v4.2.0")), Some("4.3.1"));
        assert_eq!(update(&item, Some("v4.3")), Some("4.3.1"));
        for built in ["v4.3.1", "v4.10.0", "nightly-1987-36a0e240", ""] {
            assert_eq!(update(&item, Some(built)), None, "{built}");
        }
        assert_eq!(update(&item, None), None);
        let other = CatalogItem {
            own_launcher: false,
            ..item
        };
        assert_eq!(update(&other, Some("v4.2.0")), None);
    }
}
