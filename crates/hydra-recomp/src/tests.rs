use std::collections::HashMap;

use chrono::TimeZone;

use crate::filters::{RecompFeatureId, RecompStatus, feature_ids, has_update, is_recently_added};
use crate::model::{RawCatalog, media_url, merge, parse, sanitize_slug};
use crate::query::{InstallInfo, Query, SortBy, run};

fn now() -> chrono::DateTime<chrono::Utc> {
    chrono::Utc.with_ymd_and_hms(2026, 12, 16, 0, 0, 0).unwrap()
}

fn sample() -> RawCatalog {
    serde_json::from_value(serde_json::json!({
        "updated": "2026-12-15",
        "origins": [{ "id": "n64", "name": "Nintendo 64" }, { "id": "ps2", "name": "PlayStation 2" }],
        "apps": [
            { "id": "Zelda64Recomp", "name": "Zelda 64", "repo": "Zelda64Recomp/Zelda64Recomp",
              "origin": "n64", "tag": "v1.2.0", "downloads": 500, "stars": 10, "genre": "adventure",
              "added": "2026-12-01", "systems": ["windows", "linux", "ios"],
              "features": ["Widescreen support", "60 FPS", "Mod support"], "cover": "/covers/z.png",
              "handheld": { "ok": true, "devices": ["Ally"], "n": 3 } },
            { "id": "pack", "name": "Pack", "repo": "a/pack", "origin": "ps2", "version": "1.0", "downloads": 50,
              "added": "2025-01-01", "status": "paused", "multiplayer": "2p",
              "games": [{ "id": "one", "name": "One" }, { "id": "", "name": "Bad" }] },
            { "id": "soon-game", "name": "Soon", "repo": "b/soon", "soon": true, "genre": "other" },
            { "id": "zelda64recomp", "name": "Duplicate", "repo": "x/y" },
            { "name": "No id", "repo": "c/d" }
        ]
    }))
    .unwrap()
}

#[test]
fn slugs_and_media_match_4x() {
    assert_eq!(sanitize_slug("  Zelda 64: Recomp!! "), "zelda-64-recomp");
    assert_eq!(
        media_url(Some("/a.png")).as_deref(),
        Some("https://recompstore.com/a.png")
    );
    assert_eq!(
        media_url(Some("https://x/a.png")).as_deref(),
        Some("https://x/a.png")
    );
    assert_eq!(media_url(Some("  ")), None);
}

#[test]
fn parse_keeps_first_slug_and_derives_fields() {
    let catalog = parse(&sample(), false);
    assert_eq!(catalog.items.len(), 3);
    let zelda = catalog.find("ZELDA64RECOMP").unwrap();
    assert_eq!(zelda.object_id, "ext_zelda64recomp");
    assert_eq!(zelda.version, "1.2.0");
    assert_eq!(zelda.author, "Zelda64Recomp");
    assert_eq!(zelda.origin_name.as_deref(), Some("Nintendo 64"));
    assert_eq!(zelda.systems.len(), 2);
    assert_eq!(
        zelda.cover_url.as_deref(),
        Some("https://recompstore.com/covers/z.png")
    );
    assert_eq!(
        zelda.feature_ids,
        vec![
            RecompFeatureId::Widescreen,
            RecompFeatureId::HighFramerate,
            RecompFeatureId::Mods
        ]
    );
    let pack = catalog.find("pack").unwrap();
    assert_eq!(pack.status, Some(RecompStatus::Paused));
    assert_eq!(pack.games.len(), 1);
    let soon = catalog.find("soon-game").unwrap();
    assert_eq!(soon.status, Some(RecompStatus::Soon));
    assert_eq!(soon.genre, None);
}

#[test]
fn merge_prefers_primary() {
    let web: RawCatalog = serde_json::from_value(serde_json::json!({
        "origins": [{ "id": "n64", "name": "Other name" }, { "id": "gc", "name": "GameCube" }],
        "apps": [{ "id": "zelda64recomp", "name": "Web Zelda", "repo": "w/z" }, { "id": "new", "name": "New", "repo": "n/n" }]
    }))
    .unwrap();
    let merged = merge(Some(sample()), Some(web));
    let catalog = parse(&merged, false);
    assert_eq!(catalog.find("zelda64recomp").unwrap().name, "Zelda 64");
    assert!(catalog.find("new").is_some());
    assert_eq!(catalog.origins.len(), 3);
    assert_eq!(catalog.origins[0].name, "Nintendo 64");
}

