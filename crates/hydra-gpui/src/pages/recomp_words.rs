//! Dev-OS fork: how the recomp screens (normal mode and Big Picture) write
//! the catalog's values: counts, sizes, dates, genres, needs, badges.

use gpui::Rgba;
use hydra_recomp::filters::{RecompStatus, is_recently_added};
use hydra_recomp::model::CatalogItem;

use crate::marelle::{self, french, say};
use crate::theme::hex;

/// "797 K", "3,7 M".
pub fn count(n: u64) -> String {
    let short = |value: f64, unit: &str| {
        let text = if value >= 10. {
            format!("{value:.0}")
        } else {
            format!("{value:.1}")
        };
        let text = text.trim_end_matches(".0").to_string();
        if french() {
            format!("{} {unit}", text.replace('.', ","))
        } else {
            format!("{text}{unit}")
        }
    };
    if n >= 1_000_000 {
        short(n as f64 / 1_000_000., "M")
    } else if n >= 1_000 {
        short(n as f64 / 1_000., "K")
    } else {
        n.to_string()
    }
}

/// The catalog's "1.2 GB" as the interface writes it: "1,2 Go".
pub fn size(label: &str) -> String {
    if !french() {
        return label.to_string();
    }
    match label.trim().split_once(' ') {
        Some((value, unit)) => {
            let unit = match unit {
                "B" => "o",
                "KB" => "Ko",
                "MB" => "Mo",
                "GB" => "Go",
                other => other,
            };
            format!("{} {unit}", value.replace('.', ","))
        }
        None => label.to_string(),
    }
}

/// The same label in bytes.
pub fn size_bytes(label: &str) -> Option<u64> {
    let (value, unit) = label.trim().split_once(' ')?;
    let value: f64 = value.replace(',', ".").parse().ok()?;
    let factor = match unit {
        "KB" => 1024.,
        "MB" => 1024. * 1024.,
        "GB" => 1024. * 1024. * 1024.,
        _ => return None,
    };
    Some((value * factor) as u64)
}

/// "14 août 2026" / "Aug 14, 2026"; nothing for a missing date.
pub fn date(iso: &str) -> Option<String> {
    use chrono::Datelike;
    let day = iso.trim().split('T').next()?;
    let day = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
    let month = day.month0() as usize;
    const FR: [&str; 12] = [
        "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
        "déc.",
    ];
    Some(if french() {
        format!("{} {} {}", day.day(), FR[month], day.year())
    } else {
        day.format("%b %-d, %Y").to_string()
    })
}

/// "le 22 déc." / "Dec 22"; "en nov. 2025" / "Nov 2025" for another year.
pub fn day(iso: &str) -> Option<String> {
    use chrono::Datelike;
    let text = date(iso)?;
    let year = chrono::Utc::now().year().to_string();
    if let Some(short) = text.strip_suffix(&year) {
        return Some(format!(
            "{}{}",
            say("", "le "),
            short.trim_end_matches([' ', ','])
        ));
    }
    let words: Vec<&str> = text.split(' ').collect();
    Some(match words[..] {
        [_, month, year] if french() => format!("en {month} {year}"),
        [month, _, year] => format!("{month} {year}"),
        _ => text,
    })
}

/// The catalog's genres, in the filter's order.
pub const GENRES: [&str; 9] = [
    "action",
    "adventure",
    "fighting",
    "platformer",
    "puzzle",
    "racing",
    "rpg",
    "shooter",
    "sports",
];

pub fn genre(id: &str) -> String {
    match id {
        "action" => "Action".into(),
        "adventure" => say("Adventure", "Aventure").into(),
        "fighting" => say("Fighting", "Combat").into(),
        "platformer" => say("Platformer", "Plateforme").into(),
        "puzzle" => say("Puzzle", "Réflexion").into(),
        "racing" => say("Racing", "Course").into(),
        "rpg" => "RPG".into(),
        "shooter" => say("Shooter", "Tir").into(),
        "sports" => "Sport".into(),
        other => other.to_string(),
    }
}

/// What the player brings. The catalog writes it in English; its usual
/// sentence is translated, the others stay as they are.
pub fn needs(text: &str) -> String {
    match text.trim().strip_prefix("Your own copy of ") {
        // "of each game (disc image…)" is a sentence, not a title
        Some(game) if french() && !game.starts_with("each ") => {
            format!("Votre propre copie de {game}")
        }
        _ => text.trim().to_string(),
    }
}

/// The line under a cover: what makes the port easy, else its console.
pub fn under_cover(item: &CatalogItem) -> String {
    if hydra_recomp::query::is_easy_setup(item) {
        return say("Easy setup", "Configuration facile").into();
    }
    item.origin_name.clone().unwrap_or_else(|| "PC".into())
}

/// The one badge a cover carries, with its color.
pub fn badge(item: &CatalogItem, installed: bool, update: bool) -> Option<(&'static str, Rgba)> {
    let citron = hex(marelle::CITRON);
    let quiet = hex(marelle::SINK);
    if update {
        return Some((say("Update", "Mise à jour"), citron));
    }
    if installed {
        return Some((say("Installed", "Installé"), citron));
    }
    if item.emulator.is_some() {
        return Some((say("Emulator", "Émulateur"), hex(marelle::PEACH)));
    }
    match item.status {
        Some(RecompStatus::Soon) => return Some((say("Soon", "Bientôt"), quiet)),
        Some(RecompStatus::Archived) => return Some((say("Archived", "Archivé"), quiet)),
        Some(RecompStatus::Ended) => return Some((say("Ended", "Arrêté"), quiet)),
        Some(RecompStatus::Paused) => return Some((say("Paused", "En pause"), quiet)),
        _ => {}
    }
    is_recently_added(&item.added_at, chrono::Utc::now())
        .then(|| (say("New", "Nouveau"), hex(marelle::LILAC)))
}

/// The text on a [`badge`].
pub fn badge_ink(background: Rgba) -> Rgba {
    if background == hex(marelle::SINK) {
        hex(marelle::INK)
    } else {
        hex(marelle::ON_ACCENT)
    }
}

/// Of a port that installs its authors' launcher (`CatalogItem::own_launcher`).
pub fn own_launcher() -> &'static str {
    say(
        "Marelle installs its launcher. On its first start it asks for your copy of the game, then builds the game on this PC. It also keeps the game up to date.",
        "Marelle installe son lanceur. Au premier démarrage, il demande votre copie du jeu, puis construit le jeu sur ce PC. Il s'occupe aussi des mises à jour.",
    )
}

/// The game is behind, and its launcher has to update it.
pub fn launcher_update(built: &str, latest: &str) -> String {
    let built = built.trim_start_matches('v');
    if french() {
        format!(
            "Version {built} installée, {latest} disponible : lancez le jeu, puis appuyez sur Mettre à jour dans son lanceur."
        )
    } else {
        format!(
            "Version {built} is installed, {latest} is out: start the game, then press Update in its launcher."
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_in_bytes() {
        assert_eq!(size_bytes("43 MB"), Some(43 * 1024 * 1024));
        assert_eq!(size_bytes("544 KB"), Some(544 * 1024));
        assert_eq!(size_bytes("big"), None);
    }
}
