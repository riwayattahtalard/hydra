//! Dev-OS fork: builds a catalog port's game again after an update, with the
//! step its authors give (`hydra_recomp::setup`). An update only brings the
//! new builder: without this the player keeps the game of the version before.
//!
//! The step runs without a window and at a low priority, and tells how far it
//! is through the ports' `Event::Prepare`. Play waits for it. Stopped or
//! failed, the build is due again: most ports go on from where they were.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use hydra_db::Db;
use hydra_recomp::setup::{self, Problem, Record, Run};

use crate::recompilation::{self as recomp, ActionResult, PrepareStep, Ref};

/// For a step that doesn't say how long it may take.
const TIMEOUT: Duration = Duration::from_secs(6 * 60 * 60);
/// A step may leave the end of its work to a program it started.
const HANDED_OFF: Duration = Duration::from_secs(120);
/// The lines kept to say why it failed.
const LAST_LINES: usize = 10;

/// The builds under way: their process, once it is started.
static RUNNING: Mutex<Option<HashMap<String, Option<u32>>>> = Mutex::new(None);
/// The builds the player stopped.
static STOPPED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
/// How the last build of a port ended.
static ENDED: Mutex<Option<HashMap<String, ActionResult>>> = Mutex::new(None);

fn with<T: Default, R>(set: &Mutex<Option<T>>, act: impl FnOnce(&mut T) -> R) -> R {
    act(set
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(T::default))
}

/// A file of the player's that the build needs and doesn't have.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub id: String,
    pub label: String,
    pub folder: bool,
    pub extensions: Vec<String>,
}

