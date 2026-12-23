//! Dev-OS fork: the player's GOG library, beside Steam's and Epic's.
//!
//! The sign-in is GOG's own page ([`super::gog_auth_window`]); what it gives
//! back is kept sealed in `gog.json` of the data folder. A GOG game goes in
//! the library as the game of the same name in the catalogue, so it has its
//! page, its covers and its achievements; `gogId` on its record says that
//! GOG has it too. What GOG's installers put on this computer is read in the
//! registry, account or not.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui::App;
use hydra_core::api::Options;
use hydra_core::library::{LibraryGame, search_key};
use hydra_core::library_actions::{add_to_library, update_game_record};
use hydra_db::keys;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::gog_auth_window::{self as window, Outcome};
use crate::{app, ui_thread};

type Obj = Map<String, Value>;

/// GOG Galaxy's own client, the one every open launcher signs in with: GOG
/// gives out no other.
const CLIENT_ID: &str = "46899977096215655";
const CLIENT_SECRET: &str = "9d85c43b1482497dbbce61f6e4aa173a433796eeae2ca8c5f6129f2dc4de46d9";
const RETURN: &str = "https://embed.gog.com/on_login_success?origin=client";
/// The library is read again on its own once a day.
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// A library longer than this is a broken answer.
const MOST_PAGES: u32 = 200;

// ---- signing in -----------------------------------------------------------

fn address(base: &str, query: &[(&str, &str)]) -> reqwest::Url {
    reqwest::Url::parse_with_params(base, query).expect("a fixed address")
}

pub fn login_url() -> String {
    address(
        "https://auth.gog.com/auth",
        &[
            ("client_id", CLIENT_ID),
            ("redirect_uri", RETURN),
            ("response_type", "code"),
            ("layout", "client2"),
        ],
    )
    .into()
}

/// The code of the address GOG sends a signed-in player to.
pub fn code_in(url: &str) -> Option<String> {
    let url = reqwest::Url::parse(url).ok()?;
    (url.scheme() == "https"
        && url.host_str() == Some("embed.gog.com")
        && url.path() == "/on_login_success")
        .then(|| url.query_pairs().find(|(name, _)| name == "code"))?
        .map(|(_, code)| code.into_owned())
        .filter(|code| !code.is_empty())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// GOG wants the player to sign in again
    SignedOut,
    Offline,
    /// GOG answered something else than expected
    Site,
    /// the account can't be kept on this computer
    Storage,
}

impl From<reqwest::Error> for Trouble {
    fn from(error: reqwest::Error) -> Self {
        // the address holds the player's code or token
        let error = error.without_url();
        log::warn!("[gog] {error}");
        if error.is_connect() || error.is_timeout() {
            Trouble::Offline
        } else {
            Trouble::Site
        }
    }
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    refresh_token: String,
}

fn client() -> reqwest::blocking::Client {
    hydra_store::http_client()
}

fn tokens(grant: &str, name: &str, value: &str) -> Result<Tokens, Trouble> {
    let mut query = vec![
        ("client_id", CLIENT_ID),
        ("client_secret", CLIENT_SECRET),
        ("grant_type", grant),
        (name, value),
    ];
    if grant == "authorization_code" {
        query.push(("redirect_uri", RETURN));
    }
    let answer = client()
        .get(address("https://auth.gog.com/token", &query))
        .send()?;
    match answer.status().as_u16() {
        400 | 401 | 403 => Err(Trouble::SignedOut),
        _ => Ok(answer.error_for_status()?.json()?),
    }
}

/// What GOG says at `url`, for the signed-in player.
fn read<T: serde::de::DeserializeOwned>(url: reqwest::Url, token: &str) -> Result<T, Trouble> {
    let answer = client().get(url).bearer_auth(token).send()?;
    if answer.status() == reqwest::StatusCode::UNAUTHORIZED {
        return Err(Trouble::SignedOut);
    }
    Ok(answer.error_for_status()?.json()?)
}

// ---- what is kept ---------------------------------------------------------

