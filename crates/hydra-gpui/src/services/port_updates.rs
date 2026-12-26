//! Dev-OS fork: "Updates ready": the installed ports and emulators that are
//! behind their last release, and the queue that brings them up to date, one
//! at a time. Shown on the home page of both modes.
//!
//! `HYDRA_DEV_PORT_UPDATES=1` shows one of each state, to look at them.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

use gpui::{App, AppContext, Context, Entity, Global};
use hydra_emulators::recompilation::{self as recomp, Event};
use hydra_emulators::recompilation_setup::{self as setup, Need, Wanted};
use hydra_emulators::updates as emulators;

use crate::app;
use crate::components::toast;
use crate::marelle::say;
use crate::pages::{recomp_shelf, recompilation};
use crate::ui_thread;

/// How often the releases are looked at again while the app runs.
const EVERY: Duration = Duration::from_secs(3 * 60 * 60);

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// To be done with a press
    Ready,
    /// To be done on its own page: an installer, or the player's own folder
    Elsewhere,
    /// To be done in the port's own launcher, which a press starts
    Launcher,
    /// Its files are new, the game built from them isn't
    Build,
    /// The same, and the player's copy of the game is to be shown first
    Copy(Wanted),
    Waiting,
    /// 0..1, none while it can't be told
    Working(Option<f32>),
    /// The game being built, which can be stopped
    Building(Option<f32>),
    Failed(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    /// The catalog's slug, `emulator:<system>` for an emulator
    pub slug: String,
    pub object_id: String,
    pub name: String,
    pub icon: Option<String>,
    pub installed: Option<String>,
    pub latest: String,
    pub state: State,
    /// Its files are up to date: only the game is to be built again
    pub build: bool,
}

fn named(version: &str) -> bool {
    !version.is_empty() && version.len() <= 16
}

impl Update {
    fn system(&self) -> Option<&str> {
        self.slug.strip_prefix("emulator:")
    }

    /// The release's version, or words for a name that says nothing.
    pub fn newest(&self) -> String {
        if named(&self.latest) && self.latest != "latest" {
            self.latest.clone()
        } else {
            say("new version", "nouvelle version").into()
        }
    }

    pub fn is_emulator(&self) -> bool {
        self.system().is_some()
    }

    /// "1.2 → 1.3", or the new one alone.
    pub fn versions(&self) -> String {
        let latest = self.newest();
        match self.installed.as_deref().filter(|v| named(v)) {
            Some(installed) => format!("{installed} → {latest}"),
            None => latest,
        }
    }

    pub fn can_start(&self) -> bool {
        matches!(self.state, State::Ready | State::Build | State::Failed(_))
    }

    /// The line under its name.
    pub fn line(&self) -> String {
        match &self.state {
            State::Failed(reason) => (*reason).to_string(),
            State::Copy(_) => say("Game copy not found", "Copie introuvable").into(),
            State::Building(done) => {
                let text = say("Building", "Construction");
                match done {
                    Some(done) => format!("{text}, {:.0} %", done * 100.),
                    None => text.into(),
                }
            }
            State::Elsewhere if self.build => {
                say("See RecompLauncher", "Voir RecompLauncher").into()
            }
            _ => self.versions(),
        }
    }

    /// Its page in the main window.
    pub fn path(&self) -> String {
        match self.system() {
            Some(system) => format!("/emulators?system={system}"),
            None => format!("/recompilation/{}/{}", self.object_id, self.slug),
        }
    }
}

#[derive(Default)]
pub struct Updates {
    pub items: Vec<Update>,
    queue: VecDeque<String>,
    working: Option<String>,
    /// Done in this run: the catalog may name the version differently
    done: HashSet<String>,
    checking: bool,
}

struct UpdatesGlobal(Entity<Updates>);

impl Global for UpdatesGlobal {}

pub fn entity(cx: &App) -> Option<Entity<Updates>> {
    cx.try_global::<UpdatesGlobal>().map(|g| g.0.clone())
}