/// What stands before a build that is due.
#[derive(Clone, Debug, PartialEq)]
pub enum Need {
    Nothing,
    File(Wanted),
    /// Only the program that set the port up can do it again
    ByHand,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Due {
    /// The version the game was built with
    pub built: String,
    pub need: Need,
}

/// The build of the port in `install`, when it is older than its files.
pub fn due(slug: &str, install: &Path, version: &str) -> Option<Due> {
    if hydra_recomp::hosts::has_own_launcher(slug) {
        return None;
    }
    let step = setup::read(install)?;
    let record = setup::record(install)?;
    if !step.is_behind(&record, version)
        || !record.pending && setup::built_by_launcher(install, version)
    {
        return None;
    }
    let need = match step.plan(&record) {
        Ok(_) => Need::Nothing,
        Err(Problem::ByHand(why)) => {
            log::info!("[recomp-setup] {slug} has to be set up by hand: {why}");
            Need::ByHand
        }
        Err(Problem::Missing(id)) => {
            let input = step.input(&id);
            Need::File(Wanted {
                label: input.map(|i| i.label.clone()).unwrap_or_default(),
                folder: input.is_some_and(|i| i.folder_only())
                    // it was a folder the last time
                    || record.inputs.get(&id).is_some_and(|p| Path::new(p).extension().is_none()),
                extensions: input.map(|i| i.extensions()).unwrap_or_default(),
                id,
            })
        }
    };
    Some(Due {
        built: record.version,
        need,
    })
}

/// Before the new files are there: which version the game was built with, for
/// a port whose build nobody wrote down.
pub(crate) fn note_build(install: &Path, version: &str) {
    if version.is_empty() || Record::read(install).is_some() {
        return;
    }
    if !setup::read(install).is_some_and(|s| s.is_built()) {
        return;
    }
    let record = setup::record(install).unwrap_or_else(|| Record {
        version: version.to_string(),
        ..Record::default()
    });
    if let Err(error) = record.write(install) {
        log::warn!("[recomp-setup] {}: {error}", install.display());
    }
}

/// Remembers the file the player picked for the build.
pub fn give(install: &Path, id: &str, path: &Path) -> bool {
    let mut record = setup::record(install).unwrap_or_default();
    record
        .inputs
        .insert(id.to_string(), path.to_string_lossy().into_owned());
    record.write(install).is_ok()
}

/// Builds the port again. Blocking: run it on a worker.
pub fn build(db: &Db, r: &Ref, downloads: &Path) -> ActionResult {
    let state = recomp::install_state(db, r, downloads);
    let Some(install) = state.install_path.map(PathBuf::from) else {
        return ActionResult::fail("not_installed");
    };
    if recomp::is_open(r, state.executable_path.as_deref()) {
        return ActionResult::fail("running");
    }
    if !recomp::claim_build(&r.slug) {
        return ActionResult::fail("already_installing");
    }
    build_claimed(r, &install, &state.version.unwrap_or_default())
}

/// [`build`], once the port is kept from being played or changed.
pub(crate) fn build_claimed(r: &Ref, install: &Path, version: &str) -> ActionResult {
    let slug = r.slug.as_str();
    with(&STOPPED, |s| s.remove(slug));
    with(&RUNNING, |m| m.insert(slug.to_string(), None));
    recomp::prepare_progress(slug, "running", &PrepareStep::default());
    let started = Instant::now();
    let result = attempt(slug, install, version);
    with(&RUNNING, |m| m.remove(slug));
    let result = match result {
        Ok(()) => {
            log::info!(
                "[recomp-setup] {slug} built for {version} in {} s",
                started.elapsed().as_secs()
            );
            ActionResult::ok()
        }
        Err((reason, detail)) => {
            log::error!("[recomp-setup] {slug}: {reason}: {detail}");
            ActionResult {
                warning: Some(detail).filter(|d| !d.is_empty()),
                ..ActionResult::fail(reason)
            }
        }
    };
    with(&ENDED, |m| m.insert(slug.to_string(), result.clone()));
    recomp::release_build(slug);
    // a build the player stopped is no failure to tell
    let phase = match result.reason.as_deref() {
        None => "done",
        Some("setup_stopped") => "stopped",
        Some(_) => "error",
    };
    recomp::prepare_progress(slug, phase, &PrepareStep::default());
    result
}

/// Forgets how the last build ended, before a new one is started elsewhere.
pub(crate) fn expect(slug: &str) {
    with(&ENDED, |m| m.remove(slug));
}

/// Waits for the build an update started (`ActionResult::preparing`).
pub fn wait(slug: &str) -> ActionResult {
    loop {
        if let Some(result) = with(&ENDED, |m| m.get(slug).cloned()) {
            return result;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// Stops a build under way; it stays due.
pub fn stop(slug: &str) {
    let Some(process) = with(&RUNNING, |m| m.get(slug).copied()) else {
        return;
    };
    with(&STOPPED, |s| s.insert(slug.to_string()));
    if let Some(pid) = process {
        kill(pid);
    }
}

/// App exit: no build goes on without the app.
pub fn stop_all() {
    let slugs: Vec<String> = with(&RUNNING, |m| m.keys().cloned().collect());
    for slug in slugs {
        stop(&slug);
    }
}

fn kill(pid: u32) {
    if cfg!(windows) {
        crate::process_tree::kill_windows_process_tree(pid, "recompilation setup");
    } else {
        // the step's own group: the tools it started too
        let _ = hydra_core::process::command("kill")
            .args(["-TERM", "--", &format!("-{pid}")])
            .status();
    }
}

type Failure = (&'static str, String);

fn attempt(slug: &str, install: &Path, version: &str) -> Result<(), Failure> {
    let step = setup::read(install).ok_or(("setup_failed", String::new()))?;
    let mut record = setup::record(install).unwrap_or_default();
    let run = step.plan(&record).map_err(|problem| match problem {
        Problem::Missing(id) => ("setup_copy", id),
        Problem::ByHand(why) => ("setup_by_hand", why.to_string()),
    })?;
    if hydra_core::test_mode::block("recompilation setup") {
        return Err(("setup_failed", "test run".into()));
    }
    let save = |record: &Record| {
        record
            .write(install)
            .map_err(|e| ("install_folder_unwritable", e.to_string()))
    };
    record.pending = true;
    save(&record)?;
    let mut last = PrepareStep::default();
    let ended = run_step(
        &run,
        &std::env::temp_dir().join(format!("marelle-setup-{slug}-{}", std::process::id())),
        &|| with(&STOPPED, |s| s.contains(slug)),
        &|pid| {
            with(&RUNNING, |m| m.insert(slug.to_string(), Some(pid)));
        },
        &mut |part, text| {
            let next = PrepareStep {
                percent: Some((part * 100.) as u32),
                title: Some(text).filter(|t| !t.is_empty()),
                ..PrepareStep::default()
            };
            // whole percents: one draw each
            if next != last {
                recomp::prepare_progress(slug, "running", &next);
                last = next;
            }
        },
    );
    match ended {
        Ok(()) => {
            record.version = version.to_string();
            record.pending = false;
            save(&record)
        }
        Err(Ended::Stopped) => Err(("setup_stopped", String::new())),
        Err(Ended::WrongInput(id, why)) => {
            // asked again
            record.inputs.remove(&id);
            save(&record)?;
            Err(("setup_copy", why))
        }
        Err(Ended::Failed(why)) => Err(("setup_failed", why)),
    }
}

#[derive(Debug, PartialEq)]
enum Ended {
    Stopped,
    WrongInput(String, String),
    /// With the last line it printed
    Failed(String),
}

/// Each line of `from`, in whatever encoding, to `to`.
fn read_lines(from: impl Read + Send + 'static, to: mpsc::Sender<String>) {
    std::thread::spawn(move || {
        let mut from = BufReader::new(from);
        let mut line = Vec::new();
        while from.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
            let text = String::from_utf8_lossy(&line).trim().to_string();
            line.clear();
            if !text.is_empty() && to.send(text).is_err() {
                return;
            }
        }
    });
}

fn start(run: &Run, temp: &Path) -> std::io::Result<Child> {
    let mut command = hydra_core::process::command(&run.program);
    command
        .args(&run.args)
        .envs(&run.env)
        .env("TEMP", temp)
        .env("TMP", temp)
        .env("TMPDIR", temp)
        .current_dir(run.program.parent().unwrap_or(Path::new(".")))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x4000;
        command.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command.spawn()
}

fn run_step(
    run: &Run,
    temp: &Path,
    stopped: &dyn Fn() -> bool,
    on_start: &dyn Fn(u32),
    on_progress: &mut dyn FnMut(f32, String),
) -> Result<(), Ended> {
    let failed = |e: std::io::Error| Ended::Failed(e.to_string());
    std::fs::create_dir_all(temp).map_err(failed)?;
    let ended = follow(run, temp, stopped, on_start, on_progress);
    let _ = std::fs::remove_dir_all(temp);
    ended
}

fn follow(
    run: &Run,
    temp: &Path,
    stopped: &dyn Fn() -> bool,
    on_start: &dyn Fn(u32),
    on_progress: &mut dyn FnMut(f32, String),
) -> Result<(), Ended> {
    let mut child = start(run, temp).map_err(|e| Ended::Failed(e.to_string()))?;
    on_start(child.id());
    let (to, lines) = mpsc::channel();
    if let Some(out) = child.stdout.take() {
        read_lines(out, to.clone());
    }
    if let Some(err) = child.stderr.take() {
        read_lines(err, to);
    }
    let deadline = Instant::now() + run.timeout.map_or(TIMEOUT, Duration::from_secs);
    let mut last: Vec<String> = Vec::new();
    let mut refused = None;
    let mut hear = |line: String| {
        if let Some((part, text)) = setup::progress(&line) {
            on_progress(part, text);
            return;
        }
        if let Some(wrong) = setup::wrong_input(&line) {
            refused = Some(wrong);
            return;
        }
        if last.len() == LAST_LINES {
            last.remove(0);
        }
        last.push(line);
    };
    let status = loop {
        match lines.recv_timeout(Duration::from_millis(250)) {
            Ok(line) => hear(line),
            // both pipes are closed: only the end is left to wait for
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        let late = Instant::now() > deadline;
        if late || stopped() {
            kill(child.id());
            let _ = child.wait();
            return Err(if late {
                Ended::Failed("it took too long".into())
            } else {
                Ended::Stopped
            });
        }
        if let Some(status) = child.try_wait().map_err(|e| Ended::Failed(e.to_string()))? {
            break status;
        }
    };
    // what it printed last; a program it left running may hold the pipes
    while let Ok(line) = lines.recv_timeout(Duration::from_millis(200)) {
        hear(line);
    }
    if stopped() {
        return Err(Ended::Stopped);
    }
    if !status.success() {
        log::error!("[recomp-setup] it said last: {}", last.join(" | "));
        return Err(match refused {
            Some((id, why)) => Ended::WrongInput(id, why),
            None => Ended::Failed(last.pop().unwrap_or_else(|| status.to_string())),
        });
    }
    let until = Instant::now() + HANDED_OFF;
    while let Some(missing) = run.done.iter().find(|p| !p.exists()) {
        if stopped() {
            return Err(Ended::Stopped);
        }
        if Instant::now() > until {
            return Err(Ended::Failed(format!("{} is missing", missing.display())));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn shell(script: &str) -> Run {
        let (program, args) = if cfg!(windows) {
            let root = std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into());
            let shell = format!(r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe");
            (shell, vec!["-NoProfile", "-Command", script])
        } else {
            ("/bin/sh".to_string(), vec!["-c", script])
        };
        Run {
            program: program.into(),
            args: args.into_iter().map(str::to_string).collect(),
            env: Default::default(),
            done: Vec::new(),
            timeout: Some(60),
        }
    }

    fn follow_shell(script: &str, stop: &AtomicBool) -> (Result<(), Ended>, Vec<(f32, String)>) {
        static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = COUNT.fetch_add(1, Ordering::SeqCst);
        let temp =
            std::env::temp_dir().join(format!("marelle-setup-test-{}-{n}", std::process::id()));
        let mut seen = Vec::new();
        let ended = run_step(
            &shell(script),
            &temp,
            &|| stop.load(Ordering::SeqCst),
            &|_| {},
            &mut |part, text| {
                seen.push((part, text));
                if script.contains("sleep") {
                    stop.store(true, Ordering::SeqCst);
                }
            },
        );
        assert!(!temp.exists());
        (ended, seen)
    }

    #[test]
    fn a_step_is_followed_to_its_end() {
        let go = AtomicBool::new(false);
        let (ended, seen) =
            follow_shell("echo 'progress 0.5 Shaders'; echo 'progress 1 Done'", &go);
        assert_eq!(ended, Ok(()));
        assert_eq!(seen, [(0.5, "Shaders".into()), (1., "Done".into())]);
        let (ended, _) = follow_shell("echo 'reading'; echo 'no room left'; exit 3", &go);
        assert_eq!(ended, Err(Ended::Failed("no room left".into())));
        let (ended, _) = follow_shell("echo 'wrong-input game too old'; exit 1", &go);
        let wrong = Ended::WrongInput("game".into(), "too old".into());
        assert_eq!(ended, Err(wrong));
    }

    #[test]
    fn a_step_can_be_stopped() {
        let stop = AtomicBool::new(false);
        let started = Instant::now();
        let (ended, _) = follow_shell("echo 'progress 0.1 Long'; sleep 50", &stop);
        assert_eq!(ended, Err(Ended::Stopped));
        assert!(started.elapsed() < Duration::from_secs(30));
    }

    /// Builds the port of a folder for real, for a copy of one:
    /// `HYDRA_SETUP_FOLDER=<folder> cargo test -p hydra-emulators real_setup -- --ignored --nocapture`
    #[test]
    #[ignore = "builds a real port"]
    fn real_setup_builds_the_port_of_a_folder() {
        let install = PathBuf::from(std::env::var_os("HYDRA_SETUP_FOLDER").expect("the folder"));
        let marker = recomp::read_marker(&install).expect("an installed port");
        eprintln!("due: {:?}", due(&marker.slug, &install, &marker.version));
        let r = Ref::parse(&marker.object_id, &marker.slug).unwrap();
        recomp::set_listener(Box::new(|event| {
            if let recomp::Event::Prepare {
                percent,
                title,
                phase,
                ..
            } = event
            {
                eprintln!("{phase} {percent:?} {title:?}");
            }
        }));
        assert!(recomp::claim_build(&r.slug));
        let result = build_claimed(&r, &install, &marker.version);
        eprintln!("{result:?}");
        assert!(result.ok);
        assert_eq!(due(&marker.slug, &install, &marker.version), None);
    }
}