/// What the last reading of the library gave.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Report {
    /// the games GOG says the player has
    pub owned: usize,
    /// those of them in Marelle's library
    pub placed: usize,
    /// those this reading added
    pub added: usize,
    /// the catalogue has no game of that name
    pub missing: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Kept {
    username: String,
    /// sealed
    refresh: String,
    synced_at: Option<i64>,
    report: Report,
}

fn file() -> Option<PathBuf> {
    hydra_db::paths::native_user_data().map(|dir| dir.join("gog.json"))
}

fn load() -> Option<Kept> {
    serde_json::from_slice(&std::fs::read(file()?).ok()?).ok()
}

fn store(kept: &Kept) -> Result<(), Trouble> {
    let write = || -> Option<()> {
        let path = file()?;
        std::fs::create_dir_all(path.parent()?).ok()?;
        let part = path.with_extension("tmp");
        std::fs::write(&part, serde_json::to_vec(kept).ok()?).ok()?;
        std::fs::rename(part, path).ok()
    };
    write().ok_or(Trouble::Storage)
}

fn sealed(refresh: &str) -> Result<String, Trouble> {
    match hydra_safe_storage::seal(refresh) {
        Ok((value, true)) => Ok(value),
        _ => Err(Trouble::Storage),
    }
}

// ---- what the settings show -----------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Busy {
    SigningIn,
    /// games looked at, of how many
    Reading(usize, usize),
}

#[derive(Clone, Debug, Default)]
pub struct Shown {
    pub account: Option<String>,
    pub synced_at: Option<i64>,
    pub report: Report,
    pub busy: Option<Busy>,
    pub trouble: Option<Trouble>,
}

static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);
/// One reading at a time.
static READING: AtomicBool = AtomicBool::new(false);

fn shown_with<T>(f: impl FnOnce(&mut Shown) -> T) -> T {
    let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    f(shown.get_or_insert_with(|| dev_shown().unwrap_or_else(|| from_kept(load().as_ref()))))
}

fn from_kept(kept: Option<&Kept>) -> Shown {
    kept.map_or_else(Shown::default, |k| Shown {
        account: Some(k.username.clone()),
        synced_at: k.synced_at,
        report: k.report.clone(),
        ..Shown::default()
    })
}

pub fn shown() -> Shown {
    shown_with(|s| s.clone())
}

fn show(f: impl FnOnce(&mut Shown) + Send + 'static) {
    ui_thread::invoke(move |cx| {
        shown_with(f);
        cx.refresh_windows();
    });
}

/// `HYDRA_DEV_GOG=<file>`: a library to add, as GOG would give it
/// (`{"products": [..], "played": <its stats page>}`), in test mode.
fn dev_library() -> Option<(Vec<Product>, HashMap<String, Played>)> {
    let path = hydra_core::test_mode::account_writes_blocked()
        .then(|| std::env::var_os("HYDRA_DEV_GOG"))??;
    let library: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let page: Page = serde_json::from_value(library.clone()).ok()?;
    let mut played = HashMap::new();
    played_in(library.get("played")?, &mut played);
    Some((page.products, played))
}

/// `HYDRA_DEV_GOG=1`: an account to look at, in test mode.
fn dev_shown() -> Option<Shown> {
    (hydra_core::test_mode::account_writes_blocked() && std::env::var_os("HYDRA_DEV_GOG").is_some())
        .then(|| Shown {
            account: Some("Exemple".into()),
            synced_at: Some(chrono::Utc::now().timestamp_millis()),
            report: Report {
                owned: 42,
                placed: 40,
                added: 12,
                missing: vec!["Beneath a Steel Sky".into(), "Lure of the Temptress".into()],
            },
            ..Shown::default()
        })
}

/// "Se connecter": GOG's page, then the library.
pub fn sign_in(cx: &mut App) {
    shown_with(|s| {
        s.busy = Some(Busy::SigningIn);
        s.trouble = None;
    });
    cx.refresh_windows();
    window::open(
        |outcome, cx| match outcome {
            Outcome::Code(code) => {
                std::thread::spawn(move || run(move || begin(&code)));
            }
            Outcome::Closed | Outcome::Failed => {
                shown_with(|s| {
                    s.busy = None;
                    s.trouble = matches!(outcome, Outcome::Failed).then_some(Trouble::Site);
                });
                cx.refresh_windows();
            }
        },
        cx,
    );
}