pub fn install(cx: &mut App) {
    let entity = cx.new(|_| Updates::default());
    cx.set_global(UpdatesGlobal(entity.clone()));
    if std::env::var_os("HYDRA_DEV_PORT_UPDATES").is_some() {
        entity.update(cx, |updates, _| updates.items = dev_items());
        return;
    }
    std::thread::Builder::new()
        .name("port-updates".into())
        .spawn(|| {
            // after what the first screen needs
            std::thread::sleep(Duration::from_secs(8));
            loop {
                ui_thread::invoke(refresh);
                std::thread::sleep(EVERY);
            }
        })
        .ok();
}

fn dev_items() -> Vec<Update> {
    let item = |slug: &str, name: &str, installed: Option<&str>, latest: &str, state| Update {
        slug: slug.into(),
        object_id: "ext_dev".into(),
        name: name.into(),
        icon: None,
        installed: installed.map(str::to_string),
        latest: latest.into(),
        state,
        build: false,
    };
    let built = |item: Update| Update {
        build: true,
        ..item
    };
    let working = State::Working(Some(0.42));
    let failed = State::Failed(reason_text("running".into()));
    vec![
        built(item(
            "e",
            "MKW Recomp",
            Some("0.1.26"),
            "0.1.27",
            State::Build,
        )),
        built(item(
            "f",
            "Skate 3",
            Some("1.0"),
            "1.1",
            State::Building(Some(0.42)),
        )),
        built(item(
            "g",
            "Halo 3",
            Some("1.0"),
            "1.1",
            State::Copy(Wanted {
                id: "game".into(),
                label: "Halo 3 (.iso)".into(),
                folder: false,
                extensions: vec!["iso".into()],
            }),
        )),
        item(
            "a",
            "Ship of Harkinian",
            Some("9.0.2"),
            "9.1.0",
            State::Ready,
        ),
        item("b", "Zelda 64: Recompiled", Some("1.2.0"), "1.2.1", working),
        item("emulator:dolphin", "Dolphin", None, "2609", failed),
        item(
            "emulator:ps2",
            "PCSX2",
            Some("2.2.0"),
            "v2.4.0",
            State::Elsewhere,
        ),
        item(
            "c",
            "Sonic Unleashed",
            Some("1.0.3"),
            "1.1.0",
            State::Waiting,
        ),
        item("d", "Longshot", Some("4.2.0"), "4.3.1", State::Launcher),
    ]
}

/// What is behind, from the catalog on disk (refreshed first when stale).
/// Worker thread.
fn find() -> Vec<Update> {
    if let Some(Err(error)) = recomp_shelf::refresh(false) {
        log::warn!("port updates: {error}");
    }
    let Some((catalog, _)) = recomp_shelf::local() else {
        return Vec::new();
    };
    let db = app::db();
    let downloads = recompilation::downloads_path();
    let installed = recomp_shelf::installed();
    let (releases, _) = hydra_recomp::emulators::load_disk(&hydra_recomp::default_cache_dir());
    let behind: HashMap<String, emulators::Outdated> =
        emulators::outdated(&db, &downloads, &releases)
            .into_iter()
            .map(|found| (hydra_recomp::emulators::slug(&found.system), found))
            .collect();
    catalog
        .items
        .iter()
        .filter_map(|item| {
            let (version, one_press) = if item.emulator.is_some() {
                let found = behind.get(&item.slug)?;
                (found.installed.clone(), found.in_place)
            } else {
                let version = installed.get(&item.slug)?.version.clone();
                let Some(latest) = item.update_for(version.as_deref()) else {
                    return to_build(&db, item, &downloads);
                };
                let latest = latest.to_string();
                if item.own_launcher {
                    return Some(Update {
                        slug: item.slug.clone(),
                        object_id: item.object_id.clone(),
                        name: item.name.clone(),
                        icon: item.icon_url.clone().or_else(|| item.cover_url.clone()),
                        // as the catalog writes it: "4.2.0 → 4.3.1"
                        installed: version.map(|v| v.trim_start_matches('v').to_string()),
                        latest,
                        state: State::Launcher,
                        build: false,
                    });
                }
                let r = recomp::Ref::parse(&item.object_id, &item.slug)?;
                (version, !recomp::install_state(&db, &r, &downloads).linked)
            };
            Some(Update {
                slug: item.slug.clone(),
                object_id: item.object_id.clone(),
                name: item.name.clone(),
                icon: item.icon_url.clone().or_else(|| item.cover_url.clone()),
                installed: version.filter(|v| !v.is_empty()),
                latest: item.version.clone(),
                state: if one_press {
                    State::Ready
                } else {
                    State::Elsewhere
                },
                build: false,
            })
        })
        .collect()
}

