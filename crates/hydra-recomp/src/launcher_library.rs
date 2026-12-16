//! RecompLauncher's own `library.json` (in its Tauri app data folder,
//! `%APPDATA%\com.recomplauncher.app` on Windows): the games it installed,
//! with their exact id, folder and program. Port of 4.x
//! `recomp-launcher-library.ts`.

use std::path::{Path, PathBuf};

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct KnownInstall {
    /// RecompLauncher's app id: the catalog slug.
    pub id: String,
    pub names: Vec<String>,
    pub folder: PathBuf,
    /// The program to start, relative to `folder`.
    pub executable: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Library {
    pub library_dirs: Vec<PathBuf>,
    pub installs: Vec<KnownInstall>,
}

fn absolute(value: Option<&Value>) -> Option<PathBuf> {
    let path = PathBuf::from(value?.as_str()?);
    // `C:\…` is absolute only on Windows: accept a drive letter anywhere
    let s = path.to_string_lossy();
    let drive = s.len() > 2 && s.as_bytes()[1] == b':';
    (path.is_absolute() || drive).then_some(path)
}

fn text(value: Option<&Value>) -> Option<String> {
    value?
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub fn parse(raw: &str) -> Library {
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(raw) else {
        return Library::default();
    };
    let settings = root.get("settings");
    let mut library_dirs: Vec<PathBuf> = absolute(settings.and_then(|s| s.get("library_dir")))
        .into_iter()
        .collect();
    if let Some(Value::Array(dirs)) = settings.and_then(|s| s.get("library_dirs")) {
        library_dirs.extend(dirs.iter().filter_map(|d| absolute(Some(d))));
    }
    let installs = match root.get("installed") {
        Some(Value::Object(map)) => map
            .iter()
            .filter_map(|(key, entry)| {
                let folder = absolute(entry.get("path"))?;
                Some(KnownInstall {
                    id: text(entry.get("id")).unwrap_or_else(|| key.clone()),
                    names: [text(entry.get("name")), text(entry.get("game"))]
                        .into_iter()
                        .flatten()
                        .collect(),
                    folder,
                    executable: text(entry.get("exe")),
                    version: text(entry.get("version")),
                })
            })
            .collect(),
        _ => Vec::new(),
    };
    Library {
        library_dirs,
        installs,
    }
}

/// Where RecompLauncher keeps `library.json` on this machine.
pub fn default_roots() -> Vec<PathBuf> {
    ["com.recomplauncher.app", "RecompLauncher"]
        .iter()
        .flat_map(|name| {
            [dirs::config_dir(), dirs::data_local_dir()]
                .into_iter()
                .flatten()
                .map(move |base| base.join(name))
        })
        .collect()
}

pub fn read(roots: &[PathBuf]) -> Library {
    let mut merged = Library::default();
    for root in roots {
        let Ok(raw) = std::fs::read_to_string(root.join("library.json")) else {
            continue;
        };
        let library = parse(&raw);
        log::info!(
            "[recomp-scan] {}: {} installs",
            root.join("library.json").display(),
            library.installs.len()
        );
        merged.library_dirs.extend(library.library_dirs);
        for install in library.installs {
            if !merged.installs.iter().any(|i| i.id == install.id) {
                merged.installs.push(install);
            }
        }
    }
    merged
}

/// The program's full path, when it is inside the folder and exists.
pub fn executable_path(install: &KnownInstall) -> Option<PathBuf> {
    let relative = install.executable.as_deref()?;
    let path = install.folder.join(relative);
    (path.starts_with(&install.folder) && Path::new(&path).is_file()).then_some(path)
}
