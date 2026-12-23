//! Dev-OS fork: the user's own server (`server/`), run by the app on this
//! PC until it stands on a Raspberry Pi. It answers this PC alone, starts
//! with the app and stops with it: its input is a pipe that closes when the
//! app is gone, crashed or not.

use std::fs::OpenOptions;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::own_server::{self, Server};

pub const PORT: u16 = 47630;
const FOLDER: &str = "local-server";
const LOG: &str = "local-server.log";
const LOG_MAX: u64 = 4 * 1024 * 1024;
/// How long the first calls of a start wait for the server.
const READY_WAIT: Duration = Duration::from_secs(20);

struct Running {
    child: Option<Child>,
    stopping: bool,
}

static RUNNING: Mutex<Running> = Mutex::new(Running {
    child: None,
    stopping: false,
});
/// Whether calls have to wait: true from the start to the first answer.
static STARTING: AtomicBool = AtomicBool::new(false);
static READY: (Mutex<()>, Condvar) = (Mutex::new(()), Condvar::new());

fn running() -> std::sync::MutexGuard<'static, Running> {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner())
}

/// `server` beside the executable, or the repository's for a build in `target`.
fn server_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let beside = exe.parent();
    let repository = exe
        .ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "target"))
        .and_then(Path::parent);
    beside
        .into_iter()
        .chain(repository)
        .map(|dir| dir.join("server"))
        .find(|dir| dir.join("src/main.ts").is_file() && dir.join("node_modules/ws").is_dir())
}

fn recent_enough(version: &str) -> bool {
    let mut parts = version
        .trim()
        .trim_start_matches('v')
        .split('.')
        .map(|part| part.parse::<u32>().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0)) >= (22, 18)
}

/// The Node shipped beside the server, or the one installed on this PC.
fn node(dir: &Path) -> Option<PathBuf> {
    let shipped = dir.join(if cfg!(windows) { "node.exe" } else { "node" });
    if shipped.is_file() {
        return Some(shipped);
    }
    static INSTALLED: OnceLock<bool> = OnceLock::new();
    INSTALLED
        .get_or_init(|| {
            hidden(&mut Command::new("node"))
                .arg("--version")
                .stdin(Stdio::null())
                .output()
                .is_ok_and(|out| recent_enough(&String::from_utf8_lossy(&out.stdout)))
        })
        .then(|| PathBuf::from("node"))
}

/// Whether this PC can run the server. Not on the UI thread: may ask Node.
pub fn available() -> bool {
    server_dir().is_some_and(|dir| node(&dir).is_some())
}

fn hidden(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // A game comes before the catalogue's download
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
        command.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    }
    command
}

/// The server's data is this folder of the app's own.
fn data_dir(user_data: &Path) -> PathBuf {
    user_data.join(FOLDER)
}

/// The server of this PC: the id its data already has, or a new one.
pub fn choice(user_data: &Path) -> std::io::Result<Server> {
    let dir = data_dir(user_data);
    let file = dir.join("id");
    let known = std::fs::read_to_string(&file)
        .ok()
        .map(|id| id.trim().to_string())
        .filter(|id| own_server::valid_id(id));
    let id = match known {
        Some(id) => id,
        None => {
            let id = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
            std::fs::create_dir_all(&dir)?;
            std::fs::write(&file, &id)?;
            id
        }
    };
    Ok(Server {
        address: format!("http://127.0.0.1:{PORT}"),
        id,
        local: true,
        copy_of: None,
    })
}

