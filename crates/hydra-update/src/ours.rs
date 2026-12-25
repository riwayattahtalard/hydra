//! Dev-OS fork: Marelle's updates come from its own GitHub releases. Each
//! release carries the zip and `marelle-windows.yml`, which
//! tools/package/update-info.ps1 writes. Not `latest.yml`: the old
//! Electron app reads that one from the same releases, and must not take
//! this zip for its own update.

/// Where the newest release's files are. A prerelease is never "latest".
#[cfg(windows)]
pub const FEED: &str = "https://github.com/riwayattahtalard/marelle/releases/latest/download";
/// Only Windows has packages.
#[cfg(not(windows))]
pub const FEED: &str = "";

pub const CHANNEL_FILE: &str = "marelle-windows.yml";

/// The feed to use: `configured` (the environment or `.env`) first; `off`
/// turns the updates off.
pub fn feed(configured: Option<String>) -> Option<String> {
    match configured.as_deref() {
        Some("off") => None,
        Some(_) => configured,
        None => (!FEED.is_empty()).then(|| FEED.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, Target, manifest};

    #[test]
    fn the_feed_can_be_replaced_or_turned_off() {
        assert_eq!(feed(Some("off".into())), None);
        assert_eq!(feed(Some("http://a".into())).as_deref(), Some("http://a"));
        assert_eq!(feed(None).as_deref(), (!FEED.is_empty()).then_some(FEED));
    }

    #[cfg(windows)]
    #[test]
    fn a_release_is_found_from_its_info_file() {
        let config = Config {
            feed_url: feed(None),
            ..Default::default()
        };
        assert_eq!(
            config.releases_page().as_deref(),
            Some("https://github.com/riwayattahtalard/marelle/releases/latest")
        );
        let info = manifest::parse(
            "version: 5.0.6-devos\nfiles:\n  - url: https://github.com/riwayattahtalard/marelle/releases/download/neo-v5.0.6-devos/Hydra-Neo-5.0.6-devos-abc-windows-x64.zip\n    sha512: eA==\n    size: 1\n",
        )
        .unwrap();
        assert!(manifest::is_newer(&info.version, "5.0.5-devos"));
        assert!(!manifest::is_newer(&info.version, "5.0.6-devos"));
        let target = Target::Folder {
            dir: "C:/x".into(),
            exe_name: "Hydra Neo.exe".into(),
        };
        let files = info.file_list();
        let file = manifest::pick(&files, target.extensions(), false).unwrap();
        // the tag's own address: a newer release meanwhile can't mix files
        assert!(manifest::resolve(FEED, &file.url).contains("/download/neo-v5.0.6-devos/"));
    }
}
