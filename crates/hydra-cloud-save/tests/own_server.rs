//! Dev-OS fork: the app's own code against a running Marelle server
//! (`server/`), to run after a merge from upstream. It makes a new account,
//! so use a throwaway server:
//!
//! - in `server/`: `npm start`, with `DATA_DIR` on a temporary folder and
//!   `INVITE_CODE=test` (the save rules take a minute to arrive);
//! - here: `cargo test -p hydra-cloud-save --test own_server -- --ignored`,
//!   with `MAIN_VITE_API_URL=http://127.0.0.1:3000` and
//!   `OWN_SERVER_INVITE=test`.

use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use hydra_cloud_save::cloud_save::manifest::{get_save_rules_for_game, GetSaveRulesForGameInput};
use hydra_cloud_save::contract::{self, PrepareFile};
use hydra_cloud_save::snapshot::aggregate_hash;
use hydra_core::api::{HydraApi, Options};
use hydra_core::{library_sync, own_server, realtime::Realtime};
use hydra_db::{keys, Db};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

fn hash(text: &str) -> String {
    Sha256::digest(text)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn percent_decode(text: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = text.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        if byte == b'%' {
            let hex = std::str::from_utf8(&tail[..2]).unwrap();
            bytes.push(u8::from_str_radix(hex, 16).unwrap());
            rest = &tail[2..];
        } else {
            bytes.push(byte);
            rest = tail;
        }
    }
    String::from_utf8(bytes).unwrap()
}

/// Signs up on the server's page and reads the link that comes back to the app.
fn sign_up(client: &reqwest::blocking::Client, server: &str) -> Value {
    let name = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let invite = std::env::var("OWN_SERVER_INVITE").unwrap_or_default();
    let page = client
        .post(format!("{server}/account/sign-up"))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(format!(
            "username=live{name}&password=correct+horse&invite={invite}"
        ))
        .send()
        .unwrap()
        .text()
        .unwrap();
    let start = page.find("payload=").expect("signed up") + "payload=".len();
    let payload = page[start..].split(['"', '&', '<']).next().unwrap();
    let payload = base64::engine::general_purpose::STANDARD
        .decode(percent_decode(payload))
        .unwrap();
    serde_json::from_slice(&payload).unwrap()
}