/// The port to use this time: the usual one, which a server that is still
/// stopping lets go of within seconds, or any free one.
pub(crate) fn free_port(wanted: u16, patience: Duration) -> Option<u16> {
    let start = Instant::now();
    loop {
        if TcpListener::bind(("127.0.0.1", wanted)).is_ok() {
            return Some(wanted);
        }
        if start.elapsed() >= patience {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let any = TcpListener::bind(("127.0.0.1", 0)).ok()?;
    any.local_addr().ok().map(|address| address.port())
}

fn command(dir: &Path, data: &Path, server: &Server) -> Option<Command> {
    let port = server.address.rsplit(':').next()?;
    let mut command = Command::new(node(dir)?);
    hidden(&mut command)
        .current_dir(dir)
        .arg("--disable-warning=ExperimentalWarning")
        .env("LOCAL", "1")
        .env("HOST", "127.0.0.1")
        .env("PORT", port)
        .env("DATA_DIR", data)
        .env("SERVER_ID", &server.id)
        .env("INVITE_CODE", "")
        .env("PUBLIC_URL", "")
        .env("TRUST_PROXY", "0")
        .env_remove("NODE_OPTIONS");
    Some(command)
}

fn log_file(user_data: &Path) -> Stdio {
    let path = user_data.join(crate::logger::logs_dir_name()).join(LOG);
    let big = std::fs::metadata(&path).is_ok_and(|info| info.len() > LOG_MAX);
    let mut options = OpenOptions::new();
    options.create(true);
    if big {
        options.write(true).truncate(true);
    } else {
        options.append(true);
    }
    options
        .open(path)
        .map_or_else(|_| Stdio::null(), Stdio::from)
}

/// Starts the server when it is the one in use, and again when it stops on
/// its own. Returns at once; [`wait`] holds the calls until it answers.
pub fn start(user_data: &Path) {
    let Some(server) = own_server::saved().filter(|server| server.local) else {
        return;
    };
    running().stopping = false;
    STARTING.store(true, Ordering::SeqCst);
    let user_data = user_data.to_path_buf();
    let spawned = std::thread::Builder::new()
        .name("local-server".into())
        .spawn(move || {
            for failures in 0.. {
                let started = Instant::now();
                if !run_once(&user_data, server) {
                    break;
                }
                // A crash loop never fills the log nor the processor
                let pause = if started.elapsed() > Duration::from_secs(600) {
                    2
                } else {
                    (2u64 << failures.min(8)).min(300)
                };
                std::thread::sleep(Duration::from_secs(pause));
                if running().stopping {
                    break;
                }
            }
            ready();
        });
    if let Err(error) = spawned {
        log::error!("local server: {error}");
        ready();
    }
}

/// One life of the server. False when it isn't to be started again.
fn run_once(user_data: &Path, server: &Server) -> bool {
    let command = server_dir().and_then(|dir| command(&dir, &data_dir(user_data), server));
    let Some(mut command) = command else {
        log::error!("local server: its files or Node are missing");
        return false;
    };
    command
        .arg("src/main.ts")
        .stdin(Stdio::piped())
        .stdout(log_file(user_data))
        .stderr(log_file(user_data));
    {
        let mut running = running();
        if running.stopping {
            return false;
        }
        match command.spawn() {
            Ok(child) => running.child = Some(child),
            Err(error) => {
                log::error!("local server: {error}");
                return false;
            }
        }
    }
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build();
    let started = Instant::now();
    let mut answered = false;
    loop {
        {
            let mut running = running();
            if running.stopping {
                return false;
            }
            let ended = running.child.as_mut().map(Child::try_wait);
            if let Some(Ok(None)) = ended {
            } else {
                log::error!("local server: it stopped ({ended:?})");
                running.child = None;
                return true;
            }
        }
        if !answered {
            answered = client.as_ref().is_ok_and(|client| {
                client
                    .get(format!("{}/health", server.address))
                    .send()
                    .is_ok_and(|answer| answer.status().is_success())
            });
            if answered {
                log::info!(
                    "local server: ready in {} ms on {}",
                    started.elapsed().as_millis(),
                    server.address
                );
                ready();
            }
        }
        std::thread::sleep(Duration::from_millis(if answered { 1000 } else { 50 }));
    }
}

fn ready() {
    let _guard = READY.0.lock();
    STARTING.store(false, Ordering::SeqCst);
    READY.1.notify_all();
}

/// Holds a call while the server starts. Nothing to wait for otherwise.
pub fn wait() {
    if !STARTING.load(Ordering::SeqCst) {
        return;
    }
    let guard = READY.0.lock().unwrap_or_else(|e| e.into_inner());
    let waited = READY
        .1
        .wait_timeout_while(guard, READY_WAIT, |_| STARTING.load(Ordering::SeqCst));
    if waited.is_ok_and(|(_, result)| result.timed_out()) {
        log::error!("local server: no answer yet");
        // The next calls fail at once rather than hold a thread each
        STARTING.store(false, Ordering::SeqCst);
    }
}

/// Stops the server and waits until it let go of its files.
pub fn stop() {
    let child = {
        let mut running = running();
        running.stopping = true;
        running.child.take()
    };
    let Some(mut child) = child else {
        return;
    };
    drop(child.stdin.take());
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    log::warn!("local server: stopped by force");
    let _ = child.kill();
    let _ = child.wait();
}

/// Sends everything this PC's server holds to `target`, an empty one. The
/// error is the server's code (`move/bad-code`…). Not on the UI thread.
/// Afterwards this PC's copy is only a backup, out of the way: the app has to
/// use `target` from its next start.
pub fn move_to(user_data: &Path, target: &str, code: &str) -> Result<(), String> {
    let server = own_server::saved()
        .filter(|server| server.local)
        .ok_or("move/failed")?;
    // Stopped first: nothing written meanwhile can be left behind
    stop();
    let result = send(user_data, server, target, code);
    match &result {
        Ok(()) => retire(user_data),
        Err(error) => {
            log::error!("local server: the move failed: {error}");
            // The last thread sees `stopping` within its second
            std::thread::sleep(Duration::from_millis(1200));
            start(user_data);
        }
    }
    result
}

/// A copy of the accounts the server made here, one a day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backup {
    pub file: String,
    /// `2026-12-23`, or none for the state before the last restore
    pub day: Option<String>,
    pub bytes: u64,
}

const BEFORE_RESTORE: &str = "before-restore.db";

/// The copies kept here, newest first, the one before the last restore at
/// the end. Reads the disk.
pub fn backups(user_data: &Path) -> Vec<Backup> {
    let folder = data_dir(user_data).join("backups");
    let mut found: Vec<Backup> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let file = entry.file_name().into_string().ok()?;
            let day = file
                .strip_prefix("main-")
                .and_then(|name| name.strip_suffix(".db"))
                .filter(|day| chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").is_ok())
                .map(str::to_string);
            (day.is_some() || file == BEFORE_RESTORE).then_some(Backup {
                bytes: entry.metadata().ok()?.len(),
                file,
                day,
            })
        })
        .collect();
    found.sort_by(|a, b| b.day.cmp(&a.day));
    found
}