/// A port whose files are the last ones, and whose game was built with older
/// ones: updated by RecompLauncher, or a build that didn't end.
fn to_build(
    db: &hydra_db::Db,
    item: &hydra_recomp::model::CatalogItem,
    downloads: &std::path::Path,
) -> Option<Update> {
    let r = recomp::Ref::parse(&item.object_id, &item.slug)?;
    let state = recomp::install_state(db, &r, downloads);
    let version = state.version?;
    let due = setup::due(&item.slug, state.install_path?.as_ref(), &version)?;
    Some(Update {
        slug: item.slug.clone(),
        object_id: item.object_id.clone(),
        name: item.name.clone(),
        icon: item.icon_url.clone().or_else(|| item.cover_url.clone()),
        installed: Some(due.built.trim_start_matches('v').to_string()).filter(|v| !v.is_empty()),
        latest: version.trim_start_matches('v').to_string(),
        state: match due.need {
            _ if state.is_preparing => State::Building(None),
            Need::Nothing => State::Build,
            Need::File(wanted) => State::Copy(wanted),
            Need::ByHand => State::Elsewhere,
        },
        build: true,
    })
}

pub fn refresh(cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    if entity.update(cx, |u, _| std::mem::replace(&mut u.checking, true)) {
        return;
    }
    ui_thread::spawn("port-updates", find, move |found, cx| {
        entity.update(cx, |updates, cx| {
            updates.checking = false;
            updates.merge(found);
            cx.notify();
        });
    });
}

impl Updates {
    /// What was found, with what the queue is doing kept.
    fn merge(&mut self, found: Vec<Update>) {
        let before = std::mem::take(&mut self.items);
        self.items = found
            .into_iter()
            // its files are done: its game may be left to build
            .filter(|update| update.build || !self.done.contains(&update.slug))
            .map(|mut update| {
                let busy = before.iter().find(|b| {
                    b.slug == update.slug
                        && matches!(
                            b.state,
                            State::Waiting
                                | State::Working(_)
                                | State::Building(_)
                                | State::Failed(_)
                        )
                });
                if let Some(busy) = busy {
                    update.state = busy.state.clone();
                }
                update
            })
            .collect();
    }

    fn set(&mut self, slug: &str, state: State, cx: &mut Context<Self>) {
        if let Some(item) = self.items.iter_mut().find(|i| i.slug == slug)
            && item.state != state
        {
            item.state = state;
            cx.notify();
        }
    }

    /// Its files are done: what is left to do is the game.
    fn rebuild(&mut self, slug: &str, state: State, cx: &mut Context<Self>) {
        if let Some(item) = self.items.iter_mut().find(|i| i.slug == slug) {
            item.build = true;
        }
        self.set(slug, state, cx);
    }

    /// Lets the next refresh say the state of this one.
    fn forget(&mut self, slug: &str) {
        self.items.retain(|i| i.slug != slug);
    }

    /// How many a press on "Update all" would do.
    pub fn ready(&self) -> usize {
        self.items.iter().filter(|i| i.can_start()).count()
    }

    fn add(&mut self, slugs: Vec<String>, cx: &mut Context<Self>) {
        for slug in slugs {
            self.set(&slug, State::Waiting, cx);
            self.queue.push_back(slug);
        }
        self.next(cx);
    }

