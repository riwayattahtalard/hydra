//! Dev-OS fork: Marelle's look. Plum grounds, a citron accent, peach for
//! emulation and lilac for recomps; Gabarito for titles and Onest for the
//! rest. The upstream code keeps its own greys and teals: [`map`] turns them
//! into this palette as `theme::hex` and `theme::rgba8` read them, so the
//! pages follow without a change in each of them.

use gpui::prelude::*;
use gpui::{Div, FontWeight, ParentElement, Rgba, SharedString, Styled, div, px, svg};

use hydra_core::library::{LibraryGame, Presentation};

use crate::theme::hex;

/// The app's name.
pub const NAME: &str = hydra_i18n::brand::NAME;

pub const GROUND: u32 = 0x1b1120;
/// Under the ground: the rail, the hint bar.
pub const SINK: u32 = 0x140c18;
pub const PANEL: u32 = 0x281a2e;
pub const RAISED: u32 = 0x37263f;
pub const RAISED_HOVER: u32 = 0x443050;
pub const INK: u32 = 0xf9f3fb;
pub const MUTE: u32 = 0xbfafc7;
pub const CITRON: u32 = 0xe8f15b;
pub const CITRON_LIGHT: u32 = 0xf1f78c;
/// Text on citron, peach or lilac.
pub const ON_ACCENT: u32 = 0x1b1120;
/// Emulation.
pub const PEACH: u32 = 0xffa27c;
/// Recomps.
pub const LILAC: u32 = 0xc9aaff;
pub const CORAL: u32 = 0xf0566a;

/// The titles' font (static instances of the OFL variable font).
pub const TITLE_FONT: &str = "Gabarito";

/// Upstream's grey ramp, and where each step lands in plum.
const RAMP: &[(u8, u32)] = &[
    (0x00, 0x000000),
    (0x0d, 0x140c18),
    (0x12, 0x1b1120),
    (0x1c, 0x281a2e),
    (0x2a, 0x37263f),
    (0x44, 0x533d5c),
    (0x75, 0x8f7b99),
    (0xa8, 0xbfafc7),
    (0xda, 0xeadff0),
    (0xf0, 0xf9f3fb),
    (0xff, 0xffffff),
];

fn channels(rgb: u32) -> [u8; 3] {
    [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8]
}

fn on_ramp(level: u8) -> [u8; 3] {
    let above = RAMP
        .iter()
        .position(|(at, _)| *at >= level)
        .unwrap_or(RAMP.len() - 1);
    let (high, high_rgb) = RAMP[above];
    let (low, low_rgb) = RAMP[above.saturating_sub(1)];
    if high == low || level == high {
        return channels(high_rgb);
    }
    let t = f32::from(level - low) / f32::from(high - low);
    let (a, b) = (channels(low_rgb), channels(high_rgb));
    std::array::from_fn(|i| {
        (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8
    })
}

/// An upstream color in Marelle's palette; colors with a meaning of their
/// own (medals, warnings, platform marks) stay as they are.
pub fn map([r, g, b]: [u8; 3]) -> [u8; 3] {
    let rgb = u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b);
    match rgb {
        // Hydra's and RecompLauncher's teals
        0x16b195 | 0x14b8a6 | 0x2dd4bf | 0x0cf1ca | 0x30edc5 => return channels(CITRON),
        0x38bdf8 => return channels(CITRON_LIGHT),
        // its red, lighter on plum
        0xe11d48 => return channels(CORAL),
        // its blue (selections, the recomp marks)
        0x3e62c0 => return [0x7d, 0x5b, 0xb0],
        // the cyan to violet of the levels, streaks and leaderboards: lilac,
        // peach, citron
        0x22c7ee | 0x3ad1ff | 0x16b2d6 | 0x3dd6e9 | 0x7cc4ff | 0x7af7e2 | 0x72aefc | 0x7aa2ff => {
            return channels(LILAC);
        }
        0x6a8cff | 0x7a7cff => return channels(PEACH),
        0xb05cff => return channels(CITRON),
        // Hydra Cloud's teal to blue, under white text
        0x14b9bb | 0x16cfd1 | 0x0bd8b5 | 0x0ac1a2 | 0x0d8f8f | 0x0f7c68 | 0x0f7b67 => {
            return [0x7d, 0x5b, 0xb0];
        }
        0x0a86d9 | 0x0b96f3 | 0x1ab7d3 | 0x17a3bc | 0x0f5ea8 | 0x2b4587 | 0x2b4486 => {
            return [0x5c, 0x3f, 0x8a];
        }
        _ => {}
    }
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    // RecompLauncher's navies
    if b > g && g >= r && max < 0x40 && (10..=34).contains(&(max - min)) {
        return on_ramp(g);
    }
    // the palette's own plums have less green than red: left alone
    let cool = u16::from(g) + 2 >= u16::from(r);
    if cool && max - min <= 14 {
        return on_ramp(max);
    }
    [r, g, b]
}