/// Puts a copy back in place of the accounts in use. The server stops
/// meanwhile and starts again either way. Not on the UI thread.
pub fn restore(user_data: &Path, backup: &str) -> Result<(), String> {
    let server = own_server::saved()
        .filter(|server| server.local)
        .ok_or("restore/failed")?;
    stop();
    let result = server_dir()
        .and_then(|dir| command(&dir, &data_dir(user_data), server))
        .ok_or_else(|| "restore/failed".to_string())
        .and_then(|mut command| {
            command
                .args(["src/restore.ts", backup])
                .stdin(Stdio::null())
                .output()
                .map_err(|error| error.to_string())
        })
        .and_then(|output| {
            if output.status.success() {
                return Ok(());
            }
            Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
        });
    if let Err(error) = &result {
        log::error!("local server: the restore failed: {error}");
    }
    // The last thread sees `stopping` within its second
    std::thread::sleep(Duration::from_millis(1200));
    start(user_data);
    result
}

fn send(user_data: &Path, server: &Server, target: &str, code: &str) -> Result<(), String> {
    let output = server_dir()
        .and_then(|dir| command(&dir, &data_dir(user_data), server))
        .ok_or("move/failed")?
        .args(["src/cli.ts", "move", target])
        .env("MOVE_CODE", code)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("move/failed {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let code = said.lines().find(|line| line.starts_with("move/"));
    Err(code.unwrap_or(&said).trim().to_string())
}

/// Keeps the moved accounts as a backup, without the public catalogue. This
/// PC's next server starts empty, with an id of its own.
fn retire(user_data: &Path) {
    let dir = data_dir(user_data);
    let day = chrono::Local::now().format("%Y-%m-%d-%H%M%S");
    let kept = user_data.join(format!("{FOLDER}-moved-{day}"));
    if let Err(error) = std::fs::rename(&dir, &kept) {
        log::error!("local server: {error}");
        // At least never taken for a server to go on with
        let _ = std::fs::remove_file(dir.join("id"));
        return;
    }
    for name in [
        "catalogue.db",
        "catalogue.db-wal",
        "catalogue.db-shm",
        "launchbox.zip",
        "save-rules.yaml",
    ] {
        let _ = std::fs::remove_file(kept.join(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_has_to_run_typescript() {
        for (version, good) in [
            ("v22.18.0\n", true),
            ("v24.1.0", true),
            ("v22.17.1", false),
            ("v20.19.0", false),
            ("", false),
        ] {
            assert_eq!(recent_enough(version), good, "{version}");
        }
    }

    #[test]
    fn the_copies_come_newest_first() {
        let dir = std::env::temp_dir().join(format!("local-backups-{}", std::process::id()));
        let folder = dir.join(FOLDER).join("backups");
        std::fs::create_dir_all(&folder).unwrap();
        for name in [
            "main-2026-12-21.db",
            BEFORE_RESTORE,
            "main-2026-12-23.db",
            "main-2026-12-24.db.part",
            "main-nonsense.db",
        ] {
            std::fs::write(folder.join(name), "x").unwrap();
        }
        let days: Vec<_> = backups(&dir).into_iter().map(|b| b.day).collect();
        let day = |day: &str| Some(day.to_string());
        assert_eq!(days, [day("2026-12-23"), day("2026-12-21"), None]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_taken_port_gives_another() {
        let taken = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = taken.local_addr().unwrap().port();
        let other = free_port(port, Duration::ZERO).unwrap();
        assert_ne!(other, port);
        drop(taken);
        assert_eq!(free_port(port, Duration::ZERO), Some(port));
    }

    #[test]
    fn this_pc_keeps_its_id_until_it_moved() {
        let dir = std::env::temp_dir().join(format!("local-server-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let first = choice(&dir).unwrap();
        assert!(first.local);
        assert_eq!(choice(&dir).unwrap().id, first.id);
        std::fs::write(dir.join(FOLDER).join("catalogue.db"), "x").unwrap();
        std::fs::write(dir.join(FOLDER).join("main.db"), "x").unwrap();
        retire(&dir);
        assert_ne!(choice(&dir).unwrap().id, first.id);
        let kept = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .find(|entry| entry.file_name().to_string_lossy().contains("-moved-"))
            .unwrap()
            .path();
        assert!(kept.join("main.db").exists());
        assert!(!kept.join("catalogue.db").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
