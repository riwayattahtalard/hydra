//! Dev-OS fork: what the recomp lists of both modes share: the catalog with
//! the emulators, what is installed, which rows are on screen (the catalog
//! has more than 3000 entries), and the line that says when one changed.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use hydra_emulators::{config, recompilation as recomp, retroarch};
use hydra_recomp::model::{Catalog, CatalogItem};
use hydra_recomp::query::InstallInfo;
use hydra_recomp::{emulators, fetch};

use crate::app;
use crate::marelle::say;

/// The ports installed by this app and the emulators set up, by slug.
/// Worker thread.
pub fn installed() -> HashMap<String, InstallInfo> {
    let db = app::db();
    let downloads = super::recompilation::downloads_path();
    let mut map: HashMap<String, InstallInfo> = db
        .entries::<String>(hydra_db::keys::RECOMPILATION_INSTALLS)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(slug, _)| {
            let object_id = format!("{}{slug}", hydra_recomp::OBJECT_ID_PREFIX);
            let r = recomp::Ref::parse(&object_id, &slug)?;
            let state = recomp::install_state(&db, &r, &downloads);
            state.installed.then(|| {
                (
                    slug,
                    InstallInfo {
                        version: state.version,
                        adopted: false,
                    },
                )
            })
        })
        .collect();
    let ready = config::get_all_emulator_configs(&db)
        .into_iter()
        .filter(|(_, c)| c.executable_path.is_some())
        .map(|(system, _)| system)
        .chain(
            retroarch::get_config(&db)
                .executable_path
                .is_some()
                .then(|| "retroarch".to_string()),
        );
    // an emulator updates itself: no version, so never "update"
    map.extend(ready.map(|system| (emulators::slug(&system), InstallInfo::default())));
    map
}

/// The catalog as it is in memory or on disk, and whether something in it is
/// due for a refresh. Worker thread.
pub fn local() -> Option<(Arc<Catalog>, bool)> {
    let dir = hydra_recomp::default_cache_dir();
    let (catalog, stale) = fetch::shared_or_disk(&dir)?;
    let (releases, old) = emulators::load_disk(&dir);
    Some((emulators::join(&catalog, &releases), stale || old))
}

/// Downloads what is stale (everything when `force`d). `None`: nothing was.
/// Worker thread.
pub fn refresh(force: bool) -> Option<Result<Arc<Catalog>, String>> {
    let dir = hydra_recomp::default_cache_dir();
    let client = hydra_store::http_client();
    let known = fetch::shared_or_disk(&dir);
    let (mut releases, old) = emulators::load_disk(&dir);
    let ports = match known {
        Some((catalog, false)) if !force => {
            if !old {
                return None;
            }
            catalog
        }
        known => match fetch::refresh_shared(&client, &dir) {
            Ok(catalog) => {
                super::recomp_adopt::adopt_launcher_library(&catalog);
                catalog
            }
            // a failed refresh keeps the cached catalog on screen
            Err(error) => match known {
                Some((catalog, _)) => catalog,
                None => return Some(Err(error)),
            },
        },
    };
    if old || force {
        releases = emulators::refresh(&client, &dir);
    }
    Some(Ok(emulators::join(&ports, &releases)))
}

/// The rows to draw of `rows` rows `pitch` apart, the first one `top` under
/// the viewport's top edge (negative once scrolled past), with `extra` more
/// on each side.
pub fn rows_shown(rows: usize, pitch: f32, top: f32, viewport: f32, extra: usize) -> Range<usize> {
    if pitch <= 0. {
        return 0..rows;
    }
    let first = (-top / pitch).floor().max(0.) as usize;
    let last = ((viewport - top) / pitch).ceil().max(0.) as usize;
    let end = (last + extra).min(rows);
    first.saturating_sub(extra).min(end)..end
}

/// "Ajouté le 22 déc." or "Mis à jour le 22 déc.": what the order by news
/// goes by.
pub fn news(item: &CatalogItem) -> Option<String> {
    let updated = item.released_at > item.added_at;
    let date = super::recomp_words::day(if updated {
        &item.released_at
    } else {
        &item.added_at
    })?;
    let what = if updated {
        say("Updated", "Mis à jour")
    } else {
        say("Added", "Ajouté")
    };
    Some(format!("{what} {date}"))
}

#[cfg(test)]
mod tests {
    use super::rows_shown;

    #[test]
    fn only_the_rows_on_screen() {
        // at the top, in the middle, at the end, past it
        assert_eq!(rows_shown(500, 200., 150., 800., 2), 0..6);
        assert_eq!(rows_shown(500, 200., -20_000., 800., 2), 98..106);
        assert_eq!(rows_shown(10, 200., -1_400., 800., 2), 5..10);
        assert_eq!(rows_shown(3, 200., -9_000., 800., 2), 3..3);
        assert_eq!(rows_shown(0, 200., 0., 800., 2), 0..0);
    }
}