pub fn cancel_sign_in(cx: &mut App) {
    window::close(cx);
}

/// The library is read again.
pub fn sync() {
    std::thread::spawn(|| run(resume));
}

/// The games stay in the library: they are still the player's.
pub fn sign_out(cx: &mut App) {
    if let Some(path) = file() {
        let _ = std::fs::remove_file(path);
    }
    shown_with(|s| *s = Shown::default());
    cx.refresh_windows();
}

fn run(work: impl FnOnce() -> Result<Kept, Trouble>) {
    if READING.swap(true, Ordering::AcqRel) {
        return;
    }
    let done = work();
    READING.store(false, Ordering::Release);
    show(move |s| {
        s.busy = None;
        match done {
            Ok(kept) => *s = from_kept(Some(&kept)),
            Err(trouble) => s.trouble = Some(trouble),
        }
    });
    ui_thread::invoke(crate::shell::reload_library);
}

fn begin(code: &str) -> Result<Kept, Trouble> {
    let tokens = tokens("authorization_code", "code", code)?;
    read_library(Kept::default(), tokens)
}

fn resume() -> Result<Kept, Trouble> {
    let kept = load().ok_or(Trouble::SignedOut)?;
    let refresh = hydra_safe_storage::open(&kept.refresh, true).ok_or(Trouble::SignedOut)?;
    let tokens = tokens("refresh_token", "refresh_token", &refresh)?;
    read_library(kept, tokens)
}

// ---- the library ----------------------------------------------------------

#[derive(Deserialize)]
struct Page {
    #[serde(default, rename = "totalPages")]
    pages: u32,
    #[serde(default)]
    products: Vec<Product>,
}

#[derive(Clone, Debug, Deserialize)]
struct Product {
    id: u64,
    title: String,
    #[serde(default, rename = "isMovie")]
    movie: bool,
}

/// How long a game was played with GOG Galaxy, and when last.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Played {
    ms: f64,
    last: Option<i64>,
}

fn read_library(mut kept: Kept, tokens: Tokens) -> Result<Kept, Trouble> {
    let token = tokens.access_token.as_str();
    show(|s| {
        s.busy = Some(Busy::Reading(0, 0));
        s.trouble = None;
    });
    let user: Value = read(address("https://embed.gog.com/userData.json", &[]), token)?;
    let username = user
        .get("username")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .ok_or(Trouble::SignedOut)?;
    // GOG's refresh tokens change each time: kept before anything can fail
    kept.username = username.to_string();
    kept.refresh = sealed(&tokens.refresh_token)?;
    store(&kept)?;

    let mut products = Vec::new();
    for page in 1..=MOST_PAGES {
        let url = address(
            "https://embed.gog.com/account/getFilteredProducts",
            &[("mediaType", "1"), ("page", &page.to_string())],
        );
        let answer: Page = read(url, token)?;
        products.extend(answer.products.into_iter().filter(|p| !p.movie));
        if page >= answer.pages {
            break;
        }
    }
    let played = played(username, token);
    kept.report = place_all(&products, &played);
    kept.synced_at = Some(chrono::Utc::now().timestamp_millis());
    store(&kept)?;
    Ok(kept)
}

/// The play times. A private profile gives none, which is no trouble.
fn played(username: &str, token: &str) -> HashMap<String, Played> {
    let mut out = HashMap::new();
    for page in 1..=MOST_PAGES {
        let mut url = address(
            "https://embed.gog.com/",
            &[("page", page.to_string().as_str())],
        );
        if let Ok(mut path) = url.path_segments_mut() {
            path.clear().extend(["u", username, "games", "stats"]);
        }
        let Ok(answer) = read::<Value>(url, token) else {
            break;
        };
        played_in(&answer, &mut out);
        if answer.get("pages").and_then(Value::as_u64).unwrap_or(0) <= u64::from(page) {
            break;
        }
    }
    out
}