    fn next(&mut self, cx: &mut Context<Self>) {
        if self.working.is_some() {
            return;
        }
        let Some(slug) = self.queue.pop_front() else {
            return;
        };
        let Some(item) = self.items.iter().find(|i| i.slug == slug).cloned() else {
            return self.next(cx);
        };
        self.working = Some(slug.clone());
        self.set(&slug, State::Working(None), cx);
        let updates = cx.entity();
        ui_thread::spawn(
            "port-update",
            move || run(&item),
            move |result, cx| {
                updates.update(cx, |updates, cx| {
                    updates.working = None;
                    match result {
                        Ok(()) => {
                            updates.items.retain(|i| i.slug != slug);
                            updates.done.insert(slug);
                            // its game may wait for the player's copy
                            cx.defer(refresh);
                        }
                        // the player's own doing: ready to be done again
                        Err(reason) if reason == "setup_stopped" => {
                            updates.rebuild(&slug, State::Build, cx);
                        }
                        Err(reason) => {
                            // the new files are there, the build isn't
                            if reason.starts_with("setup_") {
                                updates.rebuild(&slug, State::Build, cx);
                            }
                            let copy = reason == "setup_copy";
                            updates.set(&slug, State::Failed(reason_text(reason)), cx);
                            if copy {
                                // which file, the port's folder tells
                                updates.forget(&slug);
                                cx.defer(refresh);
                            }
                        }
                    }
                    cx.notify();
                    if updates.queue.is_empty() {
                        cx.defer(finished);
                    }
                    updates.next(cx);
                });
            },
        );
    }
}

/// The queue is empty: what is left on screen is what failed.
fn finished(cx: &mut App) {
    let failed = entity(cx).is_some_and(|e| {
        e.read(cx)
            .items
            .iter()
            .any(|i| matches!(i.state, State::Failed(_)))
    });
    if failed {
        toast::warning(
            say(
                "Some updates couldn't be installed",
                "Certaines mises à jour n'ont pas pu être installées",
            ),
            cx,
        );
    } else if !entity(cx).is_some_and(|e| e.read(cx).items.iter().any(|i| i.build)) {
        toast::success(say("Everything is up to date", "Tout est à jour"), cx);
    }
}

/// Worker thread.
fn run(update: &Update) -> Result<(), String> {
    if let Some(system) = update.system() {
        let slug = update.slug.clone();
        return emulators::update(
            &app::db(),
            &hydra_store::http_client(),
            system,
            &recompilation::downloads_path(),
            move |progress| {
                let (slug, done) = (slug.clone(), part(progress.loaded, progress.total));
                let done = done.filter(|_| progress.phase == "downloading");
                ui_thread::invoke(move |cx| note(&slug, done, cx));
            },
        )
        .map_err(str::to_string);
    }
    let r = recomp::Ref::parse(&update.object_id, &update.slug).ok_or("install_failed")?;
    let result = if update.build {
        setup::build(&app::db(), &r, &recompilation::downloads_path())
    } else {
        let installed = recompilation::with_ctx(&recompilation::handles(), |ctx| {
            recomp::install(ctx, &r, None)
        });
        if installed.ok && installed.preparing && hydra_recomp::is_catalog_object_id(&r.object_id) {
            setup::wait(&r.slug)
        } else {
            installed
        }
    };
    if result.ok {
        Ok(())
    } else {
        Err(result.reason.unwrap_or_else(|| "install_failed".into()))
    }
}

fn part(loaded: u64, total: Option<u64>) -> Option<f32> {
    let total = total.filter(|t| *t > 0)?;
    // whole percents: one draw each
    Some(((loaded as f64 / total as f64 * 100.).floor() / 100.).min(1.) as f32)
}

fn note(slug: &str, done: Option<f32>, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |updates, cx| {
        if updates.working.as_deref() == Some(slug) {
            updates.set(slug, State::Working(done), cx);
        }
    });
}

