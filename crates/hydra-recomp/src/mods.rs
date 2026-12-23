//! A port's mods and texture packs: where it reads them, how, and what is
//! there. The catalog (or the `recomplauncher.json` in the port's folder)
//! says it in `mods` and `folders.mods`; everything here is files, so it
//! runs on a worker.
//!
//! A mod turned off is moved to the `<mods>-off` folder beside the port's
//! own, except for Hedge Mod Manager's ports, whose list says which are on.
//! What Marelle put there is noted in `.marelle-mods.json` in the mods
//! folder; a file without a note is the player's own, listed too.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::manifest;

const NOTES: &str = ".marelle-mods.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Loader {
    /// `.nrm` mods and `.rtz` texture packs, flat (N64: Recompiled)
    Nrm,
    /// `.otr` and `.o2r` archives (Ship of Harkinian and its family)
    Otr,
    /// Hedge Mod Manager's: a folder with a `mod.ini`, and a list
    Hmm,
    /// Each mod a folder of its own
    Folder,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Plan {
    pub loader: Loader,
    /// The data folder's name, for `Nrm`
    data: Option<String>,
    /// The folder with `cpkredir.ini`, for `Hmm`
    user: Option<String>,
    /// `folders.mods`, when the port names it
    folder: Option<String>,
    starts_with: Vec<String>,
    pub thunderstore: Option<String>,
    pub gamebanana: Option<u64>,
}

fn text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)?
        .as_str()
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

/// A name that stays inside the folder it is joined to.
fn plain_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\', ':']) && name.trim_matches(['.', ' ']) == name
}

impl Plan {
    /// From a profile's `mods` and `folders.mods`; None when it reads none.
    pub fn read(mods: Option<&Value>, folders: Option<&Value>) -> Option<Plan> {
        let mods = mods.filter(|m| m.is_object())?;
        // a folder with a condition isn't for every release
        let folder = folders
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|f| f.get("if").is_none())
            .and_then(|f| text(f, "path"));
        let loader = match mods.get("loader").and_then(Value::as_str) {
            Some("nrm") => Loader::Nrm,
            Some("otr") => Loader::Otr,
            Some("hmm") => Loader::Hmm,
            Some("folder") => Loader::Folder,
            _ => return None,
        };
        let plan = Plan {
            loader,
            data: text(mods, "data").filter(|n| plain_name(n)),
            user: text(mods, "user").filter(|n| plain_name(n)),
            folder,
            starts_with: mods
                .get("starts_with")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_lowercase))
                .collect(),
            thunderstore: mods
                .pointer("/stores/thunderstore")
                .and_then(Value::as_str)
                .filter(|c| {
                    c.chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
                })
                .map(str::to_string),
            gamebanana: mods.pointer("/stores/gamebanana").and_then(Value::as_u64),
        };
        let complete = match loader {
            Loader::Nrm => plan.data.is_some() || plan.folder.is_some(),
            Loader::Hmm => plan.user.is_some(),
            Loader::Folder => plan.folder.is_some(),
            Loader::Otr => true,
        };
        complete.then_some(plan)
    }

    /// The plan of the release in `install`, else the catalog's.
    pub fn for_install(catalog: Option<&Plan>, install: &Path) -> Option<Plan> {
        let own: Option<Value> = std::fs::read_to_string(install.join(manifest::FILE))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok());
        match own.as_ref().and_then(|m| m.get("mods")) {
            // the release says it reads no mods
            Some(Value::Bool(false)) => None,
            Some(mods) => {
                let folders = own.as_ref().and_then(|m| m.pointer("/folders/mods"));
                Plan::read(Some(mods), folders).or_else(|| catalog.cloned())
            }
            None => catalog.cloned(),
        }
    }

    /// Where the port in `install` reads its mods.
    pub fn directory(&self, install: &Path) -> Option<PathBuf> {
        if let Some(folder) = &self.folder {
            let path = PathBuf::from(manifest::expand(folder, install));
            return path.is_absolute().then_some(path);
        }
        Some(match self.loader {
            Loader::Nrm if !install.join("portable.txt").exists() => dirs::data_local_dir()?
                .join(self.data.as_ref()?)
                .join("mods"),
            _ => install.join("mods"),
        })
    }

    fn takes(&self, path: &Path) -> bool {
        let extension = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        match self.loader {
            Loader::Nrm => {
                matches!(extension.as_str(), "nrm" | "rtz")
                    || extension == std::env::consts::DLL_EXTENSION
            }
            Loader::Otr => matches!(extension.as_str(), "otr" | "o2r"),
            Loader::Hmm | Loader::Folder => false,
        }
    }

    /// What a player can pick on the disk.
    pub fn extensions(&self) -> Vec<&'static str> {
        let own: &[&str] = match self.loader {
            Loader::Nrm => &["nrm", "rtz"],
            Loader::Otr => &["otr", "o2r"],
            Loader::Hmm | Loader::Folder => &[],
        };
        [own, &["zip", "7z", "rar"]].concat()
    }

    /// Whether `file` is a mod as it is, not an archive that holds some.
    pub fn is_bare(&self, file: &Path) -> bool {
        self.takes(file)
    }
}