#[test]
fn rules_new_update_features() {
    assert!(is_recently_added("2026-12-01", now()));
    assert!(!is_recently_added("2026-10-01", now()));
    assert!(!is_recently_added("garbage", now()));
    assert!(has_update(Some("v1.0"), "1.1"));
    assert!(!has_update(Some("V1.1"), "1.1"));
    assert!(!has_update(Some("1.0"), "latest"));
    assert!(!has_update(None, "1.1"));
    assert_eq!(feature_ids(&["Gamepad + Keyboard".into()]).len(), 2);
}

#[test]
fn query_filters_counts_and_sorts() {
    let catalog = parse(&sample(), false);
    let mut installed = HashMap::new();
    installed.insert(
        "pack".to_string(),
        InstallInfo {
            version: Some("0.9".into()),
            adopted: true,
        },
    );

    let all = run(&catalog, &installed, &Query::default(), now());
    assert_eq!(all.total, 3);
    assert_eq!(all.items[0].item.slug, "zelda64recomp");
    assert_eq!(all.new_count, 1);
    assert_eq!(all.genres.len(), 1);
    assert_eq!(
        all.features
            .iter()
            .find(|c| c.id == "mods")
            .map(|c| c.count),
        Some(1)
    );
    assert!(
        all.items
            .iter()
            .any(|i| i.item.slug == "pack" && i.update_available && i.adopted)
    );

    let q = |f: fn(&mut Query)| {
        let mut query = Query::default();
        f(&mut query);
        run(&catalog, &installed, &query, now())
    };
    assert_eq!(q(|q| q.hide_upcoming = true).total, 2);
    assert_eq!(q(|q| q.multiplayer_only = true).total, 1);
    assert_eq!(q(|q| q.updates_only = true).total, 1);
    assert_eq!(q(|q| q.handheld_only = true).total, 1);
    assert_eq!(q(|q| q.feature = Some(RecompFeatureId::Mods)).total, 1);
    assert_eq!(q(|q| q.search = "nintendo".into()).total, 1);
    let by_origin = q(|q| q.origin = Some("ps2".into()));
    assert_eq!(by_origin.total, 1);
    assert_eq!(by_origin.all_count, 3);
    let by_name = q(|q| q.sort_by = SortBy::Name);
    assert_eq!(by_name.items[0].item.name, "Pack");
    assert_eq!(q(|q| q.limit = Some(0)).items.len(), 1);
}

#[test]
fn release_picks_pattern_then_guess() {
    use crate::model::RecompOs;
    use crate::release::{GitHubAsset, GitHubRelease, match_asset_pattern, select};
    assert!(match_asset_pattern(
        "Zelda64Recompiled-*-Windows.zip",
        "zelda64recompiled-1.2-windows.zip"
    ));
    assert!(!match_asset_pattern("*.zip", "a.zip.sig"));
    let asset = |name: &str| GitHubAsset {
        name: name.into(),
        size: 7,
        browser_download_url: format!("https://dl/{name}"),
    };
    let releases = vec![
        GitHubRelease {
            tag_name: "v9".into(),
            draft: true,
            prerelease: false,
            assets: vec![asset("draft-windows.zip")],
        },
        GitHubRelease {
            tag_name: "v1.2.0".into(),
            draft: false,
            prerelease: false,
            assets: vec![
                asset("port-windows.zip.sha256"),
                asset("port-linux.AppImage"),
                asset("port-win64.zip"),
                asset("Custom.7z"),
            ],
        },
    ];
    let mut catalog = parse(&sample(), false);
    let item = &mut catalog.items[0];
    let file = select(item, &releases, &RecompOs::Windows).unwrap();
    assert_eq!(
        (file.version.as_str(), file.asset_name.as_str()),
        ("1.2.0", "port-win64.zip")
    );
    assert_eq!(
        select(item, &releases, &RecompOs::Linux)
            .unwrap()
            .asset_name,
        "port-linux.AppImage"
    );
    assert!(select(item, &releases, &RecompOs::Macos).is_none());
    item.assets.insert("windows".into(), "custom.*".into());
    assert_eq!(
        select(item, &releases, &RecompOs::Windows)
            .unwrap()
            .asset_name,
        "Custom.7z"
    );
    assert!(crate::is_catalog_object_id("ext_zelda"));
    assert!(!crate::is_catalog_object_id("ext_") && !crate::is_catalog_object_id("123"));
}