#[test]
#[ignore = "needs a running Marelle server"]
fn the_app_and_the_server_agree() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let address = std::env::var("MAIN_VITE_API_URL").expect("the server's address");
    let client = reqwest::blocking::Client::new();
    let server = own_server::check(&client, &address).unwrap().server;

    let dir = std::env::temp_dir().join(format!("own-server-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let db = Arc::new(Db::open(dir.join("db")).unwrap());
    let api = Arc::new(HydraApi::new(db.clone(), client.clone()));
    let session = sign_up(&client, &server.address);
    api.sign_in(
        session["accessToken"].as_str().unwrap(),
        session["refreshToken"].as_str().unwrap(),
        session["expiresIn"].as_f64().unwrap(),
    );

    library(&db, &api);
    cloud_save(&client, &api);
    save_rules(&api, &server.address, &dir);
    realtime(&api);

    drop((api, db));
    let _ = std::fs::remove_dir_all(&dir);
}

fn library(db: &Db, api: &HydraApi) {
    for (id, title, played) in [
        ("620", "Portal 2", 3_600_000),
        ("292030", "The Witcher 3", 60_000),
    ] {
        db.put_in(
            keys::GAMES,
            &format!("steam:{id}"),
            &json!({
                "objectId": id, "shop": "steam", "title": title, "remoteId": null,
                "playTimeInMilliseconds": played, "lastTimePlayed": "2026-12-01T20:00:00.000Z",
                "isDeleted": false, "favorite": id == "620",
            }),
        )
        .unwrap();
    }
    assert_eq!(
        library_sync::upload_local_games(db, api, &|| true).unwrap(),
        2
    );
    let remote = library_sync::fetch_remote_profile_games(api).unwrap();
    assert_eq!(remote.len(), 2);
    let portal = remote.iter().find(|g| g["objectId"] == "620").unwrap();
    assert_eq!(portal["playTimeInSeconds"], 3600);
    assert_eq!(portal["isFavorite"], true);

    let context = library_sync::MergeContext {
        can_reconcile_custom_artwork: true,
        auth: library_sync::auth_context(db),
        current: &|| true,
        progress: None,
        epic_connection_id: None,
    };
    library_sync::merge_with_remote_games(db, api, &context).unwrap();
    let game: Value = db.get_in(keys::GAMES, "steam:620").unwrap();
    assert_eq!(game["remoteId"], portal["id"], "tied to the account");
    assert_eq!(
        library_sync::upload_local_games(db, api, &|| true).unwrap(),
        0
    );
}

fn cloud_save(client: &reqwest::blocking::Client, api: &HydraApi) {
    let variants = json!([{ "variantId": hash("variant"), "kind": "default" }]);
    let files = json!([{
        "variantId": hash("variant"), "rawPath": "<home>/save", "relativePath": "a.sav",
        "hash": hash("one"), "sizeBytes": 3, "lastModifiedAt": "2026-12-01T00:00:00.000Z",
    }]);
    let checked_variants = contract::validate_variants(&variants, Some("steam")).unwrap();
    let checked_files = contract::validate_files(&files, Some(&checked_variants)).unwrap();
    let snapshot_hash = aggregate_hash(&checked_variants, &checked_files).unwrap();
    let post = |path: &str, body: Value| api.post(path, &body, Options::default()).unwrap();
    let get =
        |path: &str, query: &[(&str, String)]| api.get(path, query, Options::default()).unwrap();

    let prepared = contract::validate_prepare_response(&post(
        "/profile/cloud-saves/prepare-snapshot",
        json!({
            "shop": "steam", "objectId": "620", "platform": "windows", "hostname": "pc",
            "snapshotHash": snapshot_hash, "baseVersion": 0, "customPathRawPaths": [],
            "variants": variants, "files": files,
        }),
    ))
    .unwrap();
    assert_eq!(prepared.snapshot_hash, snapshot_hash);
    let PrepareFile::Upload { upload_url, .. } = &prepared.files[0] else {
        panic!("nothing was there yet");
    };
    let checksum = base64::engine::general_purpose::STANDARD.encode(Sha256::digest("one"));
    let sent = client
        .put(upload_url)
        .header("x-amz-checksum-sha256", checksum)
        .body("one")
        .send()
        .unwrap();
    assert_eq!(sent.status(), 200);
    let committed = contract::validate_commit_response(&post(
        "/profile/cloud-saves/commit-snapshot",
        json!({ "pendingSnapshotId": prepared.pending_snapshot_id }),
    ))
    .unwrap();
    assert_eq!(committed.aggregate_hash, snapshot_hash);

    let list = get(
        "/profile/cloud-saves/snapshots",
        &[("shop", "steam".into()), ("objectId", "620".into())],
    );
    let summary = contract::validate_snapshot_summary(&list[0]).unwrap();
    assert_eq!(summary.id, committed.snapshot_id);
    let id = [("snapshotId", summary.id.clone())];
    let manifest = contract::validate_restore_manifest(&get(
        "/profile/cloud-saves/snapshot-restore-manifest",
        &id,
    ))
    .unwrap();
    assert_eq!(
        aggregate_hash(&manifest.variants, &manifest.files).unwrap(),
        summary.aggregate_hash
    );
    let urls =
        contract::validate_download_urls(&get("/profile/cloud-saves/snapshot-download-urls", &id))
            .unwrap();
    assert_eq!(
        client.get(&urls[0].1).send().unwrap().text().unwrap(),
        "one"
    );
}

fn save_rules(api: &HydraApi, server: &str, dir: &std::path::Path) {
    let document = api
        .get("/games/steam/292030/save-rules", &[], Options::default())
        .unwrap();
    assert_eq!(document["formatVersion"], 1);
    assert_eq!(document["objectId"], "292030");
    let files = document["files"].as_array().unwrap().len();
    // The whole file, the way out when that answer is missing
    let rules = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(get_save_rules_for_game(GetSaveRulesForGameInput {
            shop: "steam".into(),
            object_id: "292030".into(),
            title: None,
            remote_id: None,
            user_data_path: dir.to_string_lossy().into_owned(),
            source_url: Some(format!("{server}/manifest.yaml")),
            recompilation_rules: None,
        }))
        .unwrap();
    assert!(files > 8, "The Witcher 3 has rules of its own");
    assert_eq!(rules.rules.len(), files);
}

fn realtime(api: &Arc<HydraApi>) {
    let (sender, receiver) = mpsc::channel();
    let socket = Realtime::new(
        api.clone(),
        |_| {},
        move |again| {
            let _ = sender.send(again);
        },
    );
    socket.connect();
    let answer = receiver.recv_timeout(Duration::from_secs(20));
    socket.close();
    assert_eq!(answer, Ok(false), "the first connection");
}
