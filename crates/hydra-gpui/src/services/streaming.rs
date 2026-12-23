//! Dev-OS fork: playing a PC's games on another device, with Sunshine on the
//! PC and Moonlight on the device (a ROG Ally, say).
//!
//! - On the PC, the installed games are put in Sunshine's list, through its
//!   own web API on this machine; each entry opens Marelle's
//!   `hydralauncher://run` link, so the play time counts as usual.
//! - On the device, the games Moonlight knows from the paired PCs get
//!   "Play from <PC>", which starts Moonlight right on the game.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui::App;
use hydra_core::library::LibraryGame;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::ui_thread;

/// What tells our entries from the player's own in Sunshine's list.
const OURS: &str = "hydralauncher://run";
const DEFAULT_PORT: u16 = 47990;
/// How long what Moonlight knows is kept before it is read again.
const FRESH: Duration = Duration::from_secs(20);

// ---- the device: Moonlight ------------------------------------------------

/// A PC paired in Moonlight, and what it offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host {
    pub name: String,
    pub apps: Vec<String>,
}

#[derive(Default)]
struct Known {
    read_at: Option<Instant>,
    reading: bool,
    hosts: Arc<Vec<Host>>,
}

static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

fn known<T>(f: impl FnOnce(&mut Known) -> T) -> T {
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    f(known.get_or_insert_with(Known::default))
}

/// The paired PCs as last read; a worker reads them again now and then.
pub fn hosts() -> Arc<Vec<Host>> {
    let (hosts, read) = known(|k| {
        let stale = !k.reading && k.read_at.is_none_or(|at| at.elapsed() > FRESH);
        k.reading |= stale;
        (k.hosts.clone(), stale)
    });
    if read {
        ui_thread::spawn("moonlight-hosts", read_hosts, |found: Vec<Host>, cx| {
            let changed = known(|k| {
                k.reading = false;
                k.read_at = Some(Instant::now());
                let changed = *k.hosts != found;
                if changed {
                    k.hosts = Arc::new(found);
                }
                changed
            });
            if changed {
                cx.refresh_windows();
            }
        });
    }
    hosts
}

/// Letters and digits only: a title typed with or without its "™" or ":".
fn plain(title: &str) -> String {
    title
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn app_for<'a>(host: &'a Host, title: &str) -> Option<&'a str> {
    let wanted = plain(title);
    host.apps
        .iter()
        .find(|app| !wanted.is_empty() && plain(app) == wanted)
        .map(String::as_str)
}

/// Where `title` can be played from: the PC's name and its name there.
pub fn offers(title: &str) -> Vec<(String, String)> {
    hosts()
        .iter()
        .filter_map(|host| Some((host.name.clone(), app_for(host, title)?.to_string())))
        .collect()
}

/// "Jouer depuis SALON"
pub fn play_label(host: &str) -> String {
    format!(
        "{} {host}",
        crate::marelle::say("Play from", "Jouer depuis")
    )
}

/// Starts Moonlight on the game, full screen as it is set there.
pub fn play(host: String, app: String, _: &mut App) {
    if hydra_core::test_mode::block("Moonlight stream") {
        return;
    }
    ui_thread::spawn(
        "moonlight-stream",
        move || {
            let exe = moonlight().ok_or_else(|| "Moonlight not found".to_string())?;
            log::info!("[streaming] {app:?} from {host:?}");
            hydra_core::process::command(exe)
                .args(["stream", &host, &app])
                .spawn()
                .map(drop)
                .map_err(|e| e.to_string())
        },
        |result: Result<(), String>, cx| {
            if let Err(error) = result {
                log::error!("[streaming] {error}");
                crate::components::toast::error(
                    crate::marelle::say(
                        "Moonlight couldn't be started",
                        "Moonlight n'a pas pu être lancé",
                    ),
                    cx,
                );
            }
        },
    );
}

fn program_files(relative: &str) -> Option<PathBuf> {
    ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|dir| Path::new(&dir).join(relative))
        .find(|path| path.is_file())
}

fn moonlight() -> Option<PathBuf> {
    program_files("Moonlight Game Streaming\\Moonlight.exe").or_else(|| {
        std::env::split_paths(&std::env::var_os("PATH")?)
            .map(|dir| dir.join("Moonlight.exe"))
            .find(|path| path.is_file())
    })
}