// ---- what is there --------------------------------------------------------

/// A mod Marelle installed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Note {
    /// "gb:580364", "ts:Author-Name", "file:Name"
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub picture: Option<String>,
    pub page: Option<String>,
    /// The names in the mods folder (Hmm: also the ids in its list)
    pub files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub note: Note,
    pub on: bool,
    /// Not put there by Marelle
    pub own: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// The archive holds nothing this port reads
    NoMod,
    /// A file of that name is there, and isn't this mod's
    Taken(String),
    Disk(String),
}

impl From<std::io::Error> for Trouble {
    fn from(error: std::io::Error) -> Self {
        Trouble::Disk(error.to_string())
    }
}

/// The mods folder of one port.
pub struct Shelf {
    plan: Plan,
    dir: PathBuf,
    off: PathBuf,
    install: PathBuf,
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
    }
}

/// Every plain file and folder under `root`, shallowest first. Links are
/// left out: an archive could point one anywhere.
fn walk(root: &Path) -> Vec<(PathBuf, bool)> {
    let mut found = Vec::new();
    let mut level = vec![root.to_path_buf()];
    while !level.is_empty() {
        let mut next = Vec::new();
        for dir in level {
            let mut entries: Vec<_> = std::fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .flatten()
                .collect();
            entries.sort_by_key(|e| e.file_name());
            for entry in entries {
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    next.push(entry.path());
                    found.push((entry.path(), true));
                } else if kind.is_file() {
                    found.push((entry.path(), false));
                }
            }
        }
        level = next;
    }
    found
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A title as a folder name.
fn folder_name(title: &str) -> String {
    let name: String = title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_".contains(c) {
                c
            } else {
                ' '
            }
        })
        .collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() { "mod".into() } else { name }
}