fn played_in(answer: &Value, out: &mut HashMap<String, Played>) {
    let items = answer.pointer("/_embedded/items").and_then(Value::as_array);
    for item in items.into_iter().flatten() {
        let Some(id) = item.pointer("/game/id").map(id_text) else {
            continue;
        };
        // one entry per person: the player's own is alone here. A game never
        // played has an empty list instead
        let Some(stats) = item
            .get("stats")
            .and_then(Value::as_object)
            .and_then(|s| s.values().next())
        else {
            continue;
        };
        let minutes = stats.get("playtime").and_then(Value::as_f64).unwrap_or(0.0);
        let last = stats
            .get("lastSession")
            .and_then(Value::as_str)
            .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
            .map(|at| at.timestamp_millis());
        let ms = minutes.max(0.0) * 60_000.0;
        out.insert(id, Played { ms, last });
    }
}

fn id_text(id: &Value) -> String {
    id.as_str().map_or_else(|| id.to_string(), str::to_string)
}

/// Titles compared without accents, capitals, signs or "™".
fn plain(title: &str) -> String {
    search_key(&title.replace('&', " and "))
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// What GOG adds after a name the catalogue has without it.
const EDITIONS: [&str; 16] = [
    "game of the year edition",
    "goty edition",
    "complete edition",
    "gold edition",
    "deluxe edition",
    "digital deluxe edition",
    "standard edition",
    "enhanced edition",
    "definitive edition",
    "ultimate edition",
    "anniversary edition",
    "special edition",
    "collector's edition",
    "director's cut",
    "the final cut",
    "goty",
];

/// The names a game may have in the catalogue, the surest first.
fn names(title: &str) -> Vec<String> {
    let title = title.trim();
    let mut names = vec![title.to_string()];
    let lower = title.to_lowercase();
    // the same places in both: only then can one be cut like the other
    if lower.len() == title.len()
        && let Some(edition) = EDITIONS
            .iter()
            .filter(|e| lower.ends_with(*e))
            .max_by_key(|e| e.len())
        && let Some(short) = title.get(..title.len() - edition.len())
    {
        let short = short.trim_end_matches(|c: char| !c.is_alphanumeric());
        if !short.is_empty() {
            names.push(short.to_string());
        }
    }
    names
}

/// The game of the catalogue with this name: `Ok(None)` when it has none.
fn in_catalogue(title: &str) -> Result<Option<(String, String)>, ()> {
    for name in names(title) {
        let answer = app::api()
            .get(
                "/catalogue/search/suggestions",
                &[
                    ("query", name.clone()),
                    ("shop", "steam".into()),
                    ("limit", "20".into()),
                ],
                Options::public(),
            )
            .map_err(|error| log::warn!("[gog] {name}: {error}"))?;
        let wanted = plain(&name);
        let found = answer.as_array().into_iter().flatten().find_map(|game| {
            let title = game.get("title")?.as_str()?;
            let id = game.get("objectId").map(id_text)?;
            (plain(title) == wanted).then(|| (id, title.to_string()))
        });
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(None)
}

/// The library's records, by GOG id and by name.
struct Records {
    by_id: HashMap<String, (String, bool)>,
    by_name: HashMap<String, String>,
}

fn text<'a>(game: &'a Obj, key: &str) -> Option<&'a str> {
    game.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

impl Records {
    fn read() -> Self {
        let mut records = Records {
            by_id: HashMap::new(),
            by_name: HashMap::new(),
        };
        let games = app::db().entries::<Obj>(keys::GAMES).unwrap_or_default();
        for (key, game) in games {
            let deleted = game.get("isDeleted") == Some(&Value::Bool(true));
            if let Some(id) = text(&game, "gogId") {
                records.by_id.insert(id.to_string(), (key.clone(), deleted));
            }
            // a console's version is another game
            if !deleted
                && text(&game, "shop") != Some("launchbox")
                && let Some(title) = text(&game, "title")
            {
                records.by_name.entry(plain(title)).or_insert(key);
            }
        }
        records
    }
}

fn place_all(products: &[Product], played: &HashMap<String, Played>) -> Report {
    let (db, api) = (app::db(), app::api());
    let installed = installed();
    let mut records = Records::read();
    let mut report = Report {
        owned: products.len(),
        ..Report::default()
    };
    for (at, product) in products.iter().enumerate() {
        let total = products.len();
        show(move |s| s.busy = Some(Busy::Reading(at, total)));
        let id = product.id.to_string();
        let here = installed.get(&id);
        let key = match records.by_id.get(&id) {
            // the player took it out of the library: it stays out
            Some((_, true)) => continue,
            Some((key, false)) => Some(key.clone()),
            None => names(&product.title)
                .iter()
                .find_map(|name| records.by_name.get(&plain(name)).cloned()),
        };
        let key = key.or_else(|| match in_catalogue(&product.title) {
            Ok(Some((object_id, title))) => {
                let key = keys::game("steam", &object_id);
                // deleted before GOG was linked: it stays out as well
                if db.get_in::<Obj>(keys::GAMES, &key).is_some() {
                    return None;
                }
                let _ = super::game_assets::get_game_assets(&db, &api, "steam", &object_id, false);
                add_to_library(&db, &api, "steam", &object_id, &title, None).ok()?;
                report.added += 1;
                Some(key)
            }
            Ok(None) => {
                // no page for it: the installed ones can still be played
                let added = here.and_then(|game| {
                    let exe = game.program.to_string_lossy();
                    hydra_core::scan::add_custom_game(&db, &product.title, &exe).ok()
                });
                match added {
                    Some((object_id, _)) => {
                        report.added += 1;
                        Some(keys::game("custom", &object_id))
                    }
                    None => {
                        report.missing.push(product.title.clone());
                        None
                    }
                }
            }
            Err(()) => None,
        });
        if let Some(key) = key {
            let time = played.get(&id).copied();
            let _ = update_game_record(&db, &key, |game| mark(game, &id, time, here));
            records.by_name.entry(plain(&product.title)).or_insert(key);
            report.placed += 1;
        }
    }
    report
}

/// Writes on a game what GOG knows of it.
fn mark(game: &mut Obj, id: &str, played: Option<Played>, here: Option<&Installed>) {
    // two editions of one game: the one that is here, else the first
    if here.is_none() && text(game, "gogId").is_some_and(|known| known != id) {
        return;
    }
    game.insert("gogId".into(), json!(id));
    if let Some(played) = played {
        game.insert("gogPlayTimeInMilliseconds".into(), json!(played.ms));
        if text(game, "lastTimePlayed").is_none()
            && let Some(at) = played
                .last
                .and_then(chrono::DateTime::from_timestamp_millis)
        {
            let at = at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
            game.insert("lastTimePlayed".into(), json!(at));
        }
    }
    settle(game, here);
}

/// The game's program follows what GOG's installer did. One the player chose
/// is left alone.
fn settle(game: &mut Obj, here: Option<&Installed>) -> bool {
    let program = text(game, "executablePath").map(PathBuf::from);
    let gone = program.as_deref().is_none_or(|p| !p.exists());
    let from_gog = text(game, "gogExecutable").map(PathBuf::from);
    match here {
        Some(here) if gone => {
            let exe = json!(here.program.to_string_lossy());
            game.insert("executablePath".into(), exe.clone());
            game.insert("gogExecutable".into(), exe);
            if text(game, "launchOptions").is_none() && !here.options.is_empty() {
                game.insert("launchOptions".into(), json!(here.options));
                game.insert("gogLaunchOptions".into(), json!(here.options));
            }
            true
        }
        None if gone && program.is_some() && program == from_gog => {
            game.insert("executablePath".into(), Value::Null);
            game.remove("gogExecutable");
            if let Some(options) = game.remove("gogLaunchOptions")
                && game.get("launchOptions") == Some(&options)
            {
                game.insert("launchOptions".into(), Value::Null);
            }
            true
        }
        _ => false,
    }
}

// ---- this computer --------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
struct Installed {
    program: PathBuf,
    options: String,
}

/// The games GOG's installers put on this computer, by id.
#[cfg(windows)]
fn installed() -> HashMap<String, Installed> {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY};
    let Ok(games) = winreg::RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags("SOFTWARE\\GOG.com\\Games", KEY_READ | KEY_WOW64_32KEY)
    else {
        return HashMap::new();
    };
    games
        .enum_keys()
        .flatten()
        .filter_map(|id| {
            let key = games.open_subkey(&id).ok()?;
            let text = |name: &str| key.get_value::<String, _>(name).unwrap_or_default();
            // an extension names the game it is for
            if !text("dependsOn").is_empty() {
                return None;
            }
            let (folder, exe) = (text("path"), text("exe"));
            if exe.is_empty() {
                return None;
            }
            let program = Path::new(&folder).join(exe);
            program.is_file().then(|| {
                let options = text("launchParam");
                (id, Installed { program, options })
            })
        })
        .collect()
}