#[test]
fn catalog_survives_bad_fields_and_assets_skip_wrong_cpu() {
    use crate::model::RecompOs;
    use crate::release::{GitHubAsset, GitHubRelease, select};
    let raw: RawCatalog = serde_json::from_value(serde_json::json!({
        "apps": [
            { "id": "a", "name": "A", "repo": "o/a", "assets": [], "downloads": "lots" },
            { "id": "b", "name": "B", "repo": "o/b" },
            "not an app"
        ]
    }))
    .unwrap();
    let catalog = parse(&raw, false);
    assert_eq!(catalog.items.len(), 2);
    assert!(catalog.find("a").unwrap().assets.is_empty());

    let asset = |name: &str| GitHubAsset {
        name: name.into(),
        size: 1,
        browser_download_url: format!("https://dl/{name}"),
    };
    let releases = vec![GitHubRelease {
        tag_name: "v1".into(),
        draft: false,
        prerelease: false,
        assets: vec![
            asset("Game-windows-pdb.7z"),
            asset("Game-windows-installer-arm64.exe"),
            asset("Game-windows-installer-x64.exe"),
            asset("Game-windows-portable-x64.zip"),
        ],
    }];
    let item = &catalog.items[1];
    let file = select(item, &releases, &RecompOs::Windows).unwrap();
    assert_eq!(file.asset_name, "Game-windows-portable-x64.zip");
}

/// `RECOMP_CATALOG_FILE=<pc-catalog.json> cargo test -p hydra-recomp real_catalog`
#[test]
fn real_catalog_parses() {
    let Ok(path) = std::env::var("RECOMP_CATALOG_FILE") else {
        return;
    };
    let raw: RawCatalog = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let catalog = parse(&raw, false);
    let covers = catalog
        .items
        .iter()
        .filter(|i| i.cover_url.is_some())
        .count();
    eprintln!(
        "items={} covers={} origins={}",
        catalog.items.len(),
        covers,
        catalog.origins.len()
    );
    assert!(catalog.items.len() > 2000);
}

#[test]
fn release_prefers_the_catalog_tag_over_a_newer_beta() {
    use crate::model::RecompOs;
    use crate::release::{GitHubAsset, GitHubRelease, select};
    let raw: RawCatalog = serde_json::from_value(serde_json::json!({
        "apps": [{ "id": "sm", "name": "SM", "repo": "o/sm", "version": "5.0.12", "tag": "v5.0.12" }]
    }))
    .unwrap();
    let catalog = parse(&raw, false);
    let rel = |tag: &str, prerelease: bool| GitHubRelease {
        tag_name: tag.into(),
        draft: false,
        prerelease,
        assets: vec![GitHubAsset {
            name: format!("sm-{tag}-win64.zip"),
            size: 1,
            browser_download_url: String::new(),
        }],
    };
    let releases = vec![rel("v5.1.0-b2", true), rel("v5.0.12", false)];
    let file = select(&catalog.items[0], &releases, &RecompOs::Windows).unwrap();
    assert_eq!(
        (file.tag.as_str(), file.version.as_str()),
        ("v5.0.12", "5.0.12")
    );
    assert!(!has_update(Some(&file.version), &catalog.items[0].version));
}

#[test]
fn launcher_library_lists_installs_and_dirs() {
    use crate::launcher_library::parse;
    let library = parse(
        r#"{
        "settings": { "library_dir": "C:\\Recomp Library", "library_dirs": ["D:\\More", "relative"] },
        "installed": {
            "mkw-recomp": { "name": "MKW Recomp", "path": "C:\\Recomp Library\\mkw-recomp", "exe": "mkw.exe", "version": "0.1.25" },
            "broken": { "name": "No path" }
        }
    }"#,
    );
    assert_eq!(library.library_dirs.len(), 2);
    assert_eq!(library.installs.len(), 1);
    let install = &library.installs[0];
    assert_eq!(install.id, "mkw-recomp");
    assert_eq!(install.executable.as_deref(), Some("mkw.exe"));
    assert_eq!(install.version.as_deref(), Some("0.1.25"));
    assert_eq!(parse("not json"), Default::default());
}

