//! Dev-OS fork: which of the emulators in use are behind their last release,
//! and bringing up to date, in place, the ones this app put in the downloads
//! folder. Blocking: call it from a worker thread.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use hydra_db::Db;
use hydra_recomp::emulators::Release;

use crate::install::{self, InstallOption, InstallProgress};
use crate::{config, detect, known, retroarch_install};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// An emulator with something newer than what is installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outdated {
    pub system: String,
    pub installed: Option<String>,
    pub latest: String,
    /// [`update`] can do it: an archive this app unpacked. The others came
    /// with an installer, or from elsewhere: their page has the way.
    pub in_place: bool,
}

/// `2.10.1` as numbers; nothing for a name without a dot ("latest", "2609").
fn numbers(version: &str) -> Option<Vec<u64>> {
    let found = detect::find_version(version)?;
    let numbers: Vec<u64> = found
        .split(|c: char| !c.is_ascii_digit())
        .take_while(|part| !part.is_empty())
        .map_while(|part| part.parse().ok())
        .collect();
    (numbers.len() > 1).then_some(numbers)
}

/// The versions tell when both are numbers. Else the date of the program
/// does: what is built more than `grace` before the release is an older one.
fn is_older(
    installed: Option<&str>,
    built: Option<SystemTime>,
    release: &Release,
    grace: Duration,
) -> bool {
    if let (Some(mut have), Some(mut latest)) =
        (installed.and_then(numbers), numbers(&release.version))
    {
        // 1.20 and 1.20.0 are the same
        let len = have.len().max(latest.len());
        have.resize(len, 0);
        latest.resize(len, 0);
        return have < latest;
    }
    let released = chrono::DateTime::parse_from_rfc3339(&release.released_at)
        .ok()
        .map(SystemTime::from);
    match (built, released) {
        (Some(built), Some(released)) => released
            .duration_since(built)
            .is_ok_and(|behind| behind > grace),
        _ => false,
    }
}

/// These have a new build nearly every day: only say it after two weeks.
fn grace(system: &str) -> Duration {
    match system {
        "ps1" | "ps3" => 14 * DAY,
        _ => 2 * DAY,
    }
}

fn binary_of(system: &str) -> Option<&'static str> {
    if system == "retroarch" {
        return Some("retroarch");
    }
    known::known_binary(system).map(|binary| binary.binary)
}

/// Where the app unpacks it; none for the ones with an installer.
fn own_folder(downloads: &Path, binary: &str) -> Option<PathBuf> {
    if !cfg!(windows) || matches!(binary, "duckstation" | "pcsx2") {
        return None;
    }
    if binary == "retroarch" {
        return Some(downloads.join("RetroArch"));
    }
    install::install_directory(downloads, binary)
}

/// The program in use and the version it was seen with.
fn in_use(db: &Db, system: &str) -> Option<(String, Option<String>)> {
    if system == "retroarch" {
        let config = config::get_retroarch_config(db);
        return Some((config.executable_path?, config.detected_version));
    }
    let config = config::get_all_emulator_configs(db).remove(system)?;
    Some((config.executable_path?, config.detected_version))
}

pub fn outdated(db: &Db, downloads: &Path, releases: &[Release]) -> Vec<Outdated> {
    releases
        .iter()
        .filter_map(|release| {
            let system = release.system.as_str();
            let (executable, version) = in_use(db, system)?;
            let path = Path::new(&executable);
            let built = std::fs::metadata(path).ok()?.modified().ok();
            is_older(version.as_deref(), built, release, grace(system)).then(|| Outdated {
                system: system.to_string(),
                installed: version,
                latest: release.version.clone(),
                in_place: binary_of(system)
                    .and_then(|binary| own_folder(downloads, binary))
                    .is_some_and(|folder| path.starts_with(folder)),
            })
        })
        .collect()
}

/// A program that runs can't be opened for writing.
fn is_running(executable: &Path) -> bool {
    std::fs::OpenOptions::new()
        .write(true)
        .open(executable)
        .is_err_and(|error| matches!(error.raw_os_error(), Some(16 | 26 | 32)))
}