fn read_hosts() -> Vec<Host> {
    // a look at the buttons without a paired PC
    if let Ok(titles) = std::env::var("HYDRA_DEV_MOONLIGHT") {
        return vec![Host {
            name: "SALON".into(),
            apps: titles.split('|').map(str::to_string).collect(),
        }];
    }
    if moonlight().is_none() {
        return Vec::new();
    }
    registry::hosts()
}

#[cfg(windows)]
mod registry {
    use super::Host;
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    const ROOT: &str = "Software\\Moonlight Game Streaming Project\\Moonlight";

    /// The entries of one of Qt's arrays: `size`, then keys from "1".
    fn array(key: &RegKey, name: &str) -> Vec<RegKey> {
        let Ok(array) = key.open_subkey(name) else {
            return Vec::new();
        };
        let size: u32 = array.get_value("size").unwrap_or(0);
        (1..=size.min(1000))
            .filter_map(|i| array.open_subkey(i.to_string()).ok())
            .collect()
    }

    fn text(key: &RegKey, name: &str) -> String {
        key.get_value(name).unwrap_or_default()
    }

    pub fn hosts() -> Vec<Host> {
        let Ok(root) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(ROOT) else {
            return Vec::new();
        };
        // the backup is there only when Moonlight stopped while saving
        let mut hosts = array(&root, "hostsbackup");
        if hosts.is_empty() {
            hosts = array(&root, "hosts");
        }
        hosts
            .iter()
            .map(|host| Host {
                name: text(host, "hostname"),
                apps: array(host, "apps")
                    .iter()
                    .filter(|app| text(app, "hidden") != "true")
                    .map(|app| text(app, "name"))
                    .filter(|name| !name.is_empty())
                    .collect(),
            })
            .filter(|host| !host.name.is_empty())
            .collect()
    }
}

#[cfg(not(windows))]
mod registry {
    pub fn hosts() -> Vec<super::Host> {
        Vec::new()
    }
}

// ---- the PC: Sunshine -----------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Nothing answers: not started, or not installed
    Off,
    /// Its own first page wasn't filled in yet
    NoAccount,
    Password,
    Other,
}

/// The sign-in to Sunshine's own page, the password sealed by Windows.
#[derive(Serialize, Deserialize)]
struct Stored {
    username: String,
    password: String,
}

#[derive(Clone)]
pub struct SignIn {
    pub username: String,
    pub password: String,
}

/// What the settings show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub installed: bool,
    pub running: bool,
    pub username: Option<String>,
    pub moonlight: bool,
    pub hosts: Vec<Host>,
}

/// A game to put in the list.
#[derive(Clone, Debug)]
pub struct Entry {
    name: String,
    command: String,
    file: String,
    cover: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub added: usize,
    pub removed: usize,
    pub total: usize,
}

fn folder() -> Option<PathBuf> {
    hydra_db::paths::native_user_data().map(|dir| dir.join("sunshine"))
}

fn load_sign_in() -> Option<SignIn> {
    let text = std::fs::read_to_string(folder()?.join("account.json")).ok()?;
    let stored: Stored = serde_json::from_str(&text).ok()?;
    Some(SignIn {
        password: hydra_safe_storage::open(&stored.password, true)?,
        username: stored.username,
    })
}

fn save_sign_in(sign_in: &SignIn) -> Result<(), String> {
    let (password, sealed) =
        hydra_safe_storage::seal(&sign_in.password).map_err(|e| e.to_string())?;
    if !sealed {
        return Err("no way to seal the password here".into());
    }
    let dir = folder().ok_or("no data folder")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stored = json!(Stored {
        username: sign_in.username.clone(),
        password,
    });
    std::fs::write(dir.join("account.json"), stored.to_string()).map_err(|e| e.to_string())
}

fn sunshine() -> Option<PathBuf> {
    program_files("Sunshine\\sunshine.exe")
}

/// The web page's port is the one after `port` in Sunshine's settings.
fn port_in(config: &str) -> u16 {
    config
        .lines()
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| key.trim() == "port")
        .and_then(|(_, value)| value.trim().parse::<u16>().ok()?.checked_add(1))
        .unwrap_or(DEFAULT_PORT)
}

fn port() -> u16 {
    sunshine()
        .and_then(|exe| std::fs::read_to_string(exe.parent()?.join("config/sunshine.conf")).ok())
        .map_or(DEFAULT_PORT, |config| port_in(&config))
}

/// Sunshine's own page, where its account is made.
pub fn page_url() -> String {
    format!("https://localhost:{}", port())
}