/// `RECOMP_CATALOG_FILE=… cargo test -p hydra-recomp catalog_timing -- --nocapture`
#[test]
fn catalog_timing() {
    let Ok(path) = std::env::var("RECOMP_CATALOG_FILE") else {
        return;
    };
    let t = std::time::Instant::now();
    let bytes = std::fs::read(path).unwrap();
    let raw: RawCatalog = serde_json::from_slice(&bytes).unwrap();
    let t_json = t.elapsed();
    let catalog = parse(&raw, false);
    let t_parse = t.elapsed() - t_json;
    let t2 = std::time::Instant::now();
    let _ = run(&catalog, &HashMap::new(), &Query::default(), now());
    eprintln!("json={t_json:?} parse={t_parse:?} query={:?}", t2.elapsed());
}

#[test]
fn folder_matcher_ids_programs_and_names() {
    use crate::folder_matcher::{Hints, Index, Strength};
    let catalog = parse(&sample(), false);
    let index = Index::new(&catalog.items);
    let none = Hints::default();
    assert_eq!(
        index
            .find("Zelda64Recomp", &none)
            .map(|(i, s)| (i.slug.as_str(), s)),
        Some(("zelda64recomp", Strength::Id))
    );
    let exe = Hints {
        executables: vec!["Zelda64Recompiled.exe".into()],
        ..Hints::default()
    };
    assert_eq!(
        index.find("stuff", &exe).map(|(_, s)| s),
        Some(Strength::Executable)
    );
    assert_eq!(
        index
            .find("Zelda 64 PC Port v1.2.0", &none)
            .map(|(i, s)| (i.slug.as_str(), s)),
        Some(("zelda64recomp", Strength::Name))
    );
    assert!(index.find("Some Other Game", &none).is_none());
    // a generic id is not found inside a longer program name
    assert!(crate::folder_matcher::is_generic("launcher"));
}

#[test]
fn emulators_join_the_ports_by_date() {
    use crate::emulators::{Release, join, newest_tag};
    use crate::query::Kind;
    let ports = parse(&sample(), false);
    let release = |system: &str, date: &str| Release {
        system: system.into(),
        version: "1".into(),
        released_at: date.into(),
    };
    let catalog = join(
        &ports,
        &[
            release("ps2", "2027-01-01T10:00:00Z"),
            release("psp", "1999-01-01T10:00:00Z"),
        ],
    );
    let q = |kind, sort_by| {
        let query = Query {
            kind,
            sort_by,
            ..Query::default()
        };
        run(&catalog, &HashMap::new(), &query, now())
    };
    let all = q(Kind::All, SortBy::Fresh);
    assert_eq!((all.total, all.emulators), (ports.items.len() + 7, 7));
    assert_eq!(all.items[0].item.emulator.as_deref(), Some("ps2"));
    let dates: Vec<&str> = all
        .items
        .iter()
        .map(|row| crate::query::freshness(&row.item))
        .collect();
    assert!(dates.is_sorted_by(|a, b| a >= b));
    assert_eq!(q(Kind::Games, SortBy::Fresh).total, ports.items.len());
    assert_eq!(q(Kind::Emulators, SortBy::Name).total, 7);
    // the shared catalog itself stays as it is
    assert!(ports.items.iter().all(|item| item.emulator.is_none()));

    let tags = ["nJoy", "2606", "2609", "2609b", "2609a", "5.0"];
    assert_eq!(newest_tag(tags.into_iter()), Some("2609b"));
}

#[test]
fn every_match_is_listed_and_announced_ports_too() {
    let mut raw = sample();
    let model = raw.apps.as_ref().unwrap()[0].clone();
    raw.apps = Some(
        (0..700)
            .map(|n| {
                let mut app = model.clone();
                app.id = Some(format!("port-{n}"));
                if n == 0 {
                    app.systems = None;
                    app.soon = Some(true);
                }
                app
            })
            .collect(),
    );
    let query = Query {
        os: Some(crate::model::RecompOs::Windows),
        limit: Some(crate::query::MAX_LIMIT),
        ..Query::default()
    };
    let result = run(&parse(&raw, false), &HashMap::new(), &query, now());
    assert_eq!((result.total, result.items.len()), (700, 700));
}