/// A port's install says how far it is; one updated from its own page is no
/// longer behind.
pub fn on_event(event: &Event, cx: &mut App) {
    // a launcher that closes may have updated its game
    if matches!(event, Event::Session) {
        let waits = entity(cx).is_some_and(|e| {
            let items = &e.read(cx).items;
            items.iter().any(|i| i.state == State::Launcher)
        });
        if waits {
            refresh(cx);
        }
        return;
    }
    if let Event::Prepare {
        slug,
        phase,
        percent,
        ..
    } = event
    {
        on_build(slug, phase, percent.map(|p| p as f32 / 100.), cx);
        return;
    }
    let Event::Install {
        slug,
        phase,
        loaded,
        total,
        ..
    } = event
    else {
        return;
    };
    match *phase {
        "downloading" => note(slug, part(loaded.unwrap_or(0), *total), cx),
        "extracting" => note(slug, None, cx),
        "done" => {
            let Some(entity) = entity(cx) else { return };
            entity.update(cx, |updates, cx| {
                if updates.working.as_deref() != Some(slug) {
                    updates.items.retain(|i| i.slug != *slug);
                    cx.defer(refresh);
                    cx.notify();
                }
            });
        }
        _ => {}
    }
}

/// A game being built, from here or from the port's page.
fn on_build(slug: &str, phase: &str, done: Option<f32>, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    if phase == "running" {
        entity.update(cx, |updates, cx| {
            updates.set(slug, State::Building(done), cx)
        });
        return;
    }
    // the queue says how its own ended
    if entity.read(cx).working.as_deref() != Some(slug) {
        entity.update(cx, |updates, _| updates.forget(slug));
        refresh(cx);
    }
}

/// Stops the game being built; what is done of it is kept.
pub fn stop_build(slug: &str) {
    setup::stop(slug);
}

/// Asks for the player's copy, then builds the game with it.
pub fn pick_copy(slug: &str, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    let Some(item) = entity.read(cx).items.iter().find(|i| i.slug == slug) else {
        return;
    };
    let State::Copy(wanted) = item.state.clone() else {
        return;
    };
    let (slug, object_id) = (item.slug.clone(), item.object_id.clone());
    ui_thread::spawn(
        "port-copy",
        move || {
            let mut dialog = crate::services::file_dialog::FileDialog::new();
            if !wanted.label.is_empty() {
                dialog = dialog.set_title(wanted.label.clone());
            }
            let path = if wanted.folder {
                dialog.pick_folder()?
            } else {
                if !wanted.extensions.is_empty() {
                    dialog = dialog.add_filter(say("Your copy", "Votre copie"), &wanted.extensions);
                }
                dialog.pick_file()?
            };
            let r = recomp::Ref::parse(&object_id, &slug)?;
            let state = recomp::install_state(&app::db(), &r, &recompilation::downloads_path());
            let install = std::path::PathBuf::from(state.install_path?);
            if !setup::give(&install, &wanted.id, &path) {
                return None;
            }
            // another file may be missing: it is asked for in turn
            let due = setup::due(&slug, &install, &state.version?)?;
            Some((slug, due.need))
        },
        move |given, cx| {
            let Some((slug, need)) = given else { return };
            entity.update(cx, |updates, cx| match need {
                Need::Nothing => {
                    updates.set(&slug, State::Build, cx);
                    updates.add(vec![slug], cx);
                }
                Need::File(wanted) => updates.set(&slug, State::Copy(wanted), cx),
                Need::ByHand => updates.set(&slug, State::Elsewhere, cx),
            });
        },
    );
}

fn reason_text(reason: String) -> &'static str {
    match reason.as_str() {
        "setup_failed" => say("Building failed", "Construction ratée"),
        "setup_copy" => say("Game copy not found", "Copie introuvable"),
        "setup_by_hand" => say("See RecompLauncher", "Voir RecompLauncher"),
        "running" => say("Close it first", "Fermez-le d'abord"),
        "already_installing" => say("Already being installed", "Déjà en cours d'installation"),
        "install_folder_unwritable" => say(
            "Its folder is read-only",
            "Son dossier est en lecture seule",
        ),
        _ => say("It didn't work, try again", "Échec, réessayez"),
    }
}

pub fn start(slug: &str, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    let slug = slug.to_string();
    entity.update(cx, |updates, cx| {
        if updates
            .items
            .iter()
            .any(|i| i.slug == slug && i.can_start())
        {
            updates.add(vec![slug], cx);
        }
    });
}

