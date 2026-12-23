//! Dev-OS fork: the user's own server (`server/` in this repo) in place of
//! Hydra's. Its address stands in the `own-server.json` file of the data
//! folder, read once at startup.
//!
//! Each server has its own copy of the local database. An account only
//! exists on one server: with a shared database, the first request would
//! refuse the other server's session, and signing out empties the library.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use hydra_db::{Db, keys};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::api::{HydraApi, Options};

const FILE: &str = "own-server.json";
/// The sources the copied database had, until the new account has them too.
const PENDING_SOURCES: &str = "ownServerPendingSources";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    /// `http://192.168.1.20:3000`, without a last slash
    pub address: String,
    /// The server's own id: it stays the same when the address changes
    pub id: String,
    /// The app runs it on this PC (`local_server`)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub local: bool,
    /// The database its first one is a copy of; Hydra's without it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy_of: Option<String>,
}

impl Server {
    pub fn auth_url(&self) -> String {
        format!("{}/account", self.address)
    }
}

/// What an address answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub server: Server,
    /// Nobody has an account there yet: it can take in this PC's
    pub empty: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckError {
    /// What was typed isn't an address
    Address,
    Unreachable,
    /// Something answers there, but not this server
    Other,
}

fn file() -> Option<PathBuf> {
    hydra_db::paths::native_user_data().map(|dir| dir.join(FILE))
}

pub(crate) fn valid_id(id: &str) -> bool {
    (1..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn parse(text: &str) -> Option<Server> {
    let server: Server = serde_json::from_str(text).ok()?;
    let address = normalize(&server.address)?;
    let copy_of = server.copy_of.filter(|name| {
        name.starts_with("hydra-db") && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    });
    valid_id(&server.id).then_some(Server {
        address,
        copy_of,
        ..server
    })
}

fn database(server: &Server) -> String {
    format!("hydra-db-own-{}", server.id)
}

/// Before anything reads [`saved`]: a new installation uses this PC's own
/// server, and this PC's server gets a port that is free.
pub fn prepare(user_data: &Path, electron: Option<&Path>) {
    if overridden() {
        return;
    }
    let path = user_data.join(FILE);
    let server = match std::fs::read_to_string(&path) {
        Ok(text) => parse(&text),
        Err(_) if is_new(user_data, electron) && crate::local_server::available() => {
            crate::local_server::choice(user_data).ok()
        }
        Err(_) => None,
    };
    let Some(mut server) = server.filter(|server| server.local) else {
        return;
    };
    let port = crate::local_server::free_port(
        crate::local_server::PORT,
        std::time::Duration::from_secs(3),
    );
    let Some(port) = port else {
        return;
    };
    server.address = format!("http://127.0.0.1:{port}");
    if let Err(error) = save_in(&path, &server) {
        eprintln!("own server: {error}");
    }
}

/// Nobody used Hydra here: no account of theirs to leave.
fn is_new(user_data: &Path, electron: Option<&Path>) -> bool {
    let has = |dir: &Path| dir.join("hydra-db").exists();
    !has(user_data) && !electron.is_some_and(has)
}

/// The server this run uses. `MAIN_VITE_API_URL` in the environment wins.
pub fn saved() -> Option<&'static Server> {
    static SAVED: OnceLock<Option<Server>> = OnceLock::new();
    SAVED
        .get_or_init(|| {
            if overridden() {
                return None;
            }
            parse(&std::fs::read_to_string(file()?).ok()?)
        })
        .as_ref()
}

/// The environment picks the API: the saved server isn't used.
pub fn overridden() -> bool {
    std::env::var_os("MAIN_VITE_API_URL").is_some()
}

/// Saves the server the next start uses; `None` goes back to Hydra's.
pub fn save(server: Option<&Server>) -> std::io::Result<()> {
    let path = file().ok_or_else(|| std::io::Error::other("no user data folder"))?;
    match server {
        Some(server) => save_in(&path, server),
        None => match std::fs::remove_file(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            result => result,
        },
    }
}

fn save_in(path: &Path, server: &Server) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, serde_json::to_vec_pretty(server)?)
}

/// `server` as the next one: its first database is a copy of the one in
/// use, unless it is the same server at another address.
pub fn following(server: Server) -> Server {
    let copy_of = saved()
        .filter(|current| current.id != server.id)
        .map(database);
    Server { copy_of, ..server }
}

/// `raspberrypi.local:3000` to `http://raspberrypi.local:3000`; `None` when
/// it can't be an address.
pub fn normalize(text: &str) -> Option<String> {
    let text = text.trim();
    let text = if text.contains("://") {
        text.to_string()
    } else {
        format!("http://{text}")
    };
    let url = reqwest::Url::parse(&text).ok()?;
    let plain = matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some_and(|host| !host.is_empty())
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none();
    plain.then(|| url.as_str().trim_end_matches('/').to_string())
}