/// [`map`] on a packed color.
pub fn map_rgb(rgb: u32) -> u32 {
    let [r, g, b] = map(channels(rgb));
    u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
}

/// The titles' family: a custom theme's own font wins.
pub fn title_font() -> SharedString {
    crate::theme::custom_font().unwrap_or_else(|| TITLE_FONT.into())
}

/// A title: Gabarito, bold, close lines.
pub fn title(text: impl Into<SharedString>, size: f32) -> Div {
    div()
        .font_family(title_font())
        .font_weight(FontWeight::BOLD)
        .text_size(px(size))
        .line_height(gpui::relative(1.12))
        .text_color(hex(INK))
        .child(text.into())
}

/// The mark: a hopscotch court, one cell, two cells, one cell, then the sky.
pub fn mark(height: f32, color: Rgba) -> impl gpui::IntoElement {
    svg()
        .path(crate::assets::icon("marelle-logo"))
        .flex_none()
        .w(px(height * 0.6))
        .h(px(height))
        .text_color(color)
}

/// The hopscotch dome: a half circle over small corners.
pub fn dome<E: Styled>(el: E, width: f32, corner: f32) -> E {
    el.rounded_t(px(width / 2.)).rounded_b(px(corner))
}

/// What a game is, by its color: PC citron, emulation peach, recomps lilac.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Pc,
    Emulation,
    Recomp,
}

impl Kind {
    pub fn of(shop: &str, object_id: &str) -> Self {
        // The ports share the classics' shop: their id is asked first
        if object_id.starts_with("ext_") {
            Kind::Recomp
        } else if shop == "launchbox" {
            Kind::Emulation
        } else {
            Kind::Pc
        }
    }

    pub fn color(self) -> Rgba {
        hex(match self {
            Kind::Pc => CITRON,
            Kind::Emulation => PEACH,
            Kind::Recomp => LILAC,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Pc => "PC",
            Kind::Emulation if french() => "Émulation",
            Kind::Emulation => "Emulation",
            Kind::Recomp => "Recomp",
        }
    }
}

/// The fork's own strings, in French or in English.
pub fn french() -> bool {
    crate::app::i18n().language().starts_with("fr")
}

pub fn say(en: &'static str, fr: &'static str) -> &'static str {
    if french() { fr } else { en }
}

/// The text to go on a sentence with: its first letter small.
pub fn decapital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_lowercase().chain(chars).collect()
    })
}

/// When a library game was last played, unix ms.
pub fn last_played_ms(game: &LibraryGame) -> Option<i64> {
    match game.get("lastTimePlayed")? {
        serde_json::Value::String(at) => chrono::DateTime::parse_from_rfc3339(at)
            .ok()
            .map(|at| at.timestamp_millis()),
        serde_json::Value::Number(at) => at.as_i64(),
        _ => None,
    }
}

/// The last games played, newest first (one row per game, whatever the
/// stores it came from; never the hidden ones).
pub fn recent_games(library: &[LibraryGame], count: usize) -> Vec<Presentation> {
    let visible: Vec<LibraryGame> = library
        .iter()
        .filter(|g| !g.flag("isConcealed") && !g.flag("isDeleted"))
        .cloned()
        .collect();
    let mut games: Vec<(i64, Presentation)> =
        hydra_core::library::group_library_games(&visible, &[])
            .into_iter()
            .filter_map(|group| Some((last_played_ms(&group.game)?, group)))
            .collect();
    games.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    games.into_iter().take(count).map(|(_, g)| g).collect()
}

fn first_url(game: &LibraryGame, keys: &[&str]) -> Option<String> {
    keys.iter()
        .filter_map(|key| game.str(key))
        .find(|url| !url.trim().is_empty())
        .map(crate::data::resolve_source)
}

/// A game's 3:4 art: the user's, the catalogue's, then what is left.
pub fn portrait_url(game: &LibraryGame) -> Option<String> {
    first_url(game, &["customCoverImageUrl", "coverImageUrl"]).or_else(|| {
        first_url(
            game,
            &[
                "libraryImageUrl",
                "customHeroImageUrl",
                "libraryHeroImageUrl",
                "iconUrl",
            ],
        )
    })
}

/// A game's wide art.
pub fn wide_url(game: &LibraryGame) -> Option<String> {
    first_url(
        game,
        &[
            "customHeroImageUrl",
            "libraryHeroImageUrl",
            "libraryImageUrl",
        ],
    )
    .or_else(|| portrait_url(game))
}

pub fn steam_cover(shop: &str, object_id: &str) -> Option<String> {
    (shop == "steam").then(|| {
        format!(
            "https://shared.steamstatic.com/store_item_assets/steam/apps/{object_id}/library_600x900.jpg"
        )
    })
}