#[cfg(not(windows))]
fn installed() -> HashMap<String, Installed> {
    HashMap::new()
}

/// Once the app is up: what was installed or removed with GOG since the last
/// time, then the library if a day went by.
pub fn follow_library() {
    static ONCE: AtomicBool = AtomicBool::new(false);
    if ONCE.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::spawn(|| {
        if let Some((products, played)) = dev_library() {
            let report = place_all(&products, &played);
            log::info!("[gog] {report:?}");
            show(move |s| {
                s.busy = None;
                s.report = report;
            });
            ui_thread::invoke(crate::shell::reload_library);
            return;
        }
        std::thread::sleep(Duration::from_secs(20));
        if settle_all() {
            ui_thread::invoke(crate::shell::reload_library);
        }
        let old = load().is_some_and(|k| {
            k.synced_at
                .is_none_or(|at| chrono::Utc::now().timestamp_millis() - at > DAY_MS)
        });
        if old && !hydra_core::test_mode::skip("GOG library") {
            run(resume);
        }
    });
}

fn settle_all() -> bool {
    let db = app::db();
    let installed = installed();
    let mut moved = false;
    for (id, (key, deleted)) in Records::read().by_id {
        if !deleted {
            let _ = update_game_record(&db, &key, |game| {
                moved |= settle(game, installed.get(&id));
            });
        }
    }
    moved
}