/// Asks the address who it is.
pub fn check(client: &reqwest::blocking::Client, text: &str) -> Result<Found, CheckError> {
    let address = normalize(text).ok_or(CheckError::Address)?;
    let response = client
        .get(format!("{address}/"))
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .map_err(|error| {
            log::warn!("own server: {error}");
            CheckError::Unreachable
        })?;
    let answer: Value = response.json().map_err(|_| CheckError::Other)?;
    let id = answer.get("id").and_then(Value::as_str).unwrap_or_default();
    if answer.get("name").and_then(Value::as_str) != Some("marelle-server") || !valid_id(id) {
        return Err(CheckError::Other);
    }
    Ok(Found {
        empty: answer.get("empty").and_then(Value::as_bool) == Some(true),
        server: Server {
            address,
            id: id.to_string(),
            local: false,
            copy_of: None,
        },
    })
}

/// Where the save rules are when the API is the user's own server.
pub fn save_rules_url() -> Option<String> {
    saved().map(|server| format!("{}/manifest.yaml", server.address))
}

/// Where the user's own server answers support, as a Chatwoot would.
pub fn support_url() -> Option<String> {
    let api = match saved() {
        Some(server) => server.address.clone(),
        None => std::env::var("MAIN_VITE_API_URL")
            .ok()
            .filter(|url| !url.is_empty())?,
    };
    Some(format!("{}/support", api.trim_end_matches('/')))
}

/// The page where the server's admins answer support.
pub fn inbox_url() -> Option<String> {
    saved().map(|server| format!("{}/inbox", server.address))
}

/// The database of the user's own server: at first a copy of the one used
/// before (`hydra` is Hydra's), which stays as it is. `None` with Hydra's own API.
pub fn prepare_database(user_data: &Path, hydra: &str) -> Option<String> {
    let server = saved()?;
    let name = database(server);
    let from = server.copy_of.as_deref().unwrap_or(hydra);
    match hydra_db::duplicate::duplicate(user_data, from, &name, detach) {
        Ok(true) => log::info!("own server: the library was copied to {name}"),
        Ok(false) => {}
        Err(error) => log::error!("own server: the library could not be copied: {error}"),
    }
    Some(name)
}

/// Unties a copied database from the account it was made with: signed out,
/// its games never sent, so the first sign-in uploads the whole library.
fn detach(db: &Db) -> hydra_db::Result<()> {
    for key in [
        keys::AUTH,
        keys::USER,
        keys::SCREENSHOTS_FEATURE_ENABLED,
        keys::STEAM_SYNC_RUN,
        keys::CHAT_NOTIFICATION_CURSOR,
        keys::LEADERBOARD_NOTIFICATIONS_SHOWN,
        keys::DOWNLOAD_SOURCES_CHECK_BASELINE,
        keys::DOWNLOAD_SOURCES_SINCE_VALUE,
    ] {
        db.delete(key)?;
    }
    db.delete_in(keys::LOCAL_STORAGE, "userDetails")?;
    // What was agreed with the other server about each save, or still owed to it
    for sublevel in [
        keys::CLOUD_SAVE_SYNC_ANCHORS,
        keys::CLOUD_SAVE_PENDING_DELETIONS,
        keys::PENDING_ACHIEVEMENT_SOUVENIRS,
        keys::PENDING_GROUPED_ACHIEVEMENT_SOUVENIRS,
    ] {
        for (key, _) in db.entries::<Value>(sublevel)? {
            db.delete_in(sublevel, &key)?;
        }
    }
    // Those a server that was never signed in to still had to get
    let mut urls = db.get::<Vec<String>>(PENDING_SOURCES).unwrap_or_default();
    for (key, source) in db.entries::<Value>(keys::DOWNLOAD_SOURCES)? {
        if let Some(url) = source.get("url").and_then(Value::as_str)
            && !urls.iter().any(|known| known == url)
        {
            urls.push(url.to_string());
        }
        db.delete_in(keys::DOWNLOAD_SOURCES, &key)?;
    }
    db.put(PENDING_SOURCES, &urls)?;
    for (key, mut game) in db.entries::<Map<String, Value>>(keys::GAMES)? {
        game.insert("remoteId".into(), Value::Null);
        game.remove("collectionIds");
        game.remove("collectionPositions");
        db.put_in(keys::GAMES, &key, &game)?;
    }
    Ok(())
}