/// On a worker.
pub fn status() -> Status {
    let address = std::net::SocketAddr::from(([127, 0, 0, 1], port()));
    Status {
        installed: sunshine().is_some(),
        running: std::net::TcpStream::connect_timeout(&address, Duration::from_millis(600)).is_ok(),
        username: load_sign_in().map(|s| s.username),
        moonlight: moonlight().is_some(),
        hosts: read_hosts(),
    }
}

/// The installed games, on the UI thread.
pub fn entries() -> Vec<Entry> {
    let exe = hydra_core::steam_shortcuts::hydra_executable_path();
    crate::app::library()
        .iter()
        .filter_map(|group| {
            let game: &LibraryGame = &group.members[group.operational];
            if !game.is_playable() || group.game.title().trim().is_empty() {
                return None;
            }
            let link = hydra_core::steam_shortcuts::run_deep_link(game.shop(), game.object_id());
            Some(Entry {
                name: group.game.title().trim().to_string(),
                command: format!("\"{exe}\" \"{link}\""),
                file: format!("{}-{}", game.shop(), plain(game.object_id())),
                cover: crate::marelle::portrait_url(&group.game)
                    .filter(|url| url.starts_with("http")),
            })
        })
        .collect()
}

struct Api {
    http: reqwest::blocking::Client,
    base: String,
    sign_in: SignIn,
}

impl Api {
    fn new(sign_in: SignIn) -> Result<Self, Trouble> {
        // Sunshine signs its own certificate; this client only ever talks
        // to this machine
        let http = reqwest::blocking::Client::builder()
            .tls_danger_accept_invalid_certs(true)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|_| Trouble::Other)?;
        Ok(Api {
            http,
            base: format!("https://127.0.0.1:{}/api/apps", port()),
            sign_in,
        })
    }

    fn send(&self, request: reqwest::blocking::RequestBuilder) -> Result<Value, Trouble> {
        let answer = request
            .basic_auth(&self.sign_in.username, Some(&self.sign_in.password))
            .send()
            .map_err(|error| {
                log::warn!("[streaming] Sunshine: {error}");
                if error.is_connect() {
                    Trouble::Off
                } else {
                    Trouble::Other
                }
            })?;
        match answer.status().as_u16() {
            200..=299 => answer.json().map_err(|_| Trouble::Other),
            300..=399 => Err(Trouble::NoAccount),
            401 => Err(Trouble::Password),
            status => {
                log::warn!("[streaming] Sunshine answered {status}");
                Err(Trouble::Other)
            }
        }
    }

    fn list(&self) -> Result<Vec<Value>, Trouble> {
        let answer = self.send(self.http.get(&self.base))?;
        answer["apps"].as_array().cloned().ok_or(Trouble::Other)
    }

    fn add(&self, entry: &Entry, cover: Option<PathBuf>) -> Result<(), Trouble> {
        self.send(self.http.post(&self.base).json(&json!({
            "index": -1,
            "name": entry.name,
            "detached": [entry.command],
            "image-path": cover.map(|c| c.to_string_lossy().into_owned()).unwrap_or_default(),
        })))
        .map(drop)
    }

    fn remove(&self, index: usize) -> Result<(), Trouble> {
        // the type is asked of every write
        self.send(
            self.http
                .delete(format!("{}/{index}", self.base))
                .header("Content-Type", "application/json"),
        )
        .map(drop)
    }
}

/// The command of an entry of ours.
fn our_command(app: &Value) -> Option<&str> {
    app["detached"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .find(|command| command.contains(OURS))
}

/// The first of our entries that isn't wanted any more.
fn unwanted(apps: &[Value], wanted: &[Entry]) -> Option<usize> {
    apps.iter().position(|app| {
        our_command(app).is_some_and(|command| {
            !wanted
                .iter()
                .any(|e| e.command == command && app["name"].as_str() == Some(&e.name))
        })
    })
}

/// The wanted games missing from the list; a name the player already has
/// there stays theirs.
fn missing<'a>(apps: &[Value], wanted: &'a [Entry]) -> Vec<&'a Entry> {
    let mut names: std::collections::HashSet<String> = apps
        .iter()
        .filter_map(|app| Some(app["name"].as_str()?.to_lowercase()))
        .collect();
    wanted
        .iter()
        .filter(|entry| names.insert(entry.name.to_lowercase()))
        .collect()
}

