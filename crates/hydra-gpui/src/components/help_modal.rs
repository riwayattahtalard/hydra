//! Dev-OS fork: Marelle's own help guides, in a modal of the app. They stand
//! in for the articles of Hydra's help center (`services::help`).

use std::time::Instant;

use gpui::{
    App, AppContext, Context, Entity, FocusHandle, FontWeight, Global, KeyDownEvent, Render,
    Window, div, prelude::*, px,
};

use super::modal::{ModalAnim, ModalSpec, modal_frame_sized};
use crate::marelle::french;
use crate::theme::{self, hex};

const WIDTH: f32 = 560.;

pub struct Guide {
    pub title: &'static str,
    pub intro: &'static str,
    pub steps: &'static [&'static str],
    /// What to know besides the steps; may be empty.
    pub note: &'static str,
}

/// A guide in French or in English.
pub fn guide(key: &str, french: bool) -> Option<Guide> {
    let (en, fr) = both(key)?;
    Some(if french { fr } else { en })
}

fn both(key: &str) -> Option<(Guide, Guide)> {
    Some(match key {
        "cannot-write-directory" => (
            Guide {
                title: "Marelle can't write in this folder",
                intro: "Windows or the drive refuses new files there, so a download would fail.",
                steps: &[
                    "Pick a folder of your own, such as Downloads or a Games folder at the root of a drive. Avoid Program Files and the Windows folder.",
                    "On a USB drive or SD card, check that the write-protect switch is off and that the drive isn't full.",
                    "If your antivirus protects folders, allow Marelle in it. In Windows Security: Virus & threat protection > Manage ransomware protection > Allow an app.",
                    "Still refused? Right-click the folder > Properties > Security, and check that your account may write.",
                ],
                note: "The default download folder is in Settings > Downloads.",
            },
            Guide {
                title: "Marelle ne peut pas écrire dans ce dossier",
                intro: "Windows ou le disque y refuse les nouveaux fichiers : un téléchargement échouerait.",
                steps: &[
                    "Choisissez un dossier à vous, comme Téléchargements ou un dossier Jeux à la racine d'un disque. Évitez Program Files et le dossier Windows.",
                    "Sur une clé USB ou une carte SD, vérifiez que le verrou d'écriture est désactivé et qu'il reste de la place.",
                    "Si votre antivirus protège des dossiers, autorisez-y Marelle. Dans Sécurité Windows : Protection contre les virus et menaces > Gérer la protection contre les ransomware > Autoriser une application.",
                    "Toujours refusé ? Clic droit sur le dossier > Propriétés > Sécurité, et vérifiez que votre compte a le droit d'écrire.",
                ],
                note: "Le dossier de téléchargement par défaut se choisit dans Réglages > Téléchargements.",
            },
        ),
        "seeding" | "peers-and-seeds" => (
            Guide {
                title: "Seeds, peers and sharing",
                intro: "A torrent is downloaded in pieces from other people, not from a server.",
                steps: &[
                    "Seeds have the whole file and share it. The more there are, the faster the download.",
                    "Peers are downloading too, and share the pieces they already have.",
                    "With 0 seeds, the download waits for somebody to come back. Another download option may have more.",
                    "Once your download is done, you can share it in turn, or stop from the Downloads page.",
                ],
                note: "Sharing uses your upload speed. It can be turned off in Settings > Downloads.",
            },
            Guide {
                title: "Seeds, pairs et partage",
                intro: "Un torrent se télécharge par morceaux chez d'autres personnes, pas sur un serveur.",
                steps: &[
                    "Les seeds ont le fichier entier et le partagent. Plus il y en a, plus c'est rapide.",
                    "Les pairs téléchargent aussi, et partagent les morceaux qu'ils ont déjà.",
                    "Avec 0 seed, le téléchargement attend que quelqu'un revienne. Une autre option de téléchargement en a peut-être plus.",
                    "Une fois votre téléchargement fini, vous pouvez le partager à votre tour, ou arrêter depuis la page Téléchargements.",
                ],
                note: "Le partage utilise votre débit d'envoi. Il se désactive dans Réglages > Téléchargements.",
            },
        ),
        "downloading-metadata" => (
            Guide {
                title: "“Downloading metadata”",
                intro: "Before a torrent starts, Marelle asks other people for its list of files. It can only start once somebody answers.",
                steps: &[
                    "Wait a few minutes: with few seeds, the first answer takes time.",
                    "Pause the download, then resume it.",
                    "Check that a VPN, a firewall or your network (school, work) doesn't block torrents.",
                    "If nothing moves, choose another download option for this game.",
                ],
                note: "",
            },
            Guide {
                title: "« Téléchargement des métadonnées »",
                intro: "Avant de commencer un torrent, Marelle demande la liste de ses fichiers à d'autres personnes. Il ne démarre que quand quelqu'un répond.",
                steps: &[
                    "Attendez quelques minutes : avec peu de seeds, la première réponse prend du temps.",
                    "Mettez le téléchargement en pause, puis reprenez-le.",
                    "Vérifiez qu'un VPN, un pare-feu ou votre réseau (école, travail) ne bloque pas les torrents.",
                    "Si rien ne bouge, choisissez une autre option de téléchargement pour ce jeu.",
                ],
                note: "",
            },
        ),
        "steam-achievements" => (
            Guide {
                title: "Steam achievements",
                intro: "Marelle reads the achievements a game writes on your computer, and shows them as they unlock.",
                steps: &[
                    "Turn on the search for Steam achievements in Settings.",
                    "Add the game to your library and set its executable, then start it from Marelle.",
                    "Play: an unlocked achievement shows on screen and on the game's page.",
                ],
                note: "Some games don't write their achievements anywhere: nothing shows for them.",
            },
            Guide {
                title: "Les succès Steam",
                intro: "Marelle lit les succès qu'un jeu écrit sur votre ordinateur, et les affiche quand ils se débloquent.",
                steps: &[
                    "Activez la recherche de succès Steam dans les Réglages.",
                    "Ajoutez le jeu à votre bibliothèque et indiquez son exécutable, puis lancez-le depuis Marelle.",
                    "Jouez : un succès débloqué s'affiche à l'écran et sur la page du jeu.",
                ],
                note: "Certains jeux n'écrivent leurs succès nulle part : rien ne s'affiche pour eux.",
            },
        ),
        "install-duckstation" => (
            Guide {
                title: "Install DuckStation (PlayStation)",
                intro: "DuckStation runs PlayStation 1 games. It needs a BIOS from your own console.",
                steps: &[
                    "Download DuckStation from the official page above, and extract it in its own folder.",
                    "Start it once, and follow its first steps.",
                    "Copy your BIOS file in the folder shown in Settings > BIOS.",
                    "Come back here: Marelle finds DuckStation, or you choose its .exe yourself.",
                    "Choose the folder of your games (.chd, .cue with .bin, .iso).",
                ],
                note: "Marelle can't provide the BIOS.",
            },
            Guide {
                title: "Installer DuckStation (PlayStation)",
                intro: "DuckStation fait tourner les jeux PlayStation 1. Il a besoin du BIOS de votre propre console.",
                steps: &[
                    "Téléchargez DuckStation depuis la page officielle ci-dessus, et extrayez-le dans un dossier à lui.",
                    "Lancez-le une fois, et suivez ses premières étapes.",
                    "Copiez votre fichier BIOS dans le dossier indiqué dans Paramètres > BIOS.",
                    "Revenez ici : Marelle trouve DuckStation, ou vous choisissez son .exe vous-même.",
                    "Choisissez le dossier de vos jeux (.chd, .cue avec .bin, .iso).",
                ],
                note: "Marelle ne peut pas fournir le BIOS.",
            },
        ),
        "install-pcsx2" => (
            Guide {
                title: "Install PCSX2 (PlayStation 2)",
                intro: "PCSX2 runs PlayStation 2 games. It needs a BIOS from your own console.",
                steps: &[
                    "Download PCSX2 from the official page above, and install or extract it.",
                    "Start it: its assistant asks for the language, then for the BIOS.",
                    "Copy your BIOS file in the folder it shows, refresh the list and select it.",
                    "Come back here: Marelle finds PCSX2, or you choose its .exe yourself.",
                    "Choose the folder of your games (.iso, .chd).",
                ],
                note: "Marelle can't provide the BIOS.",
            },
            Guide {
                title: "Installer PCSX2 (PlayStation 2)",
                intro: "PCSX2 fait tourner les jeux PlayStation 2. Il a besoin du BIOS de votre propre console.",
                steps: &[
                    "Téléchargez PCSX2 depuis la page officielle ci-dessus, et installez-le ou extrayez-le.",
                    "Lancez-le : son assistant demande la langue, puis le BIOS.",
                    "Copiez votre fichier BIOS dans le dossier affiché, actualisez la liste et sélectionnez-le.",
                    "Revenez ici : Marelle trouve PCSX2, ou vous choisissez son .exe vous-même.",
                    "Choisissez le dossier de vos jeux (.iso, .chd).",
                ],
                note: "Marelle ne peut pas fournir le BIOS.",
            },
        ),
        "install-rpcs3" => (
            Guide {
                title: "Install RPCS3 (PlayStation 3)",
                intro: "RPCS3 runs PlayStation 3 games. It needs Sony's official firmware, which is free.",
                steps: &[
                    "Download RPCS3 from the official page above, and extract it in its own folder.",
                    "Download PS3UPDAT.PUP from playstation.com.",
                    "In RPCS3: File > Install Firmware, then choose PS3UPDAT.PUP. It takes a few minutes.",
                    "Come back here: Marelle finds RPCS3, or you choose its .exe yourself.",
                    "Choose the folder of your games.",
                ],
                note: "The first start of a game is slow: RPCS3 prepares it for your computer.",
            },
            Guide {
                title: "Installer RPCS3 (PlayStation 3)",
                intro: "RPCS3 fait tourner les jeux PlayStation 3. Il a besoin du firmware officiel de Sony, qui est gratuit.",
                steps: &[
                    "Téléchargez RPCS3 depuis la page officielle ci-dessus, et extrayez-le dans un dossier à lui.",
                    "Téléchargez PS3UPDAT.PUP depuis playstation.com.",
                    "Dans RPCS3 : Fichier > Installer le firmware, puis choisissez PS3UPDAT.PUP. Cela prend quelques minutes.",
                    "Revenez ici : Marelle trouve RPCS3, ou vous choisissez son .exe vous-même.",
                    "Choisissez le dossier de vos jeux.",
                ],
                note: "Le premier lancement d'un jeu est lent : RPCS3 le prépare pour votre ordinateur.",
            },
        ),
        "install-retroarch" => (
            Guide {
                title: "Install RetroArch (NES, SNES, N64, Game Boy)",
                intro: "RetroArch runs several consoles, each with its own core. No BIOS is needed for these.",
                steps: &[
                    "Download RetroArch from the official page above, and install it.",
                    "Come back here: Marelle finds RetroArch, or you choose its .exe yourself.",
                    "Download the cores when Marelle offers it.",
                    "Choose the folder of your games.",
                ],
                note: "",
            },
            Guide {
                title: "Installer RetroArch (NES, SNES, N64, Game Boy)",
                intro: "RetroArch fait tourner plusieurs consoles, chacune avec son cœur. Aucun BIOS n'est nécessaire pour celles-ci.",
                steps: &[
                    "Téléchargez RetroArch depuis la page officielle ci-dessus, et installez-le.",
                    "Revenez ici : Marelle trouve RetroArch, ou vous choisissez son .exe vous-même.",
                    "Téléchargez les cœurs quand Marelle le propose.",
                    "Choisissez le dossier de vos jeux.",
                ],
                note: "",
            },
        ),
        "install-ppsspp" => (
            Guide {
                title: "Install PPSSPP (PSP)",
                intro: "PPSSPP runs PSP games. It needs neither a BIOS nor a firmware.",
                steps: &[
                    "Download PPSSPP from the official page above, and install or extract it.",
                    "Come back here: Marelle finds PPSSPP, or you choose its .exe yourself.",
                    "Choose the folder of your games (.iso, .cso).",
                ],
                note: "",
            },
            Guide {
                title: "Installer PPSSPP (PSP)",
                intro: "PPSSPP fait tourner les jeux PSP. Il n'a besoin ni de BIOS ni de firmware.",
                steps: &[
                    "Téléchargez PPSSPP depuis la page officielle ci-dessus, et installez-le ou extrayez-le.",
                    "Revenez ici : Marelle trouve PPSSPP, ou vous choisissez son .exe vous-même.",
                    "Choisissez le dossier de vos jeux (.iso, .cso).",
                ],
                note: "",
            },
        ),
        "install-dolphin" => (
            Guide {
                title: "Install Dolphin (GameCube, Wii)",
                intro: "Dolphin runs GameCube and Wii games. It needs neither a BIOS nor a firmware.",
                steps: &[
                    "Download Dolphin from the official page above, and extract it in its own folder.",
                    "Start it once, then close it: it creates its folders.",
                    "Come back here: Marelle finds Dolphin, or you choose its .exe yourself.",
                    "Choose the folder of your games (.rvz, .iso, .wbfs).",
                ],
                note: "Controllers are set in Dolphin, with the Controllers button.",
            },
            Guide {
                title: "Installer Dolphin (GameCube, Wii)",
                intro: "Dolphin fait tourner les jeux GameCube et Wii. Il n'a besoin ni de BIOS ni de firmware.",
                steps: &[
                    "Téléchargez Dolphin depuis la page officielle ci-dessus, et extrayez-le dans un dossier à lui.",
                    "Lancez-le une fois, puis fermez-le : il crée ses dossiers.",
                    "Revenez ici : Marelle trouve Dolphin, ou vous choisissez son .exe vous-même.",
                    "Choisissez le dossier de vos jeux (.rvz, .iso, .wbfs).",
                ],
                note: "Les manettes se règlent dans Dolphin, avec le bouton Manettes.",
            },
        ),
        "install-shadps4" => (
            Guide {
                title: "Install shadPS4 (PlayStation 4)",
                intro: "shadPS4 runs some PlayStation 4 games. It is young: many games don't work yet.",
                steps: &[
                    "Download shadPS4 from the official page above, and extract it in its own folder.",
                    "Come back here: Marelle finds shadPS4, or you choose its .exe yourself.",
                    "Choose the folder of your games. Each game has its own folder, with an eboot.bin in it.",
                    "Optional: copy the firmware modules (.sprx files) of your own PS4 in the modules folder Marelle shows.",
                ],
                note: "PKG files must be extracted first: they can't be started as they are.",
            },
            Guide {
                title: "Installer shadPS4 (PlayStation 4)",
                intro: "shadPS4 fait tourner certains jeux PlayStation 4. Il est jeune : beaucoup de jeux ne marchent pas encore.",
                steps: &[
                    "Téléchargez shadPS4 depuis la page officielle ci-dessus, et extrayez-le dans un dossier à lui.",
                    "Revenez ici : Marelle trouve shadPS4, ou vous choisissez son .exe vous-même.",
                    "Choisissez le dossier de vos jeux. Chaque jeu a son propre dossier, avec un eboot.bin dedans.",
                    "Facultatif : copiez les modules du firmware (fichiers .sprx) de votre propre PS4 dans le dossier des modules que Marelle affiche.",
                ],
                note: "Les fichiers PKG doivent d'abord être extraits : ils ne se lancent pas tels quels.",
            },
        ),
        "wii-saves" => (
            Guide {
                title: "Wii saves in Dolphin",
                intro: "Dolphin keeps Wii saves in its own virtual console. A save comes back through a data.bin file.",
                steps: &[
                    "Start the game once in Dolphin, then close it: Dolphin creates its save.",
                    "In Marelle, download the save: you get a data.bin file.",
                    "In Dolphin: Tools > Import Wii Save, then choose data.bin.",
                    "If Dolphin asks to replace the current save, accept only if the one you import is the right one.",
                ],
                note: "GameCube saves are memory cards: Marelle puts them back by itself.",
            },
            Guide {
                title: "Les sauvegardes Wii dans Dolphin",
                intro: "Dolphin garde les sauvegardes Wii dans sa propre console virtuelle. Une sauvegarde y revient par un fichier data.bin.",
                steps: &[
                    "Lancez le jeu une fois dans Dolphin, puis fermez-le : Dolphin crée sa sauvegarde.",
                    "Dans Marelle, téléchargez la sauvegarde : vous obtenez un fichier data.bin.",
                    "Dans Dolphin : Outils > Importer une sauvegarde Wii, puis choisissez data.bin.",
                    "Si Dolphin demande de remplacer la sauvegarde actuelle, n'acceptez que si celle que vous importez est la bonne.",
                ],
                note: "Les sauvegardes GameCube sont des cartes mémoire : Marelle les remet en place toute seule.",
            },
        ),
        "retroachievements-emulators" => (
            Guide {
                title: "RetroAchievements in your emulators",
                intro: "The emulator unlocks the achievements, so it needs your account too.",
                steps: &[
                    "DuckStation, PCSX2: Settings > Achievements > Enable, then sign in.",
                    "RetroArch: Settings > Achievements > turn them on, then type your name and password.",
                    "PPSSPP: Settings > Tools > RetroAchievements, then sign in.",
                    "Dolphin: Tools > Achievements, then sign in.",
                    "Start a game: a message with its number of achievements shows when it is recognised.",
                ],
                note: "RPCS3 and shadPS4 don't have RetroAchievements: their games have trophies.",
            },
            Guide {
                title: "RetroAchievements dans vos émulateurs",
                intro: "C'est l'émulateur qui débloque les succès : il a donc aussi besoin de votre compte.",
                steps: &[
                    "DuckStation, PCSX2 : Paramètres > Succès > Activer, puis connectez-vous.",
                    "RetroArch : Réglages > Succès > activez-les, puis tapez votre nom et votre mot de passe.",
                    "PPSSPP : Paramètres > Outils > RetroAchievements, puis connectez-vous.",
                    "Dolphin : Outils > Succès, puis connectez-vous.",
                    "Lancez un jeu : un message avec son nombre de succès s'affiche quand il est reconnu.",
                ],
                note: "RPCS3 et shadPS4 n'ont pas RetroAchievements : leurs jeux ont des trophées.",
            },
        ),
        _ => return None,
    })
}