/// Gives the account the sources the copied database had, once. The usual
/// sync then brings them back with this server's ids.
pub fn register_sources(db: &Db, api: &HydraApi) {
    let Some(urls) = db.get::<Vec<String>>(PENDING_SOURCES) else {
        return;
    };
    if !urls.is_empty() {
        let answer = api.post(
            "/profile/download-sources",
            &json!({ "urls": urls }),
            Options {
                needs_auth: true,
                // the server downloads each list first
                timeout: Some(std::time::Duration::from_secs(300)),
            },
        );
        if let Err(error) = answer {
            log::warn!("own server: the sources were not registered: {error}");
            return;
        }
    }
    if let Err(error) = db.delete(PENDING_SOURCES) {
        log::warn!("own server: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_completed_or_refused() {
        for (typed, address) in [
            (" raspberrypi.local:3000/ ", "http://raspberrypi.local:3000"),
            ("192.168.1.20:3000", "http://192.168.1.20:3000"),
            ("https://hydra.example.org", "https://hydra.example.org"),
            (
                "https://example.org/marelle/",
                "https://example.org/marelle",
            ),
        ] {
            assert_eq!(normalize(typed).as_deref(), Some(address));
        }
        for typed in [
            "",
            "ftp://pi",
            "http://",
            "http://me:pass@pi",
            "http://pi/?a=1",
        ] {
            assert_eq!(normalize(typed), None, "{typed}");
        }
    }

    #[test]
    fn a_damaged_file_means_hydra() {
        assert_eq!(parse("{"), None);
        assert_eq!(parse(r#"{"address":"http://pi:3000","id":"../x"}"#), None);
        let server = parse(r#"{"address":"http://pi:3000/","id":"ab12"}"#).unwrap();
        assert_eq!(server.auth_url(), "http://pi:3000/account");
        assert!(!server.local);
        let copied = |name: &str| {
            parse(&format!(
                r#"{{"address":"http://pi:3000","id":"ab12","copy_of":"{name}"}}"#
            ))
            .unwrap()
            .copy_of
        };
        assert_eq!(
            copied("hydra-db-own-x1").as_deref(),
            Some("hydra-db-own-x1")
        );
        assert_eq!(copied("../other"), None);
    }

    #[test]
    fn only_a_new_installation_starts_on_this_pc() {
        let dir = std::env::temp_dir().join(format!("own-server-new-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let electron = dir.join("electron");
        std::fs::create_dir_all(&electron).unwrap();
        assert!(is_new(&dir, None));
        assert!(is_new(&dir, Some(&electron)));
        std::fs::create_dir_all(electron.join("hydra-db")).unwrap();
        assert!(!is_new(&dir, Some(&electron)));
        std::fs::create_dir_all(dir.join("hydra-db")).unwrap();
        assert!(!is_new(&dir, None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_copy_is_signed_out_and_the_original_untouched() {
        let dir = std::env::temp_dir().join(format!("own-server-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        {
            let db = Db::open(dir.join("hydra-db")).unwrap();
            db.put(keys::AUTH, &json!({ "accessToken": "x" })).unwrap();
            db.put(keys::USER_PREFERENCES, &json!({ "downloadsPath": "D:/" }))
                .unwrap();
            db.put_in(
                keys::GAMES,
                "steam:400",
                &json!({ "title": "Portal", "remoteId": "r1", "collectionIds": ["c"], "executablePath": "p.exe" }),
            )
            .unwrap();
            db.put_in(
                keys::DOWNLOAD_SOURCES,
                "s1",
                &json!({ "url": "https://a/b.json" }),
            )
            .unwrap();
        }
        let copy = || hydra_db::duplicate::duplicate(&dir, "hydra-db", "hydra-db-own-ab", detach);
        assert!(copy().unwrap());
        {
            let db = Db::open(dir.join("hydra-db-own-ab")).unwrap();
            assert!(db.get::<Value>(keys::AUTH).is_none());
            assert!(db.get::<Value>(keys::USER_PREFERENCES).is_some());
            let game = db.get_in::<Value>(keys::GAMES, "steam:400").unwrap();
            assert_eq!(
                game,
                json!({ "title": "Portal", "remoteId": null, "executablePath": "p.exe" })
            );
            assert!(
                db.entries::<Value>(keys::DOWNLOAD_SOURCES)
                    .unwrap()
                    .is_empty()
            );
            assert_eq!(
                db.get::<Vec<String>>(PENDING_SOURCES).unwrap(),
                ["https://a/b.json"]
            );
        }
        // Only once: the copy lives its own life
        assert!(!copy().unwrap());
        let db = Db::open(dir.join("hydra-db")).unwrap();
        assert!(db.get::<Value>(keys::AUTH).is_some());
        let game = db.get_in::<Value>(keys::GAMES, "steam:400").unwrap();
        assert_eq!(game["remoteId"], "r1");
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
