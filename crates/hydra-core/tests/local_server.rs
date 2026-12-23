//! Dev-OS fork: the server the app runs on this PC, then its move to another
//! one, with the app's own code. Needs Node 22.18 or newer and `npm install`
//! in `server/`:
//!
//! `cargo test -p hydra-core --test local_server -- --ignored`

use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use hydra_core::api::{HydraApi, Options};
use hydra_core::{local_server, own_server};
use hydra_db::Db;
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

    // A copy of the accounts, one more game, and back: still signed in
    let server = concat!(env!("CARGO_MANIFEST_DIR"), "/../../server");
    let data = dir.join("local-server");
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