/// Starts the port's own launcher, where the player presses "Update".
pub fn open_launcher(slug: &str, cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    let Some(item) = entity.read(cx).items.iter().find(|i| i.slug == slug) else {
        return;
    };
    let (object_id, slug, name) = (item.object_id.clone(), item.slug.clone(), item.name.clone());
    ui_thread::spawn(
        "port-launcher",
        move || recompilation::launch_disc(app::db(), app::api(), &object_id, &slug).is_ok(),
        move |opened, cx| {
            let text = match (opened, crate::marelle::french()) {
                (true, true) => format!("Dans {name}, appuyez sur Mettre à jour"),
                (true, false) => format!("In {name}, press Update"),
                (false, true) => format!("Impossible d'ouvrir {name}"),
                (false, false) => format!("{name} couldn't be opened"),
            };
            if crate::big_picture::is_open() {
                use crate::big_picture::components::toast as bp;
                let show = if opened {
                    bp::show_success
                } else {
                    bp::show_error
                };
                show(text, Default::default(), cx);
            } else if opened {
                toast::success(text, cx);
            } else {
                toast::error(text, cx);
            }
        },
    );
}

pub fn start_all(cx: &mut App) {
    let Some(entity) = entity(cx) else { return };
    entity.update(cx, |updates, cx| {
        let slugs = updates
            .items
            .iter()
            .filter(|i| i.can_start())
            .map(|i| i.slug.clone())
            .collect();
        updates.add(slugs, cx);
    });
}

/// What the button of an update says.
pub fn action_label(state: &State) -> String {
    match state {
        State::Ready => say("Update", "Mettre à jour").into(),
        State::Elsewhere => say("Open", "Ouvrir").into(),
        State::Launcher => say("Start", "Lancer").into(),
        State::Build => say("Build", "Reconstruire").into(),
        State::Copy(_) => say("Choose it", "La choisir").into(),
        State::Building(_) => say("Stop", "Arrêter").into(),
        State::Waiting => say("Waiting", "En attente").into(),
        State::Working(Some(done)) => format!("{:.0} %", done * 100.),
        State::Working(None) => say("Installing…", "Installation…").into(),
        State::Failed(_) => say("Try again", "Réessayer").into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update(slug: &str, state: State) -> Update {
        Update {
            slug: slug.into(),
            object_id: "ext_x".into(),
            name: slug.into(),
            icon: None,
            installed: Some("1.0".into()),
            latest: "1.1".into(),
            state,
            build: false,
        }
    }

    #[test]
    fn a_refresh_keeps_what_is_going_on() {
        let mut updates = Updates {
            items: vec![
                update("a", State::Working(Some(0.5))),
                update("b", State::Ready),
            ],
            done: HashSet::from(["c".to_string()]),
            ..Default::default()
        };
        updates.merge(vec![
            update("a", State::Ready),
            update("b", State::Elsewhere),
            update("c", State::Ready),
            update("d", State::Launcher),
            update("e", State::Build),
        ]);
        let states: Vec<_> = updates.items.iter().map(|i| i.state.clone()).collect();
        assert_eq!(
            states,
            [
                State::Working(Some(0.5)),
                State::Elsewhere,
                State::Launcher,
                State::Build
            ]
        );
        // the game to build
        assert_eq!(updates.ready(), 1);
    }

    #[test]
    fn a_whole_percent_at_a_time() {
        assert_eq!(part(1, Some(3)), Some(0.33));
        assert_eq!(part(5, Some(0)), None);
        assert_eq!(part(5, None), None);
        assert_eq!(part(9, Some(3)), Some(1.));
    }

    #[test]
    fn a_game_to_build_can_be_started() {
        let mut game = update("a", State::Build);
        game.build = true;
        assert_eq!(game.line(), "1.0 → 1.1");
        assert!(game.can_start());
        // it can only be stopped
        game.state = State::Building(Some(0.5));
        assert!(!game.can_start());
    }

    #[test]
    fn a_game_left_to_build_is_told_after_its_update() {
        let mut updates = Updates {
            done: HashSet::from(["a".to_string(), "b".to_string()]),
            ..Default::default()
        };
        let mut game = update("a", State::Build);
        game.build = true;
        updates.merge(vec![game, update("b", State::Ready)]);
        assert_eq!(updates.items.len(), 1);
        assert_eq!(updates.items[0].slug, "a");
    }
}
