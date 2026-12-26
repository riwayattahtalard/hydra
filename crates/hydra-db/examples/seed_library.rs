//! Dev-OS fork: fills a test data folder with made-up games, for screenshots
//! of a full library without anyone's real one.
//!
//!   cargo run -p hydra-db --example seed_library -- <data folder>

use hydra_db::{Db, keys};
use serde_json::{Value, json};

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;

fn iso(ms_ago: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let secs = now - ms_ago / 1000;
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // civil date from a day count (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

fn main() {
    let folder = std::env::args().nth(1).expect("the data folder");
    let folder = std::path::PathBuf::from(folder);
    let db = Db::open(folder.join("hydra-db")).expect("open the database");
    // appid, title, hours played, days since, favorite, installed, size in GB, status
    let games: &[(&str, &str, i64, i64, bool, bool, i64, &str)] = &[
        ("1245620", "ELDEN RING", 86, 1, true, true, 60, "playing"),
        ("1145360", "Hades", 31, 4, true, true, 15, "finished"),
        ("413150", "Stardew Valley", 12, 9, false, true, 1, "playing"),
        ("1091500", "Cyberpunk 2077", 2, 260, false, true, 83, "todo"),
        (
            "292030",
            "The Witcher 3: Wild Hunt",
            3,
            420,
            false,
            true,
            57,
            "abandoned",
        ),
        ("367520", "Hollow Knight", 0, -1, false, true, 9, ""),
        ("504230", "Celeste", 8, 30, false, false, 0, "finished"),
        ("753640", "Outer Wilds", 0, -1, false, false, 0, "todo"),
        (
            "1174180",
            "Red Dead Redemption 2",
            41,
            190,
            false,
            true,
            120,
            "",
        ),
        ("620", "Portal 2", 9, 700, false, false, 0, "finished"),
        ("268910", "Cuphead", 1, 95, false, true, 4, ""),
        (
            "1086940",
            "Baldur's Gate 3",
            19,
            14,
            false,
            true,
            146,
            "playing",
        ),
    ];
    for &(id, title, hours, days, favorite, installed, gigas, status) in games {
        let art = format!("https://shared.steamstatic.com/store_item_assets/steam/apps/{id}");
        // an empty file: a missing program counts as uninstalled
        let exe = installed.then(|| {
            let dir = folder.join("Jeux").join(title.replace([':', '\''], ""));
            std::fs::create_dir_all(&dir).expect("the game's folder");
            std::fs::write(dir.join("game.exe"), b"").expect("the game's file");
            dir.join("game.exe").to_string_lossy().into_owned()
        });
        let mut game = json!({
            "title": title,
            "iconUrl": null,
            "libraryHeroImageUrl": format!("{art}/library_hero.jpg"),
            "logoImageUrl": format!("{art}/logo.png"),
            "objectId": id,
            "shop": "steam",
            "remoteId": null,
            "playTimeInMilliseconds": hours * HOUR,
            "lastTimePlayed": (days >= 0).then(|| iso(days * DAY)),
            "addedToLibraryAt": iso(800 * DAY),
            "isDeleted": false,
            "favorite": favorite,
            "executablePath": exe,
            "installedSizeInBytes": (gigas > 0).then(|| gigas << 30),
        });
        // some came with a linked account (Epic's need a signed-in one)
        match id {
            "504230" | "753640" | "620" | "1174180" | "1086940" => {
                game["hasActiveSteamImport"] = Value::Bool(true);
            }
            "292030" => game["gogId"] = Value::from("1207664663"),
            _ => {}
        }
        if !status.is_empty() {
            game["playStatus"] = Value::from(status);
            game["playStatusAt"] = Value::from(iso(DAY));
        }
        db.put_in(keys::GAMES, &format!("steam:{id}"), &game)
            .expect("write");
    }
    // A port, in the classics' shop: its wide art has an empty middle
    let port = json!({
        "title": "Longshot",
        "coverImageUrl": "https://recompstore.com/media/pc-hookshot-cover-1fae90af.jpg",
        "libraryHeroImageUrl": "https://recompstore.com/media/pc-longshot-hero4k-4d47f0f7.jpg",
        "objectId": "ext_longshot",
        "shop": "launchbox",
        "remoteId": null,
        "playTimeInMilliseconds": HOUR / 12,
        "lastTimePlayed": iso(0),
        "addedToLibraryAt": iso(DAY),
        "isDeleted": false,
        "favorite": false,
        "executablePath": null,
    });
    db.put_in(keys::GAMES, "launchbox:ext_longshot", &port)
        .expect("write");
    let preferences = json!({ "language": "fr", "launchToTrayOnStartup": false });
    db.put(keys::USER_PREFERENCES, &preferences).expect("write");
    println!("{} games in {}", games.len() + 1, folder.display());
}
