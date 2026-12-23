//! Dev-OS fork: how Marelle shows an emulator, in the window and in Big
//! Picture: a coloured banner with its console, its name, what it plays and
//! whether it is ready.

use gpui::{
    AnyElement, FontWeight, IntoElement, ObjectFit, ParentElement, Rgba, SharedString, Styled,
    StyledImage, div, img, linear_color_stop, linear_gradient, px,
};

use crate::marelle::{self, say};
use crate::theme::hex;

const READY: u32 = 0x8fe0b0;

/// Where an emulator stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ready,
    /// Set up, with no ROM folder yet.
    NoRoms,
    /// "bios", "firmware" or "cores" is missing.
    Missing(&'static str),
    /// The program is no longer where it was.
    Lost,
    NotInstalled,
}

impl Status {
    pub fn words(self) -> &'static str {
        match self {
            Status::Ready => say("Ready", "Prêt"),
            Status::NoRoms => say("Add a ROM folder", "Dossier de ROM à ajouter"),
            Status::Missing("firmware") => say("Firmware missing", "Micrologiciel manquant"),
            Status::Missing("cores") => say("Cores missing", "Cœurs manquants"),
            Status::Missing(_) => say("BIOS missing", "BIOS manquant"),
            Status::Lost => say("Program not found", "Programme introuvable"),
            Status::NotInstalled => say("To set up", "À configurer"),
        }
    }

    /// What its button says.
    pub fn action(self) -> &'static str {
        match self {
            Status::Ready => say("Configure", "Configurer"),
            Status::NotInstalled => say("Set up", "Commencer"),
            _ => say("Fix", "Corriger"),
        }
    }

    pub fn color(self) -> Rgba {
        match self {
            Status::Ready => hex(READY),
            Status::NotInstalled => hex(marelle::MUTE),
            _ => hex(marelle::PEACH),
        }
    }
}

/// The emulator's name and the console's, short.
pub fn names(system: &str) -> (&'static str, &'static str) {
    match system {
        "ps1" => ("DuckStation", "PlayStation"),
        "ps2" => ("PCSX2", "PlayStation 2"),
        "ps3" => ("RPCS3", "PlayStation 3"),
        "ps4" => ("shadPS4", "PlayStation 4"),
        "psp" => ("PPSSPP", "PSP"),
        "dolphin" => ("Dolphin", say("GameCube and Wii", "GameCube et Wii")),
        _ => (
            "RetroArch",
            say("NES, SNES, N64, GB, GBA", "NES, SNES, N64, GB, GBA"),
        ),
    }
}

/// "PlayStation, 24 games".
pub fn line(system: &str, games: usize) -> String {
    let console = names(system).1;
    match games {
        0 => console.to_string(),
        1 => format!("{console}, 1 {}", say("game", "jeu")),
        n => format!("{console}, {n} {}", say("games", "jeux")),
    }
}

/// A banner's colours, from the left to the right.
fn colors(system: &str) -> (u32, u32) {
    match system {
        "ps1" => (0x7a2540, 0xe0574f),
        "ps2" => (0x274b8f, 0x5fb6d6),
        "ps3" => (0x44246f, 0xd75f9b),
        "ps4" => (0x3a2f9c, 0x7f63ee),
        "psp" => (0x1c1650, 0x5b45b8),
        "dolphin" => (0x1f7f92, 0x86d8d0),
        _ => (0x2c6b4a, 0xa9d8a0),
    }
}

/// An emulator among covers: its colours, its console in the middle.
pub fn cover(system: &str, width: f32, height: f32, radius: f32) -> gpui::Div {
    let (from, to) = colors(system);
    let picture = |name: &str, w: f32| {
        img(SharedString::from(format!("images/emulation/{name}.png")))
            .w(px(w))
            .h(px(w * 0.8))
            .object_fit(ObjectFit::Contain)
            .into_any_element()
    };
    let consoles: Vec<AnyElement> = match system {
        "dolphin" => vec![
            picture("gamecube", width * 0.6),
            picture("wii", width * 0.5),
        ],
        "ps1" | "ps2" | "ps3" | "ps4" | "psp" => vec![picture(system, width * 0.84)],
        _ => vec![picture("retroarch", width * 0.84)],
    };
    div()
        .w(px(width))
        .h(px(height))
        .flex_none()
        .overflow_hidden()
        .rounded(px(radius))
        .bg(linear_gradient(
            160.,
            linear_color_stop(hex(from), 0.),
            linear_color_stop(hex(to), 1.),
        ))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .children(consoles)
}

/// The coloured banner, its console at the right; `radius` rounds its top.
pub fn banner(system: &str, height: f32, radius: f32) -> gpui::Div {
    let (from, to) = colors(system);
    let picture = |path: &'static str, w: f32, h: f32| {
        img(path)
            .w(px(w))
            .h(px(h))
            .object_fit(ObjectFit::Contain)
            .into_any_element()
    };
    let h = height * 0.78;
    let consoles: Vec<AnyElement> = match system {
        "dolphin" => vec![
            picture("images/emulation/gamecube.png", h * 1.25, h * 0.88),
            picture("images/emulation/wii.png", h * 0.88, h * 0.88),
        ],
        "ps1" => vec![picture("images/emulation/ps1.png", h * 1.53, h)],
        "ps2" => vec![picture("images/emulation/ps2.png", h * 1.52, h)],
        "ps3" => vec![picture("images/emulation/ps3.png", h * 1.52, h)],
        "ps4" => vec![picture("images/emulation/ps4.png", h * 1.7, h * 0.93)],
        "psp" => vec![picture("images/emulation/psp.png", h * 1.5, h)],
        _ => vec![picture("images/emulation/retroarch.png", h * 1.4, h)],
    };
    div()
        .relative()
        .w_full()
        .h(px(height))
        .flex_none()
        .overflow_hidden()
        .rounded_t(px(radius))
        .bg(linear_gradient(
            100.,
            linear_color_stop(hex(from), 0.),
            linear_color_stop(hex(to), 1.),
        ))
        .flex()
        .items_center()
        .justify_end()
        .gap(px(4.))
        .pr(px(height * 0.14))
        .children(consoles)
}

/// The status: a small dome and its words.
pub fn status(status: Status, size: f32) -> gpui::Div {
    let color = status.color();
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .min_w_0()
        .child(marelle::dome(
            div()
                .flex_none()
                .w(px(size * 0.72))
                .h(px(size * 0.8))
                .bg(color),
            size * 0.72,
            2.,
        ))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(size))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .child(status.words()),
        )
}

/// The name over its line.
pub fn heading(system: &str, games: usize, size: f32) -> gpui::Div {
    let line: SharedString = line(system, games).into();
    div()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(marelle::title(names(system).0, size))
        .child(
            div()
                .truncate()
                .text_size(px(size * 0.68))
                .text_color(hex(marelle::MUTE))
                .child(line),
        )
}

/// What the emulator still needs, read on a worker: "bios", "firmware".
pub fn missing(config: &hydra_emulators::config::EmulatorConfig) -> Option<&'static str> {
    use hydra_emulators::bios;
    let exe = config.executable()?;
    match config.system.as_str() {
        "ps3" => (!bios::is_ps3_firmware_installed(Some(exe))).then_some("firmware"),
        "ps1" | "ps2" => {
            bios::installed_bios_dir(&config.system, Some(exe), config.bios_path.as_deref())
                .is_none()
                .then_some("bios")
        }
        _ => None,
    }
}
