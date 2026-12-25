//! Dev-OS fork: the server the app runs on this PC, then its move to another
//! one, with the app's own code. Needs Node 22.18 or newer and `npm install`
//! in `server/`:
//!
//! `cargo test -p hydra-core --test local_server -- --ignored`

use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use hydra_core::api::{HydraApi, Options};
use hydra_core::{download_sources, library_actions, library_sync, local_server, own_server};
use hydra_db::{Db, keys};
use serde_json::{Value, json};

struct Pi(Child);
impl Drop for Pi {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn sign_up(client: &reqwest::blocking::Client, address: &str) -> Value {
    use base64::Engine;
    let page = client
        .post(format!("{address}/account/sign-up"))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body("username=marelle&password=correct+horse")
        .send()
        .unwrap()
        .text()
        .unwrap();
    let payload = page.split("auth?payload=").nth(1).expect("no session");
    let payload = payload.split(['"', '&']).next().unwrap();
    let payload = payload
        .replace("%3D", "=")
        .replace("%2B", "+")
        .replace("%2F", "/");
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload)
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

/// A download source on this PC: its address.
fn serve_source() -> String {
    use std::io::{BufRead, BufReader, Write};
    let feed = json!({ "name": "Test source", "downloads": [
        { "title": "Marelle Quest v1.2 (Multi5)", "uris": ["https://example.org/quest.zip"],
          "uploadDate": "2026-12-01T00:00:00.000Z", "fileSize": "1 GB" },
        { "title": "Nobody Knows This One", "uris": ["https://example.org/other.zip"],
          "uploadDate": "2026-12-01T00:00:00.000Z", "fileSize": "1 GB" },
    ] })
    .to_string();
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = format!("http://{}/list.json", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let request = BufReader::new(stream.try_clone().unwrap());
            for line in request.lines() {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            let length = feed.len();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{feed}"
            )
            .unwrap();
        }
    });
    address
}

/// The app matches its sources with the titles of the user's own server.
fn sources_find_their_games(db: &Db, api: &HydraApi, server: &str, data: &std::path::Path) {
    let added = Command::new("node")
        .current_dir(server)
        .args(["--disable-warning=ExperimentalWarning", "-e"])
        .arg(
            "const { DatabaseSync } = require('node:sqlite'); \
             new DatabaseSync(process.env.CATALOGUE).exec(\"INSERT INTO games (shop, object_id, title, norm) \
             VALUES ('steam', '777', 'Marelle Quest', 'marelle quest'), ('steam', '778', 'Another Game', 'another game')\")",
        )
        .env("CATALOGUE", data.join("catalogue.db"))
        .status()
        .unwrap();
    assert!(added.success());
    download_sources::add(db, api, &serve_source()).unwrap();
    let source = &download_sources::stored(db)[0];
    assert_eq!(source["status"], "MATCHED", "{source}");
    assert_eq!(source["name"], "Test source");
    let downloads = download_sources::downloads(db, "steam", "777");
    assert_eq!(downloads.len(), 1);
    assert_eq!(
        downloads[0]["uris"],
        json!(["https://example.org/quest.zip"])
    );
    assert!(download_sources::downloads(db, "steam", "778").is_empty());

    let games = download_sources::games_of(db, &[download_sources::id_of(source)]);
    assert_eq!(games, ["steam:777"]);
    let body = json!({ "title": "", "take": 10, "skip": 0, "games": games });
    let found = api
        .post_gzip("/catalogue/search", &body, Options::public())
        .unwrap();
    assert_eq!(found["count"], 1, "{found}");
    assert_eq!(found["edges"][0]["objectId"], "777");
}

/// Time played before the account goes up once, with the game.
fn play_time_is_counted_once(db: &Db, api: &HydraApi) {
    const WAITING: &str = "unsyncedDeltaPlayTimeInMilliseconds";
    let put = |id: &str, remote: Value, waiting: i64| {
        let game = json!({
            "objectId": id, "shop": "steam", "title": id, "remoteId": remote, "isDeleted": false,
            "playTimeInMilliseconds": 2_275_501, WAITING: waiting,
            "lastTimePlayed": "2026-12-01T20:00:00.000Z",
        });
        db.put_in(keys::GAMES, &format!("steam:{id}"), &game)
            .unwrap();
    };
    let game = |id: &str| -> Value { db.get_in(keys::GAMES, &format!("steam:{id}")).unwrap() };
    let on_server = |id: &str| {
        let answer = api.get(
            &format!("/profile/games/steam/{id}"),
            &[],
            Options::default(),
        );
        answer.unwrap()["playTimeInSeconds"].as_f64()
    };
    let merge = || {
        let context = library_sync::MergeContext {
            can_reconcile_custom_artwork: false,
            auth: None,
            current: &|| true,
            progress: None,
            epic_connection_id: None,
        };
        library_sync::merge_with_remote_games(db, api, &context).unwrap();
    };
    // the library's first upload, and a game added on its own
    put("801", Value::Null, 2_037_191);
    assert_eq!(
        library_sync::upload_local_games(db, api, &|| true).unwrap(),
        1
    );
    put("802", Value::Null, 2_037_191);
    let added = game("802");
    library_actions::create_game(db, api, added.as_object().unwrap()).unwrap();
    for id in ["801", "802"] {
        assert_eq!(on_server(id), Some(2275.), "{id}");
        assert_eq!(game(id)[WAITING].as_f64(), Some(0.), "{id}");
    }
    // a library an older version left waiting is put right, once
    put("801", json!("known"), 2_037_191);
    merge();
    assert_eq!(game("801")[WAITING].as_f64(), Some(0.));
    put("801", json!("known"), 60_000);
    merge();
    assert_eq!(game("801")[WAITING].as_f64(), Some(60_000.));
    for id in ["801", "802"] {
        db.delete_in(keys::GAMES, &format!("steam:{id}")).unwrap();
    }
}