/// The cover as the PNG Sunshine asks for, made once.
fn cover(entry: &Entry) -> Option<PathBuf> {
    let path = folder()?.join(format!("{}.png", entry.file));
    if path.is_file() {
        return Some(path);
    }
    let bytes = hydra_store::http_client()
        .get(entry.cover.as_ref()?)
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.bytes())
        .ok()?;
    let picture = image::load_from_memory(&bytes).ok()?.thumbnail(600, 900);
    std::fs::create_dir_all(path.parent()?).ok()?;
    picture
        .to_rgba8()
        .save_with_format(&path, image::ImageFormat::Png)
        .ok()?;
    Some(path)
}

/// Makes Sunshine's list hold `wanted`, and keeps the sign-in that worked.
/// The player's own entries aren't touched. On a worker.
pub fn sync(sign_in: Option<SignIn>, wanted: &[Entry]) -> Result<Report, Trouble> {
    let typed = sign_in.is_some();
    let sign_in = sign_in.or_else(load_sign_in).ok_or(Trouble::Password)?;
    let api = Api::new(sign_in.clone())?;
    let mut apps = api.list()?;
    if typed && let Err(error) = save_sign_in(&sign_in) {
        log::error!("[streaming] {error}");
    }
    let mut report = Report::default();
    // the list is sorted again at each write: read it each time
    while let Some(index) = unwanted(&apps, wanted) {
        let before = apps.len();
        api.remove(index)?;
        report.removed += 1;
        apps = api.list()?;
        if apps.len() >= before {
            return Err(Trouble::Other);
        }
    }
    for entry in missing(&apps, wanted) {
        api.add(entry, cover(entry))?;
        report.added += 1;
    }
    report.total = wanted.len();
    log::info!("[streaming] Sunshine's list: {report:?}");
    Ok(report)
}

/// Takes our entries out and forgets the sign-in. On a worker.
pub fn leave() -> Result<Report, Trouble> {
    let report = sync(None, &[])?;
    if let Some(dir) = folder() {
        let _ = std::fs::remove_file(dir.join("account.json"));
    }
    Ok(report)
}

/// Games installed or removed since the last start: the list follows, when
/// the player set it up.
pub fn follow_library() {
    static DONE: std::sync::Once = std::sync::Once::new();
    let wanted = entries();
    if wanted.is_empty() || !cfg!(windows) {
        return;
    }
    DONE.call_once(|| {
        if hydra_core::test_mode::skip("Sunshine list") {
            return;
        }
        ui_thread::spawn(
            "sunshine-follow",
            move || {
                if load_sign_in().is_some()
                    && let Err(trouble) = sync(None, &wanted)
                {
                    log::info!("[streaming] Sunshine's list wasn't updated: {trouble:?}");
                }
            },
            |(), _| {},
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, id: &str) -> Entry {
        Entry {
            name: name.into(),
            command: format!("\"Hydra.exe\" \"{OURS}?shop=steam&objectId={id}\""),
            file: id.into(),
            cover: None,
        }
    }

    #[test]
    fn only_our_entries_are_taken_out() {
        let apps = vec![
            json!({ "name": "Desktop" }),
            json!({ "name": "Steam", "detached": ["steam://open/bigpicture"] }),
            json!({ "name": "Hades", "detached": [entry("Hades", "1").command] }),
            json!({ "name": "Gone", "detached": [entry("Gone", "2").command] }),
        ];
        let wanted = [entry("Hades", "1"), entry("steam", "3"), entry("New", "4")];
        assert_eq!(unwanted(&apps, &wanted), Some(3));
        assert_eq!(unwanted(&apps[..3], &wanted), None);
        let names: Vec<_> = missing(&apps, &wanted).iter().map(|e| &e.name).collect();
        assert_eq!(names, ["New"]);
        assert_eq!(unwanted(&apps, &[]), Some(2));
    }

    #[test]
    fn titles_match_without_their_signs() {
        let host = Host {
            name: "PC".into(),
            apps: vec!["Desktop".into(), "NieR:Automata™".into()],
        };
        assert_eq!(app_for(&host, "NieR Automata"), Some("NieR:Automata™"));
        assert_eq!(app_for(&host, "NieR Replicant"), None);
        assert_eq!(app_for(&host, "™"), None);
    }

    #[test]
    fn the_page_is_one_port_up() {
        assert_eq!(port_in("min_log_level = info\nport = 48000\n"), 48001);
        assert_eq!(port_in("# port 1\naudio_sink = x"), DEFAULT_PORT);
        assert_eq!(port_in("port = 65535"), DEFAULT_PORT);
    }
}
