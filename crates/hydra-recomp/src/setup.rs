//! The setup step of a port (`prepare` in its `recomplauncher.json`): many
//! ports build the game on this PC from the player's own copy, and an update
//! only brings the new builder. This reads the step, remembers what it was
//! last run with, and says when the build is older than the port's files.
//! Running it is `hydra_emulators::recompilation_setup`.
//!
//! The format is RecompLauncher's
//! (`recomplauncher.com/schema/recomplauncher.json`). What Marelle keeps is in
//! [`FILE`], beside the port; a port RecompLauncher set up is known from its
//! `library.json` (`set_up`, `setup_inputs`).

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::fetch::{read_json, write_json};
use crate::manifest;

/// Marelle's record of the last build, in the port's folder.
pub const FILE: &str = ".marelle-setup.json";

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Manifest {
    inputs: Vec<Input>,
    prepare: Option<Step>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Step {
    program: Vec<String>,
    args: Vec<String>,
    done: Vec<String>,
    env: BTreeMap<String, String>,
    keeps_copy: bool,
    /// Seconds
    timeout: Option<u64>,
    options: Vec<Choice>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Choice {
    id: String,
    args: Vec<String>,
    os: Vec<String>,
    gpu: Option<String>,
    license: Option<serde_json::Value>,
    default: Option<bool>,
    required: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Input {
    pub id: String,
    pub label: String,
    role: Option<String>,
    optional: bool,
    formats: Vec<Format>,
    shared: Option<String>,
    destination: Option<String>,
    into: Option<String>,
    extract: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Format {
    #[serde(rename = "type")]
    kind: String,
    extensions: Vec<String>,
}

impl Input {
    /// It is put somewhere before the step, which only RecompLauncher does.
    fn is_placed(&self) -> bool {
        self.shared.is_some()
            || self.destination.is_some()
            || self.into.is_some()
            || self.extract.is_some()
    }

    /// Only a folder will do.
    pub fn folder_only(&self) -> bool {
        !self.formats.is_empty() && self.formats.iter().all(|f| f.kind == "folder")
    }

    /// The files it can be; none: any.
    pub fn extensions(&self) -> Vec<String> {
        let files = || self.formats.iter().filter(|f| f.kind != "folder");
        if files().any(|f| f.extensions.is_empty()) {
            return Vec::new();
        }
        files().flat_map(|f| f.extensions.clone()).collect()
    }
}

/// What the port was last built with.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Record {
    /// The port's version when it was built
    pub version: String,
    /// The player's files, by input id
    pub inputs: BTreeMap<String, String>,
    /// The ticked options; none when it isn't known
    pub options: Option<Vec<String>>,
    /// A build that was started and hasn't ended well
    pub pending: bool,
}

impl Record {
    pub fn read(install: &Path) -> Option<Self> {
        read_json(&install.join(FILE))
    }

    pub fn write(&self, install: &Path) -> std::io::Result<()> {
        write_json(&install.join(FILE), self)
    }

    fn is_of(&self, version: &str) -> bool {
        same_version(&self.version, version)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    /// The player's file for this input is gone, or was never told
    Missing(String),
    /// Something only the port's own setup can do
    ByHand(&'static str),
}

/// The step, ready to be started.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub done: Vec<PathBuf>,
    /// Seconds
    pub timeout: Option<u64>,
}

pub struct Setup {
    install: PathBuf,
    inputs: Vec<Input>,
    step: Step,
}

/// A path of the release: inside the port's folder, whatever it says.
fn inside(install: &Path, relative: &str) -> Option<PathBuf> {
    let path = Path::new(relative);
    let plain = path
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    (plain && !relative.trim().is_empty()).then(|| install.join(path))
}

/// A program for this system: a `.exe`, `.cmd` or `.bat` on Windows only.
fn for_this_system(program: &str) -> bool {
    let name = program.to_ascii_lowercase();
    let windows = [".exe", ".cmd", ".bat"].iter().any(|e| name.ends_with(e));
    windows == cfg!(windows)
}

fn same_version(a: &str, b: &str) -> bool {
    let plain = |v: &str| v.trim().trim_start_matches(['v', 'V']).to_lowercase();
    plain(a) == plain(b)
}

/// The setup step of the port installed in `install`, if it has one.
pub fn read(install: &Path) -> Option<Setup> {
    let manifest: Manifest = read_json(&install.join(manifest::FILE))?;
    let step = manifest.prepare.filter(|s| !s.program.is_empty())?;
    Some(Setup {
        install: install.to_path_buf(),
        inputs: manifest.inputs,
        step,
    })
}

impl Setup {
    pub fn input(&self, id: &str) -> Option<&Input> {
        self.inputs.iter().find(|i| i.id == id)
    }

    /// The game itself: what `{game}` names too.
    fn main(&self) -> Option<&Input> {
        let role = |role: &str| {
            self.inputs
                .iter()
                .find(|i| i.role.as_deref() == Some(role) && !i.optional)
        };
        self.input("game")
            .or_else(|| role("game"))
            .or_else(|| role("disc"))
            .or_else(|| self.inputs.iter().find(|i| !i.optional))
    }

    fn done_paths(&self) -> Vec<PathBuf> {
        let expand = |p: &String| PathBuf::from(manifest::expand(p, &self.install));
        self.step.done.iter().map(expand).collect()
    }

    /// Everything the step leaves is there. False when it doesn't say.
    pub fn is_built(&self) -> bool {
        let done = self.done_paths();
        !done.is_empty() && done.iter().all(|p| p.exists())
    }

    /// Whether the build is older than `version`, the port's files. A port
    /// that was never built this way, or whose own program has built it
    /// differently since (what the step leaves is gone), is left alone: that
    /// program looks after its build.
    pub fn is_behind(&self, record: &Record, version: &str) -> bool {
        if record.pending {
            return true;
        }
        let built = self.is_built() || self.step.done.is_empty();
        built && !record.version.is_empty() && !record.is_of(version)
    }

    /// The step filled in with what `record` remembers.
    pub fn plan(&self, record: &Record) -> Result<Run, Problem> {
        let program = self
            .step
            .program
            .iter()
            .filter(|p| for_this_system(p))
            .filter_map(|p| inside(&self.install, p))
            .find(|p| p.is_file())
            .ok_or(Problem::ByHand("no program for this system"))?;

        let main = self.main().map(|i| i.id.clone());
        let mut files: BTreeMap<&str, &str> = BTreeMap::new();
        for input in &self.inputs {
            let is_main = main.as_deref() == Some(input.id.as_str());
            match record.inputs.get(&input.id) {
                Some(path) if Path::new(path).exists() => {
                    files.insert(&input.id, path);
                }
                // the build folder holds what it needs of the copy
                _ if is_main && self.step.keeps_copy && self.is_built() => {}
                // never asked for: an extra left out, or a file only another
                // kind of copy needs
                None if input.optional || !record.inputs.is_empty() && !is_main => {}
                _ if input.is_placed() => return Err(Problem::ByHand("a file to put in place")),
                _ => return Err(Problem::Missing(input.id.clone())),
            }
        }

        let mut args = self.step.args.clone();
        for option in &self.step.options {
            let on = match &record.options {
                Some(ticked) => ticked.contains(&option.id),
                None => {
                    let os = if cfg!(windows) { "windows" } else { "linux" };
                    option.default != Some(false)
                        && option.license.is_none()
                        && option.gpu.is_none()
                        && (option.os.is_empty() || option.os.iter().any(|o| o == os))
                }
            };
            if on {
                args.extend(option.args.iter().cloned());
            } else if option.required {
                // terms only the player can accept
                return Err(Problem::ByHand("terms to accept"));
            }
        }

        // none: it names a file there is none of, and is left out
        let fill = |value: &str| -> Option<String> {
            let mut text = value.to_string();
            if let Some(main) = &main {
                text = text.replace("{game}", &format!("{{input:{main}}}"));
            }
            for input in &self.inputs {
                let name = format!("{{input:{}}}", input.id);
                if text.contains(&name) {
                    text = text.replace(&name, files.get(input.id.as_str())?);
                }
            }
            Some(manifest::expand(&text, &self.install))
        };
        let reserved = |name: &str| {
            let name = name.to_ascii_uppercase();
            name.starts_with("RECOMPLAUNCHER_")
                || ["PATH", "TEMP", "TMP", "TMPDIR"].contains(&name.as_str())
        };
        Ok(Run {
            program,
            args: args.iter().filter_map(|a| fill(a)).collect(),
            env: self
                .step
                .env
                .iter()
                .filter(|(name, _)| !reserved(name))
                .filter_map(|(name, value)| Some((name.clone(), fill(value)?)))
                .collect(),
            done: self.done_paths(),
            timeout: self.step.timeout,
        })
    }
}

/// How far the step is, from a line it printed: `progress <0-1> <text>`.
pub fn progress(line: &str) -> Option<(f32, String)> {
    let rest = line.trim().strip_prefix("progress ")?.trim_start();
    let (part, text) = rest.split_once(' ').unwrap_or((rest, ""));
    let part: f32 = part.parse().ok()?;
    (0. ..=1.)
        .contains(&part)
        .then(|| (part, text.trim().to_string()))
}

/// The input whose file the step refused: `wrong-input <id> <reason>`.
pub fn wrong_input(line: &str) -> Option<(String, String)> {
    let rest = line.trim().strip_prefix("wrong-input ")?.trim_start();
    let (id, reason) = rest.split_once(' ').unwrap_or((rest, ""));
    (!id.is_empty()).then(|| (id.to_string(), reason.trim().to_string()))
}

/// What is known of the build of the port in `install`: Marelle's record,
/// else RecompLauncher's when it is the one that built it.
pub fn record(install: &Path) -> Option<Record> {
    Record::read(install).or_else(|| launcher_record(install))
}

fn launcher_record(install: &Path) -> Option<Record> {
    crate::launcher_library::set_up(&crate::launcher_library::default_roots(), install)
}

/// RecompLauncher has built `version` since Marelle's record was written.
pub fn built_by_launcher(install: &Path, version: &str) -> bool {
    launcher_record(install).is_some_and(|r| r.is_of(version))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Port(PathBuf);

    impl Port {
        fn new(name: &str, manifest: serde_json::Value) -> Self {
            let dir =
                std::env::temp_dir().join(format!("marelle-setup-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let port = Port(dir);
            port.file("tool/build.exe");
            port.file("tool/build");
            port.write(manifest::FILE, &manifest.to_string());
            port
        }
        fn write(&self, name: &str, text: &str) {
            let path = self.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        fn file(&self, name: &str) -> String {
            self.write(name, "x");
            self.0.join(name).to_string_lossy().into_owned()
        }
        fn setup(&self) -> Setup {
            read(&self.0).unwrap()
        }
    }

    impl Drop for Port {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn manifest() -> serde_json::Value {
        serde_json::json!({
            "inputs": [
                { "id": "game", "formats": [{ "type": "file", "extensions": ["nup"] }, { "type": "folder" }] },
                { "id": "keys", "role": "key", "formats": [{ "type": "file", "extensions": ["keys"] }] },
                { "id": "dlc1", "role": "dlc", "optional": true }
            ],
            "prepare": {
                "program": ["../evil.exe", "tool/build.exe", "tool/build"],
                "args": ["--from={input:game}", "--keys={input:keys}", "--dlc={input:dlc1}", "--out", "{data}/out"],
                "env": { "PATH": "x", "ROOT": "{install}" },
                "done": ["{data}/out/game.bin"],
                "options": [
                    { "id": "all", "args": ["--all"], "default": false },
                    { "id": "fast", "args": ["--fast"] },
                    { "id": "dlss", "args": ["--dlss"], "license": { "name": "NVIDIA" } }
                ]
            }
        })
    }

    #[test]
    fn a_build_older_than_the_files_is_behind() {
        let port = Port::new("behind", manifest());
        let mut record = Record {
            version: "v1.0".into(),
            ..Record::default()
        };
        // nothing of the step is there: the port builds itself another way
        assert!(!port.setup().is_behind(&record, "1.1"));
        port.file("out/game.bin");
        assert!(port.setup().is_behind(&record, "1.1"));
        assert!(!port.setup().is_behind(&record, "1.0"));
        // stopped halfway: to do again, even at the same version
        record.pending = true;
        assert!(port.setup().is_behind(&record, "1.0"));
        assert!(!port.setup().is_behind(&Record::default(), "1.1"));
    }

    #[test]
    fn the_step_gets_the_player_s_files() {
        let port = Port::new("plan", manifest());
        let game = port.file("copy.nup");
        let mut record = Record {
            inputs: BTreeMap::from([("game".to_string(), game.clone())]),
            ..Record::default()
        };
        let run = port.setup().plan(&record).unwrap();
        assert!(run.program.starts_with(port.0.join("tool")));
        let root = port.0.to_string_lossy().into_owned();
        // no keys were asked for this copy, no DLC, and no license is
        // accepted for the player
        assert_eq!(
            run.args,
            [
                format!("--from={game}"),
                "--out".into(),
                format!("{root}/out"),
                "--fast".into()
            ]
        );
        assert_eq!(run.env, BTreeMap::from([("ROOT".to_string(), root)]));
        record.options = Some(vec!["dlss".into()]);
        let args = port.setup().plan(&record).unwrap().args;
        assert_eq!(args.last().unwrap(), "--dlss");
        assert!(!args.contains(&"--fast".to_string()));
        // a DLC that was built in and is gone is asked for, not dropped
        record.inputs.insert("dlc1".into(), "gone".into());
        let missing = Problem::Missing("dlc1".into());
        assert_eq!(port.setup().plan(&record), Err(missing));
        let missing = Problem::Missing("game".into());
        assert_eq!(port.setup().plan(&Record::default()), Err(missing));
    }

    #[test]
    fn a_port_that_keeps_the_copy_builds_without_it() {
        let mut manifest = manifest();
        manifest["prepare"]["keeps_copy"] = true.into();
        let port = Port::new("keeps", manifest);
        let record = Record {
            inputs: BTreeMap::from([("game".to_string(), "gone".to_string())]),
            ..Record::default()
        };
        assert!(port.setup().plan(&record).is_err());
        port.file("out/game.bin");
        assert_eq!(port.setup().plan(&record).unwrap().args[0], "--out");
    }

    #[test]
    fn what_only_the_player_can_do_is_left_to_them() {
        let mut terms = manifest();
        terms["prepare"]["options"][2]["required"] = true.into();
        let port = Port::new("terms", terms);
        let record = Record {
            inputs: BTreeMap::from([("game".to_string(), port.file("copy.nup"))]),
            ..Record::default()
        };
        let plan = port.setup().plan(&record);
        assert!(matches!(plan, Err(Problem::ByHand(_))));

        let mut placed = manifest();
        placed["inputs"][0]["into"] = "game".into();
        let port = Port::new("placed", placed);
        let plan = port.setup().plan(&Record::default());
        assert!(matches!(plan, Err(Problem::ByHand(_))));
    }

    #[test]
    fn lines_of_the_step() {
        let line = progress("progress 0.25 Translating shaders").unwrap();
        assert_eq!(line, (0.25, "Translating shaders".to_string()));
        assert_eq!(progress("progress 1").unwrap().0, 1.);
        assert_eq!(progress("progress 12 400"), None);
        assert_eq!(progress("compiling"), None);
        let refused = wrong_input("wrong-input game not version 1.0.5").unwrap();
        assert_eq!(refused, ("game".into(), "not version 1.0.5".into()));
    }

    #[test]
    fn what_to_pick() {
        let port = Port::new("pick", manifest());
        let setup = port.setup();
        let game = setup.input("game").unwrap();
        assert!(!game.folder_only());
        assert_eq!(game.extensions(), ["nup"]);
        assert!(setup.input("dlc1").unwrap().extensions().is_empty());
    }
}