/// "35 min", "4,5 h", "42 h".
pub fn hours(ms: f64) -> String {
    let minutes = (ms / 60_000.).floor();
    if minutes < 60. {
        return format!("{minutes} min");
    }
    let hours = minutes / 60.;
    let text = if hours < 10. && (hours * 10.).round() % 10. != 0. {
        format!("{hours:.1}")
    } else {
        format!("{hours:.0}")
    };
    format!(
        "{} h",
        if french() {
            text.replace('.', ",")
        } else {
            text
        }
    )
}

/// "Today", "Yesterday", "3 days ago", or the date.
pub fn when_played(at_ms: i64) -> String {
    use chrono::{Local, TimeZone};
    let Some(at) = Local.timestamp_millis_opt(at_ms).single() else {
        return String::new();
    };
    match (Local::now().date_naive() - at.date_naive()).num_days() {
        ..=0 => say("Today", "Aujourd’hui").into(),
        1 => say("Yesterday", "Hier").into(),
        days @ 2..=30 if french() => format!("Il y a {days} jours"),
        days @ 2..=30 => format!("{days} days ago"),
        _ if french() => at.format("%d/%m/%Y").to_string(),
        _ => at.format("%Y-%m-%d").to_string(),
    }
}

/// A library game's kind: a port keeps the shop it was added with.
pub fn kind_of(game: &LibraryGame) -> Kind {
    if hydra_core::library::is_recompilation(game) {
        Kind::Recomp
    } else {
        Kind::of(game.shop(), game.object_id())
    }
}

/// What a library game runs on: "PC", "Recomp", "Nintendo 64".
pub fn runs_on(game: &LibraryGame) -> &str {
    match kind_of(game) {
        Kind::Emulation => game.str("platform").filter(|p| !p.is_empty()).map_or(
            Kind::Emulation.label(),
            crate::pages::catalogue::data::platform_label,
        ),
        kind => kind.label(),
    }
}

/// How many tiles of at least `min` fit in `width`, and their width.
pub fn tiles(width: f32, min: f32, gap: f32) -> (usize, f32) {
    let count = ((width + gap) / (min + gap)).floor().max(2.);
    (
        count as usize,
        ((width - gap * (count - 1.)) / count).floor(),
    )
}

/// A small label with square corners. `size` is its text size.
pub fn tag(text: impl Into<SharedString>, background: Rgba, ink: Rgba, size: f32) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .h(px((size * 2.).round()))
        .px(px((size * 0.75).round()))
        .rounded(px((size * 0.5).round()))
        .bg(background)
        .text_color(ink)
        .text_size(px(size))
        .line_height(gpui::relative(1.2))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .child(text.into())
}

/// A player's face in the dome; the person glyph without a picture.
pub fn face(image: Option<impl Into<gpui::ImageSource>>, size: f32) -> Div {
    let corner = (size * 0.16).clamp(6., 16.);
    dome(div(), size, corner)
        .relative()
        .size(px(size))
        .flex_none()
        .bg(hex(RAISED))
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match image {
            // GPUI clips square: the picture rounds itself
            Some(image) => d.child(crate::components::cover::cover_corners(
                image,
                gpui::Corners {
                    top_left: px(size / 2.),
                    top_right: px(size / 2.),
                    bottom_left: px(corner),
                    bottom_right: px(corner),
                },
            )),
            None => d.child(
                svg()
                    .path(crate::assets::icon(if size >= 36. {
                        "person-24"
                    } else {
                        "person"
                    }))
                    .size(px(size * 0.55))
                    .text_color(hex(MUTE)),
            ),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upstream_greys_become_plum() {
        assert_eq!(map_rgb(0x1c1c1c), PANEL);
        assert_eq!(map_rgb(0x0d0d0d), SINK);
        assert_eq!(map_rgb(0x0b1119), map_rgb(0x111111));
        assert_eq!(map_rgb(0x000000), 0x000000);
        assert_eq!(map_rgb(0xffffff), 0xffffff);
    }

    #[test]
    fn a_port_is_a_recomp_in_the_classics_shop() {
        assert!(Kind::of("launchbox", "ext_longshot") == Kind::Recomp);
        assert!(Kind::of("launchbox", "1234") == Kind::Emulation);
        assert!(Kind::of("steam", "400") == Kind::Pc);
    }

    #[test]
    fn the_palette_maps_to_itself() {
        for color in [
            GROUND,
            SINK,
            PANEL,
            RAISED,
            RAISED_HOVER,
            INK,
            MUTE,
            CITRON,
            CITRON_LIGHT,
            PEACH,
            LILAC,
            CORAL,
        ] {
            assert_eq!(map_rgb(color), color, "{color:06x}");
        }
    }

    #[test]
    fn colors_with_a_meaning_stay() {
        for color in [0xffc107, 0xcfb53b, 0x4ade80, 0xef4444] {
            assert_eq!(map_rgb(color), color);
        }
    }
}