// ---- a game's page --------------------------------------------------------

/// GOG's id of a game the player has there.
pub fn id_of(game: &LibraryGame) -> Option<&str> {
    game.str("gogId").filter(|id| !id.is_empty())
}

/// A library's name in the filters ("hydra", "steam", "epic", "gog").
pub fn source_name(source: &str) -> gpui::SharedString {
    match source {
        "gog" => "GOG".into(),
        _ => app::tr(&format!("library.library_{source}")),
    }
}

pub fn install_label() -> &'static str {
    crate::marelle::say("Install from GOG", "Installer depuis GOG")
}

/// GOG Galaxy on the game when it is there, else the player's games on the
/// site, where the installers are.
pub fn install(id: String) {
    std::thread::spawn(move || {
        let url = if galaxy() {
            format!("goggalaxy://openGameView/{id}")
        } else {
            "https://www.gog.com/account".to_string()
        };
        super::checkout::open_external(&url);
    });
}

#[cfg(windows)]
fn galaxy() -> bool {
    winreg::RegKey::predef(winreg::enums::HKEY_CLASSES_ROOT)
        .open_subkey("goggalaxy\\shell\\open\\command")
        .is_ok()
}

#[cfg(not(windows))]
fn galaxy() -> bool {
    false
}

/// GOG's own uninstaller, for a folder its installer made.
fn uninstaller(folder: &Path) -> Option<PathBuf> {
    let program = folder.join("unins000.exe");
    let ours = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .any(|entry| entry.file_name().to_string_lossy().starts_with("goggame-"));
    (ours && program.is_file()).then_some(program)
}