fn pick(options: Vec<InstallOption>) -> Option<InstallOption> {
    let mut usable: Vec<InstallOption> = options
        .into_iter()
        .filter(|o| o.download_url.is_some() && o.kind.ends_with("-archive"))
        .collect();
    let stable = usable.iter().position(|o| o.channel != Some("prerelease"));
    (!usable.is_empty()).then(|| usable.swap_remove(stable.unwrap_or(0)))
}

/// Downloads the last release over the installed one; the settings, saves
/// and games beside it stay. Err: "running", "not_in_place",
/// "option_not_installable" or "install_failed".
pub fn update(
    db: &Db,
    client: &reqwest::blocking::Client,
    system: &str,
    downloads: &Path,
    on_progress: impl FnMut(InstallProgress),
) -> Result<(), &'static str> {
    let (executable, _) = in_use(db, system).ok_or("not_in_place")?;
    let binary = binary_of(system).ok_or("not_in_place")?;
    let folder = own_folder(downloads, binary).ok_or("not_in_place")?;
    if !Path::new(&executable).starts_with(&folder) {
        return Err("not_in_place");
    }
    if is_running(Path::new(&executable)) {
        return Err("running");
    }
    let temp = std::env::temp_dir();
    if binary == "retroarch" {
        let option =
            pick_retroarch(retroarch_install::resolve_options(client)).ok_or("install_failed")?;
        return retroarch_install::install(db, client, &option, downloads, &temp, on_progress)
            .map(|_| ());
    }
    let option = pick(install::resolve_options(client, binary)).ok_or("install_failed")?;
    let installed = install::install(client, &option, downloads, &temp, on_progress)?;
    let known = known::known_binary(system).ok_or("install_failed")?;
    // the same file as before, unless the release renamed its folder
    let path = if Path::new(&executable).is_file() {
        executable
    } else {
        installed
            .reveal
            .ok_or("install_failed")?
            .to_string_lossy()
            .into_owned()
    };
    let version = detect::emulator_version(&path, known).or(option.version);
    config::update_emulator_config(db, system, |current| config::EmulatorConfig {
        executable_path: Some(path.clone()),
        detected_version: version.clone(),
        detected_at: Some(config::now_ms()),
        ..current
    });
    Ok(())
}

fn pick_retroarch(options: Vec<InstallOption>) -> Option<InstallOption> {
    options
        .into_iter()
        .find(|o| o.download_url.is_some() && o.kind != "link")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(version: &str) -> Release {
        Release {
            system: "x".into(),
            version: version.into(),
            released_at: "2026-12-20T12:00:00Z".into(),
        }
    }

    #[test]
    fn versions_first() {
        let old = Some(SystemTime::UNIX_EPOCH);
        for (have, latest, older) in [
            ("1.18.1", "v1.19", true),
            ("1.20", "v1.20.0", false),
            ("2.3.130", "v2.2.0", false),
            ("0.9.0", "v.0.10.0", true),
            ("0.12.5 WIP", "v0.12.5", false),
        ] {
            assert_eq!(
                is_older(Some(have), old, &release(latest), DAY),
                older,
                "{have} {latest}"
            );
        }
    }

    #[test]
    fn dates_when_the_versions_say_nothing() {
        let day = |text: &str| {
            Some(SystemTime::from(
                chrono::DateTime::parse_from_rfc3339(text).unwrap(),
            ))
        };
        let latest = release("latest");
        assert!(is_older(None, day("2026-12-01T00:00:00Z"), &latest, DAY));
        // built the day of the release, or after it
        assert!(!is_older(None, day("2026-12-20T03:00:00Z"), &latest, DAY));
        assert!(!is_older(None, day("2026-12-22T00:00:00Z"), &latest, DAY));
        assert!(!is_older(Some("2603"), None, &release("2609"), DAY));
    }

    #[test]
    fn the_stable_archive_is_taken() {
        let option = |kind: &'static str, channel| InstallOption {
            kind,
            channel,
            download_url: Some("https://x".into()),
            ..InstallOption::link(kind, "x", "release_page", "")
        };
        let picked = pick(vec![
            option("windows-installer", Some("release")),
            option("portable-archive", Some("prerelease")),
            option("windows-archive", None),
        ]);
        assert_eq!(picked.unwrap().kind, "windows-archive");
        assert!(pick(vec![option("windows-installer", None)]).is_none());
    }
}