impl Shelf {
    pub fn new(plan: Plan, install: &Path) -> Option<Shelf> {
        let dir = plan.directory(install)?;
        let name = format!("{}-off", dir.file_name()?.to_string_lossy());
        Some(Shelf {
            off: dir.with_file_name(name),
            install: install.to_path_buf(),
            plan,
            dir,
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    fn notes(&self) -> Vec<Note> {
        std::fs::read_to_string(self.dir.join(NOTES))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    fn save_notes(&self, notes: &[Note]) -> Result<(), Trouble> {
        std::fs::create_dir_all(&self.dir)?;
        let text = serde_json::to_string_pretty(notes).map_err(|e| Trouble::Disk(e.to_string()))?;
        Ok(std::fs::write(self.dir.join(NOTES), text)?)
    }

    fn list_file(&self) -> hedge::Files {
        hedge::Files::find(&self.install, self.plan.user.as_deref(), &self.dir)
    }

    pub fn list(&self) -> Vec<Installed> {
        let notes = self.notes();
        let (there, on): (BTreeSet<String>, BTreeSet<String>) = match self.plan.loader {
            Loader::Hmm => {
                let list = self.list_file().read();
                (
                    list.mods.iter().map(|m| m.id.clone()).collect(),
                    list.active.iter().cloned().collect(),
                )
            }
            _ => {
                let wanted = |dir: &Path| -> BTreeSet<String> {
                    names(dir)
                        .into_iter()
                        .filter(|n| {
                            let path = dir.join(n);
                            match self.plan.loader {
                                Loader::Folder => path.is_dir(),
                                _ => self.plan.takes(&path),
                            }
                        })
                        .collect()
                };
                let on = wanted(&self.dir);
                (on.union(&wanted(&self.off)).cloned().collect(), on)
            }
        };
        let mut left = there.clone();
        let mut found: Vec<Installed> = Vec::new();
        for note in notes {
            let mine: Vec<&String> = note.files.iter().filter(|f| there.contains(*f)).collect();
            if mine.is_empty() {
                continue;
            }
            for file in &mine {
                left.remove(*file);
            }
            found.push(Installed {
                on: mine.iter().any(|f| on.contains(*f)),
                own: false,
                note,
            });
        }
        let titles = (self.plan.loader == Loader::Hmm).then(|| self.list_file().read());
        for name in left {
            // a library comes with the mod beside it
            if name
                .to_lowercase()
                .ends_with(&format!(".{}", std::env::consts::DLL_EXTENSION))
            {
                continue;
            }
            let title = titles
                .as_ref()
                .and_then(|l| l.mods.iter().find(|m| m.id == name))
                .and_then(|m| hedge::title(&m.ini))
                .unwrap_or_else(|| {
                    Path::new(&name)
                        .file_stem()
                        .filter(|_| self.plan.loader != Loader::Folder)
                        .map_or(name.clone(), |s| s.to_string_lossy().into_owned())
                });
            found.push(Installed {
                on: on.contains(&name),
                own: true,
                note: Note {
                    id: format!("file:{name}"),
                    name: title,
                    files: vec![name],
                    ..Note::default()
                },
            });
        }
        found.sort_by_key(|m| m.note.name.to_lowercase());
        found
    }

    fn find(&self, id: &str) -> Result<Installed, Trouble> {
        self.list()
            .into_iter()
            .find(|m| m.note.id == id)
            .ok_or_else(|| Trouble::Disk("the mod isn't there any more".into()))
    }

    pub fn turn(&self, id: &str, on: bool) -> Result<(), Trouble> {
        let found = self.find(id)?;
        if self.plan.loader == Loader::Hmm {
            return self.list_file().turn(&found.note.files, on);
        }
        let (from, to) = if on {
            (&self.off, &self.dir)
        } else {
            (&self.dir, &self.off)
        };
        std::fs::create_dir_all(to)?;
        for file in &found.note.files {
            let source = from.join(file);
            if !source.exists() {
                continue;
            }
            let target = to.join(file);
            if target.exists() {
                return Err(Trouble::Taken(file.clone()));
            }
            std::fs::rename(source, target)?;
        }
        Ok(())
    }

    pub fn remove(&self, id: &str) -> Result<(), Trouble> {
        let found = self.find(id)?;
        if self.plan.loader == Loader::Hmm {
            let list = self.list_file();
            let folders: Vec<PathBuf> = list
                .read()
                .mods
                .iter()
                .filter(|m| found.note.files.contains(&m.id))
                .filter_map(|m| m.ini.parent().map(Path::to_path_buf))
                // only what is in this port's own mods folder
                .filter(|dir| dir.parent() == Some(&self.dir))
                .collect();
            list.forget(&found.note.files)?;
            for folder in folders {
                remove(&folder)?;
            }
        } else {
            for file in &found.note.files {
                remove(&self.dir.join(file))?;
                remove(&self.off.join(file))?;
            }
        }
        let mut notes = self.notes();
        if notes.iter().any(|n| n.id == id) {
            notes.retain(|n| n.id != id);
            self.save_notes(&notes)?;
        }
        Ok(())
    }

    /// An empty folder on the same drive, to unpack a download in.
    pub fn workshop(&self) -> std::io::Result<PathBuf> {
        let dir = self
            .dir
            .with_file_name(format!(".marelle-mod-{}", std::process::id()));
        remove(&dir)?;
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    /// The things in `unpacked` this port reads, with the name each takes.
    fn pick(&self, unpacked: &Path, title: &str) -> Vec<(PathBuf, String)> {
        let all = walk(unpacked);
        let named = |dir: &Path| {
            if dir == unpacked {
                folder_name(title)
            } else {
                name_of(dir)
            }
        };
        match self.plan.loader {
            Loader::Nrm | Loader::Otr => {
                let files: Vec<PathBuf> = all
                    .into_iter()
                    .filter(|(path, dir)| !dir && self.plan.takes(path))
                    .map(|(path, _)| path)
                    .collect();
                let library = |p: &PathBuf| {
                    p.extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case(std::env::consts::DLL_EXTENSION))
                };
                // a library alone isn't a mod
                if files.iter().all(library) {
                    return Vec::new();
                }
                let mut seen = BTreeSet::new();
                files
                    .into_iter()
                    .map(|path| (name_of(&path), path))
                    .filter(|(name, _)| seen.insert(name.to_lowercase()))
                    .map(|(name, path)| (path, name))
                    .collect()
            }
            Loader::Hmm => {
                let mut roots: Vec<PathBuf> = Vec::new();
                for (path, dir) in &all {
                    let Some(parent) = path.parent() else {
                        continue;
                    };
                    if !dir
                        && name_of(path).eq_ignore_ascii_case("mod.ini")
                        && !roots.iter().any(|r| parent.starts_with(r))
                    {
                        roots.push(parent.to_path_buf());
                    }
                }
                roots.into_iter().map(|r| (r.clone(), named(&r))).collect()
            }
            Loader::Folder => {
                let root = if self.plan.starts_with.is_empty() {
                    // inside the one folder the archive is made of
                    let mut root = unpacked.to_path_buf();
                    while let [only] = names(&root).as_slice()
                        && root.join(only).is_dir()
                    {
                        root = root.join(only);
                    }
                    (!names(&root).is_empty()).then_some(root)
                } else {
                    let holders: Vec<&Path> = all
                        .iter()
                        .filter(|(p, _)| self.plan.starts_with.contains(&name_of(p).to_lowercase()))
                        .filter_map(|(p, _)| p.parent())
                        .collect();
                    let depth = |p: &Path| p.components().count();
                    holders.first().and_then(|first| {
                        let clear = holders
                            .iter()
                            .all(|h| h == first || depth(h) > depth(first));
                        clear.then(|| first.to_path_buf())
                    })
                };
                root.map(|r| (r, folder_name(title))).into_iter().collect()
            }
        }
    }

    /// Puts what `unpacked` holds in the mods folder, on, in the place of
    /// an earlier version. `note.files` is filled here.
    pub fn install(&self, unpacked: &Path, mut note: Note) -> Result<Note, Trouble> {
        let picked = self.pick(unpacked, &note.name);
        if picked.is_empty() {
            return Err(Trouble::NoMod);
        }
        let before: Option<Installed> = self
            .list()
            .into_iter()
            .find(|m| !m.own && m.note.id == note.id);
        let hedge = self.plan.loader == Loader::Hmm;
        for (_, name) in &picked {
            let there = self.dir.join(name).exists() || self.off.join(name).exists();
            let mine = before.as_ref().is_some_and(|b| {
                b.note.files.contains(name) || (hedge && b.note.files.contains(&hedge::id(name)))
            });
            if there && !mine {
                return Err(Trouble::Taken(name.clone()));
            }
        }
        if let Some(before) = &before {
            self.remove(&before.note.id)?;
        }
        std::fs::create_dir_all(&self.dir)?;
        let mut lists = Vec::new();
        note.files.clear();
        for (source, name) in picked {
            let target = self.dir.join(&name);
            std::fs::rename(&source, &target)?;
            if hedge {
                lists.push((hedge::id(&name), target.join("mod.ini")));
                note.files.push(hedge::id(&name));
            } else {
                note.files.push(name);
            }
        }
        if hedge {
            self.list_file().add(&lists)?;
        }
        let mut notes = self.notes();
        notes.retain(|n| n.id != note.id);
        notes.push(note.clone());
        self.save_notes(&notes)?;
        Ok(note)
    }
}

/// Hedge Mod Manager's files: `cpkredir.ini` names the list, `ModsDB.ini`,
/// which has every mod and the ones that are on.
mod hedge {
    use std::path::{Path, PathBuf};

    use super::Trouble;

    /// The key of a mod Marelle adds to the list.
    pub fn id(folder: &str) -> String {
        format!("marelle.{}", folder.replace(['=', '"', '[', ']'], " "))
    }

    /// An ini kept line by line, so what isn't changed stays as it was.
    #[derive(Default)]
    pub struct Ini(Vec<String>);

    fn section_of(line: &str) -> Option<&str> {
        line.trim().strip_prefix('[')?.strip_suffix(']')
    }

    fn pair(line: &str) -> Option<(&str, &str)> {
        let line = line.trim();
        if line.starts_with(';') || line.starts_with('#') {
            return None;
        }
        let (key, value) = line.split_once('=')?;
        let value = value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(value);
        Some((key.trim(), value))
    }

    impl Ini {
        pub fn read(path: &Path) -> Option<Ini> {
            let bytes = std::fs::read(path).ok()?;
            let text = String::from_utf8_lossy(&bytes);
            Some(Ini(text
                .trim_start_matches('\u{feff}')
                .lines()
                .map(str::to_string)
                .collect()))
        }

        pub fn write(&self, path: &Path) -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(path, self.0.join("\r\n") + "\r\n")
        }

        pub fn pairs(&self, section: &str) -> Vec<(String, String)> {
            let mut inside = false;
            let mut found = Vec::new();
            for line in &self.0 {
                if let Some(name) = section_of(line) {
                    inside = name == section;
                } else if inside && let Some((key, value)) = pair(line) {
                    found.push((key.to_string(), value.to_string()));
                }
            }
            found
        }

        pub fn get(&self, section: &str, key: &str) -> Option<String> {
            self.pairs(section)
                .into_iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v)
        }

        /// Drops the keys of `section` that `gone` picks.
        pub fn drop_keys(&mut self, section: &str, gone: impl Fn(&str) -> bool) {
            let mut inside = false;
            self.0.retain(|line| {
                if let Some(name) = section_of(line) {
                    inside = name == section;
                    return true;
                }
                !(inside && pair(line).is_some_and(|(key, _)| gone(key)))
            });
        }

        pub fn set(&mut self, section: &str, key: &str, value: &str) {
            let line = format!("{key}=\"{value}\"");
            let mut inside = false;
            let mut end = None;
            for (i, l) in self.0.iter_mut().enumerate() {
                if let Some(name) = section_of(l) {
                    inside = name == section;
                    if inside {
                        end = Some(i + 1);
                    }
                } else if inside {
                    if pair(l).is_some_and(|(k, _)| k == key) {
                        *l = line;
                        return;
                    }
                    if !l.trim().is_empty() {
                        end = Some(i + 1);
                    }
                }
            }
            match end {
                Some(at) => self.0.insert(at, line),
                None => {
                    self.0.push(format!("[{section}]"));
                    self.0.push(line);
                }
            }
        }
    }

    pub struct Entry {
        pub id: String,
        pub ini: PathBuf,
    }

    #[derive(Default)]
    pub struct List {
        pub mods: Vec<Entry>,
        pub active: Vec<String>,
    }

    pub fn title(ini: &Path) -> Option<String> {
        let ini = Ini::read(ini)?;
        ini.get("Desc", "Title").filter(|t| !t.is_empty())
    }

    pub struct Files {
        /// Where `cpkredir.ini` is written
        config: PathBuf,
        list: PathBuf,
    }

    impl Files {
        pub fn find(install: &Path, user: Option<&str>, mods: &Path) -> Files {
            let own = match (user, dirs::config_dir()) {
                (Some(user), Some(roaming)) if !install.join("portable.txt").exists() => {
                    roaming.join(user).join("cpkredir.ini")
                }
                _ => install.join("cpkredir.ini"),
            };
            Files::at(own, install, mods)
        }

        /// The game reads its user folder's file first, then the one
        /// beside it.
        pub fn at(own: PathBuf, install: &Path, mods: &Path) -> Files {
            let beside = install.join("cpkredir.ini");
            let config = if !own.is_file() && beside.is_file() {
                beside
            } else {
                own
            };
            let list = Ini::read(&config)
                .and_then(|ini| ini.get("CPKREDIR", "ModsDbIni"))
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .unwrap_or_else(|| mods.join("ModsDB.ini"));
            Files { config, list }
        }

        pub fn read(&self) -> List {
            let Some(ini) = Ini::read(&self.list) else {
                return List::default();
            };
            let main = ini.pairs("Main");
            let value = |key: &str| main.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
            let count: usize = value("ActiveModCount")
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
            List {
                active: (0..count.min(10_000))
                    .filter_map(|i| value(&format!("ActiveMod{i}")))
                    .collect(),
                mods: ini
                    .pairs("Mods")
                    .into_iter()
                    .map(|(id, path)| Entry {
                        id,
                        ini: PathBuf::from(path),
                    })
                    .collect(),
            }
        }

        fn write(&self, active: &[String], change: impl FnOnce(&mut Ini)) -> Result<(), Trouble> {
            let mut ini = Ini::read(&self.list).unwrap_or_default();
            ini.drop_keys("Main", |key| {
                key.strip_prefix("ActiveMod")
                    .is_some_and(|n| n.parse::<usize>().is_ok())
            });
            ini.set("Main", "ActiveModCount", &active.len().to_string());
            for (i, id) in active.iter().enumerate() {
                ini.set("Main", &format!("ActiveMod{i}"), id);
            }
            change(&mut ini);
            ini.write(&self.list)?;
            // the game looks for the list only when this file names it
            let mut config = Ini::read(&self.config).unwrap_or_default();
            let list = self.list.to_string_lossy();
            if config.get("CPKREDIR", "ModsDbIni").as_deref() != Some(&*list) {
                if config.get("CPKREDIR", "Enabled").is_none() {
                    config.set("CPKREDIR", "Enabled", "1");
                }
                config.set("CPKREDIR", "ModsDbIni", &list);
                config.write(&self.config)?;
            }
            Ok(())
        }

        /// Adds mods to the list, on, before the others.
        pub fn add(&self, mods: &[(String, PathBuf)]) -> Result<(), Trouble> {
            let mut active = self.read().active;
            active.retain(|id| !mods.iter().any(|(new, _)| new == id));
            active.splice(0..0, mods.iter().map(|(id, _)| id.clone()));
            self.write(&active, |ini| {
                for (id, path) in mods {
                    ini.set("Mods", id, &path.to_string_lossy());
                }
            })
        }

        pub fn turn(&self, ids: &[String], on: bool) -> Result<(), Trouble> {
            let mut active = self.read().active;
            active.retain(|id| !ids.contains(id));
            if on {
                active.splice(0..0, ids.iter().cloned());
            }
            self.write(&active, |_| {})
        }

        pub fn forget(&self, ids: &[String]) -> Result<(), Trouble> {
            let mut active = self.read().active;
            active.retain(|id| !ids.contains(id));
            self.write(&active, |ini| {
                ini.drop_keys("Mods", |key| ids.iter().any(|id| id == key))
            })
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_players_own_list_is_kept() {
            let dir = std::env::temp_dir().join(format!("marelle-hedge-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let mods = dir.join("mods");
            std::fs::create_dir_all(&mods).unwrap();
            let list = mods.join("ModsDB.ini");
            std::fs::write(
                &list,
                "; by HMM\r\n[Main]\r\nReverseLoadOrder=0\r\nActiveModCount=1\r\nActiveMod0=\"abc\"\r\nFavoriteModCount=0\r\n[Mods]\r\nabc=\"C:\\x\\mod.ini\"\r\n[Codes]\r\nCodeCount=0\r\n",
            )
            .unwrap();
            let files = Files::at(dir.join("user/cpkredir.ini"), &dir, &mods);
            files
                .add(&[("marelle.New".into(), mods.join("New/mod.ini"))])
                .unwrap();
            let read = files.read();
            assert_eq!(read.active, ["marelle.New", "abc"]);
            assert_eq!(read.mods.len(), 2);
            files.turn(&["abc".into()], false).unwrap();
            assert_eq!(files.read().active, ["marelle.New"]);
            files.forget(&["marelle.New".into()]).unwrap();
            let text = std::fs::read_to_string(&list).unwrap();
            assert!(text.starts_with("; by HMM\r\n[Main]\r\nReverseLoadOrder=0\r\n"));
            assert!(text.contains("ActiveModCount=\"0\"") && text.contains("FavoriteModCount=0"));
            assert!(
                text.contains("abc=\"C:\\x\\mod.ini\"") && text.contains("[Codes]\r\nCodeCount=0")
            );
            assert!(!text.contains("marelle.New"));
            // the game is told where the list is
            let config = Ini::read(&dir.join("user/cpkredir.ini")).unwrap();
            assert_eq!(
                config.get("CPKREDIR", "ModsDbIni").map(PathBuf::from),
                Some(list)
            );
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn port(name: &str, mods: Value) -> (PathBuf, Shelf) {
        let dir = std::env::temp_dir().join(format!("marelle-mods-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("portable.txt"), "").unwrap();
        let folders = json!([{ "path": "{install}/mods" }]);
        let plan = Plan::read(Some(&mods), Some(&folders)).unwrap();
        let shelf = Shelf::new(plan, &dir).unwrap();
        (dir, shelf)
    }

    fn fill(dir: &Path, files: &[&str]) {
        for file in files {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, file).unwrap();
        }
    }

    fn note(id: &str, name: &str) -> Note {
        Note {
            id: id.into(),
            name: name.into(),
            ..Note::default()
        }
    }

    #[test]
    fn plans_come_from_the_profile() {
        let nrm = json!({ "loader": "nrm", "data": "Zelda64Recompiled",
            "stores": { "thunderstore": "zelda-64-recompiled", "gamebanana": 21763 } });
        let plan = Plan::read(Some(&nrm), None).unwrap();
        assert_eq!(plan.gamebanana, Some(21763));
        assert_eq!(plan.thunderstore.as_deref(), Some("zelda-64-recompiled"));
        let dir = plan.directory(Path::new("C:/nowhere")).unwrap();
        assert!(dir.ends_with("Zelda64Recompiled/mods"));
        // nothing to go by, or a folder that would leave its place
        assert_eq!(Plan::read(Some(&json!(false)), None), None);
        assert_eq!(Plan::read(Some(&json!({ "loader": "nrm" })), None), None);
        let out = json!({ "loader": "nrm", "data": "..\\x" });
        assert_eq!(Plan::read(Some(&out), None), None);
    }

    #[test]
    fn archives_go_in_off_and_out() {
        let (dir, shelf) = port("otr", json!({ "loader": "otr" }));
        fill(
            &dir.join("mods"),
            &["Mine.otr", "custom_mod_files_go_here.txt"],
        );
        let shop = shelf.workshop().unwrap();
        fill(&shop, &["Pack/New.o2r", "Pack/readme.txt", "Extra.OTR"]);
        let put = shelf.install(&shop, note("gb:1", "New pack")).unwrap();
        assert_eq!(put.files, ["Extra.OTR", "New.o2r"]);
        let list = shelf.list();
        assert_eq!(list.len(), 2);
        assert!(list[0].own && list[0].note.name == "Mine" && !list[1].own && list[1].on);

        shelf.turn("gb:1", false).unwrap();
        assert!(!dir.join("mods/New.o2r").exists() && dir.join("mods-off/New.o2r").exists());
        assert!(!shelf.list()[1].on);
        // an update comes back on, without what it no longer has
        let shop = shelf.workshop().unwrap();
        fill(&shop, &["New.o2r"]);
        shelf.install(&shop, note("gb:1", "New pack")).unwrap();
        assert!(dir.join("mods/New.o2r").exists() && !dir.join("mods-off/Extra.OTR").exists());

        // another's file isn't written over
        let shop = shelf.workshop().unwrap();
        fill(&shop, &["Mine.otr"]);
        assert_eq!(
            shelf.install(&shop, note("gb:2", "Clash")),
            Err(Trouble::Taken("Mine.otr".into()))
        );
        fill(&shelf.workshop().unwrap(), &["readme.txt"]);
        assert_eq!(
            shelf.install(&shop, note("gb:3", "Empty")),
            Err(Trouble::NoMod)
        );

        shelf.remove("gb:1").unwrap();
        shelf.turn("file:Mine.otr", false).unwrap();
        assert_eq!(shelf.list().len(), 1);
        assert!(!dir.join("mods/New.o2r").exists() && dir.join("mods-off/Mine.otr").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_mods_are_found_in_their_archive() {
        let (dir, shelf) = port(
            "folder",
            json!({ "loader": "folder", "starts_with": ["romfs"] }),
        );
        let shop = shelf.workshop().unwrap();
        fill(&shop, &["Great/Mod/romfs/a.bin", "Great/screens/1.png"]);
        let put = shelf.install(&shop, note("gb:4", "Great: mod!")).unwrap();
        assert_eq!(put.files, ["Great mod"]);
        assert!(dir.join("mods/Great mod/romfs/a.bin").exists());
        // two of them: which one isn't clear
        let shop = shelf.workshop().unwrap();
        fill(&shop, &["A/romfs/a.bin", "B/romfs/a.bin"]);
        assert_eq!(
            shelf.install(&shop, note("gb:5", "Two")),
            Err(Trouble::NoMod)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