pub struct HelpModal {
    current: Option<(Guide, ModalAnim)>,
    focus: FocusHandle,
    opener: super::focus::Opener,
}

struct HelpGlobal(Entity<HelpModal>);

impl Global for HelpGlobal {}

pub fn install(cx: &mut App) {
    let entity = cx.new(|cx| HelpModal {
        current: None,
        focus: cx.focus_handle(),
        opener: Default::default(),
    });
    cx.set_global(HelpGlobal(entity));
}

pub fn entity(cx: &App) -> Option<Entity<HelpModal>> {
    cx.try_global::<HelpGlobal>().map(|g| g.0.clone())
}

/// Shows a guide; false for an unknown key.
pub fn open(key: &str, cx: &mut App) -> bool {
    let (Some(guide), Some(entity)) = (guide(key, french()), entity(cx)) else {
        return false;
    };
    entity.update(cx, |modal, cx| {
        modal.current = Some((guide, ModalAnim::opening()));
        cx.notify();
    });
    true
}

impl HelpModal {
    fn close(&mut self, cx: &mut Context<Self>) {
        if let Some((_, anim)) = self.current.as_mut() {
            anim.close();
        }
        cx.notify();
    }
}

fn step(number: usize, text: &'static str) -> impl IntoElement {
    div()
        .flex()
        .gap(px(12.))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(26.))
                .rounded_t(px(13.))
                .rounded_b(px(6.))
                .bg(hex(crate::marelle::CITRON))
                .text_color(hex(crate::marelle::ON_ACCENT))
                .text_size(px(14.))
                .font_weight(FontWeight::BOLD)
                .child(number.to_string()),
        )
        .child(div().flex_1().min_w_0().pt(px(2.)).child(text))
}