#[test]
#[ignore = "needs Node and server/node_modules"]
fn everything_moves_and_the_session_goes_on() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let dir = std::env::temp_dir().join(format!("local-server-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("logs")).unwrap();
    // SAFETY: the only test of this program, before any thread
    unsafe {
        std::env::set_var("HYDRA_USER_DATA", &dir);
        std::env::set_var("CATALOGUE_SYNC", "0");
        std::env::remove_var("MAIN_VITE_API_URL");
    }

    // A new installation runs its own server, and calls wait for it
    own_server::prepare(&dir, None);
    let here = own_server::saved().expect("this PC's server");
    assert!(here.local);
    local_server::start(&dir);
    let client = reqwest::blocking::Client::new();
    let db = Arc::new(Db::open(dir.join("db")).unwrap());
    let api = HydraApi::new(db.clone(), client.clone());
    api.get("/health", &[], Options::public()).unwrap();

    let session = sign_up(&client, &here.address);
    let auth = Options {
        needs_auth: true,
        timeout: None,
    };
    api.sign_in(
        session["accessToken"].as_str().unwrap(),
        session["refreshToken"].as_str().unwrap(),
        session["expiresIn"].as_f64().unwrap(),
    );
    api.post(
        "/profile/games",
        &json!({ "shop": "steam", "objectId": "400", "playTimeInMilliseconds": 5000 }),
        auth,
    )
    .unwrap();

    // A port of the catalog: the server has no picture of it, ours stays
    api.post(
        "/profile/games",
        &json!({ "shop": "launchbox", "objectId": "ext_longshot" }),
        auth,
    )
    .unwrap();
    let games = library_sync::fetch_remote_profile_games(&api).unwrap();
    let port = games
        .iter()
        .find(|game| game["objectId"] == "ext_longshot")
        .and_then(Value::as_object)
        .unwrap();
    assert!(port["coverImageUrl"].is_null());
    let ours = json!({ "coverImageUrl": "https://catalog/cover.jpg" });
    let merged = library_sync::build_remote_shop_assets(port, None, ours.as_object(), 1);
    assert_eq!(merged["coverImageUrl"], ours["coverImageUrl"]);

    play_time_is_counted_once(&db, &api);

    // A copy of the accounts, one more game, and back: still signed in
    let server = concat!(env!("CARGO_MANIFEST_DIR"), "/../../server");
    let data = dir.join("local-server");
    sources_find_their_games(&db, &api, server, &data);
    let made = Command::new("node")
        .current_dir(server)
        .args(["src/cli.ts", "backup-daily"])
        .arg(data.join("backups"))
        .env("DATA_DIR", &data)
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(made.success());
    api.post(
        "/profile/games",
        &json!({ "shop": "steam", "objectId": "620" }),
        auth,
    )
    .unwrap();
    let has = |id: &str| {
        let games = api.get("/profile/games", &[], auth).unwrap();
        games.to_string().contains(&format!("\"{id}\""))
    };
    assert!(has("400") && has("620"));
    let copies = local_server::backups(&dir);
    assert_eq!(copies.len(), 1);
    assert!(local_server::restore(&dir, "main-2020-01-01.db").is_err());
    assert!(has("620"));
    local_server::restore(&dir, &copies[0].file).unwrap();
    assert!(has("400") && !has("620"));
    assert_eq!(local_server::backups(&dir).len(), 2);

    // The "Raspberry Pi"
    let port = std::net::TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let _pi = Pi(Command::new("node")
        .current_dir(server)
        .args(["--disable-warning=ExperimentalWarning", "src/main.ts"])
        .env("DATA_DIR", dir.join("pi"))
        .env("HOST", "127.0.0.1")
        .env("PORT", port.to_string())
        .env("INVITE_CODE", "letmein")
        .stdout(Stdio::null())
        .spawn()
        .unwrap());
    let address = format!("127.0.0.1:{port}");
    let found = (0..100)
        .find_map(|_| {
            std::thread::sleep(Duration::from_millis(100));
            own_server::check(&client, &address).ok()
        })
        .expect("the other server didn't start");
    assert!(found.empty && found.server.id != here.id);

    // Refused: this PC's server goes on
    let target = &found.server.address;
    assert_eq!(
        local_server::move_to(&dir, target, "wrong"),
        Err("move/bad-code".to_string())
    );
    assert!(api.get("/profile/me", &[], auth).is_ok());

    local_server::move_to(&dir, target, "letmein").unwrap();
    assert!(api.get("/profile/me", &[], auth).is_err());
    let moved = own_server::check(&client, &address).unwrap();
    assert!(!moved.empty);
    assert_eq!(moved.server.id, here.id);

    // The same session, there
    let token = session["accessToken"].as_str().unwrap();
    let games: Value = client
        .get(format!("{target}/profile/games"))
        .bearer_auth(token)
        .send()
        .unwrap()
        .json()
        .unwrap();
    assert!(games.to_string().contains("\"400\""), "{games}");
    // A next start on this PC would be another, empty server
    assert_ne!(local_server::choice(&dir).unwrap().id, here.id);
    drop(db);
    let _ = std::fs::remove_dir_all(&dir);
}