/// Removes a GOG game with its uninstaller, so that Windows and Galaxy know
/// it is gone. `None` when the folder is not one of GOG's. On a worker.
pub fn uninstall(folder: &Path) -> Option<Result<(), String>> {
    let program = uninstaller(folder)?;
    let started = super::checkout::open_external_checked(&program.to_string_lossy());
    if started.is_ok() {
        // it asks its own questions: the library follows when it is done
        std::thread::spawn(move || {
            for _ in 0..600 {
                std::thread::sleep(Duration::from_secs(1));
                if !program.exists() {
                    std::thread::sleep(Duration::from_secs(2));
                    settle_all();
                    ui_thread::invoke(crate::shell::reload_library);
                    return;
                }
            }
        });
    }
    Some(started)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_is_taken_from_gogs_address_only() {
        let at = |url: &str| code_in(url);
        assert_eq!(
            at("https://embed.gog.com/on_login_success?origin=client&code=abc").as_deref(),
            Some("abc")
        );
        assert_eq!(
            at("https://embed.gog.com/on_login_success?origin=client"),
            None
        );
        assert_eq!(at("http://embed.gog.com/on_login_success?code=abc"), None);
        assert_eq!(
            at("https://embed.gog.com.evil.test/on_login_success?code=abc"),
            None
        );
        assert_eq!(at("https://auth.gog.com/on_login_success?code=abc"), None);
        assert!(
            login_url().contains("redirect_uri=https%3A%2F%2Fembed.gog.com%2Fon_login_success")
        );
    }

    #[test]
    fn names_meet_whatever_their_signs() {
        assert_eq!(
            plain("The Witcher® 3: Wild Hunt"),
            plain("the witcher 3 - wild hunt")
        );
        assert_eq!(plain("Pillars & Co"), plain("Pillars and Co"));
        assert_ne!(plain("Fallout"), plain("Fallout 2"));
        assert_eq!(
            names("The Witcher 3: Wild Hunt - Game of the Year Edition"),
            [
                "The Witcher 3: Wild Hunt - Game of the Year Edition",
                "The Witcher 3: Wild Hunt"
            ]
        );
        assert_eq!(names("Celeste"), ["Celeste"]);
        // the longest ending goes, not a part of it
        assert_eq!(names("Prey Digital Deluxe Edition")[1], "Prey");
        assert_eq!(names("Gold Edition").len(), 1);
    }

    #[test]
    fn play_times_are_read_with_their_holes() {
        let mut out = HashMap::new();
        let answer = json!({ "pages": 1, "_embedded": { "items": [
            { "game": { "id": "10" }, "stats": { "5": { "playtime": 90, "lastSession": "2021-02-26T21:31:24+00:00" } } },
            { "game": { "id": 11 }, "stats": [] },
            { "game": { "id": 12 }, "stats": { "5": { "playtime": 3, "lastSession": null } } },
        ] } });
        played_in(&answer, &mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(out["10"].ms, 5_400_000.0);
        assert_eq!(out["10"].last, Some(1_614_375_084_000));
        assert_eq!(
            out["12"],
            Played {
                ms: 180_000.0,
                last: None
            }
        );
    }

    #[test]
    fn a_program_follows_the_installer_unless_the_player_chose_one() {
        let dir = std::env::temp_dir().join(format!("marelle-gog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("game.exe");
        std::fs::write(&exe, b"x").unwrap();
        let here = Installed {
            program: exe.clone(),
            options: "-conf game.conf".into(),
        };
        let mut game = Obj::new();
        mark(&mut game, "10", None, Some(&here));
        assert_eq!(text(&game, "executablePath"), exe.to_str());
        assert_eq!(text(&game, "launchOptions"), Some("-conf game.conf"));
        assert!(!settle(&mut game, Some(&here)));

        std::fs::remove_file(&exe).unwrap();
        assert!(settle(&mut game, None));
        assert_eq!(text(&game, "executablePath"), None);
        assert_eq!(text(&game, "launchOptions"), None);
        assert_eq!(text(&game, "gogId"), Some("10"));

        // the player's own, on a drive that is unplugged for now
        game.insert("executablePath".into(), json!("Z:\\Games\\own.exe"));
        assert!(!settle(&mut game, None));
        assert_eq!(text(&game, "executablePath"), Some("Z:\\Games\\own.exe"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_gogs_folders_have_its_uninstaller() {
        let dir = std::env::temp_dir().join(format!("marelle-gog-un-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("unins000.exe"), b"x").unwrap();
        assert_eq!(uninstaller(&dir), None);
        std::fs::write(dir.join("goggame-10.info"), b"{}").unwrap();
        assert_eq!(uninstaller(&dir), Some(dir.join("unins000.exe")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