impl Render for HelpModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        if self
            .current
            .as_ref()
            .is_some_and(|(_, anim)| anim.done(now))
        {
            self.current = None;
        }
        let Some((guide, anim)) = self.current.as_ref() else {
            let own = self.focus.clone();
            self.opener.give_back(&[&own], window, cx);
            return div().into_any_element();
        };
        if anim.running(now) {
            window.request_animation_frame();
        }
        if !self.focus.is_focused(window) && !anim.closing {
            self.opener.take(&self.focus, window, cx);
            window.focus(&self.focus, cx);
        }
        let weak = cx.entity().downgrade();
        let body = div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .text_size(px(15.))
            .line_height(px(22.))
            .text_color(hex(crate::marelle::INK))
            .child(div().text_color(hex(theme::BODY)).child(guide.intro))
            .children(
                guide
                    .steps
                    .iter()
                    .enumerate()
                    .map(|(index, text)| step(index + 1, text)),
            )
            .when(!guide.note.is_empty(), |d| {
                d.child(div().text_color(hex(theme::BODY)).child(guide.note))
            })
            .into_any_element();
        let spec = ModalSpec {
            title: guide.title.into(),
            description: None,
            large: false,
            no_padding: false,
            count: None,
        };
        let frame = modal_frame_sized(
            "help-guide",
            spec,
            Some(WIDTH),
            anim,
            now,
            body,
            move |_: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |modal, cx| modal.close(cx));
            },
        );
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|modal: &mut HelpModal, ev: &KeyDownEvent, _, cx| {
                    if ev.keystroke.key == "escape" {
                        modal.close(cx);
                        cx.stop_propagation();
                    }
                }),
            )
            .child(frame)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::guide;

    #[test]
    fn every_guide_the_app_links_to_exists() {
        for key in [
            "cannot-write-directory",
            "seeding",
            "peers-and-seeds",
            "steam-achievements",
            "install-duckstation",
            "install-pcsx2",
            "install-rpcs3",
            "install-retroarch",
            "install-ppsspp",
            "install-dolphin",
            "install-shadps4",
            "wii-saves",
            "retroachievements-emulators",
            "downloading-metadata",
        ] {
            for french in [true, false] {
                let guide = guide(key, french).unwrap_or_else(|| panic!("no guide for {key}"));
                assert!(!guide.steps.is_empty(), "{key}");
            }
        }
        assert!(guide("nothing", true).is_none());
    }
}
