//! Dev-OS fork: a port's mods and texture packs, for the page of both modes
//! (`/mods/<slug>`): what is in its mods folder, and what Thunderstore and
//! GameBanana have for it. The files are `hydra_recomp::mods`, the sites
//! `hydra_recomp::mod_stores`; this keeps the page's state on the UI thread
//! and sends the work to workers.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::App;
use hydra_emulators::recompilation as recomp;
use hydra_recomp::mod_stores::{self, File, Found, Sort, Store};
use hydra_recomp::mods::{Installed, Note, Plan, Shelf, Trouble};

use crate::components::toast;
use crate::marelle::say;
use crate::ui_thread;

/// The page's state; one port at a time.
#[derive(Clone, Default)]
pub struct State {
    pub slug: String,
    pub title: String,
    /// The port was looked at
    pub known: bool,
    /// Where its mods go; None: not installed, or it reads none
    install: Option<PathBuf>,
    pub plan: Option<Plan>,
    pub installed: Vec<Installed>,
    pub store: Option<Store>,
    pub newest: bool,
    pub search: String,
    pub found: Vec<Found>,
    page: usize,
    pub more: bool,
    pub loading: bool,
    pub failed: bool,
    /// The mod whose file is to be picked, and its files
    pub choosing: Option<(String, Vec<File>)>,
    /// How far each download is, by mod
    pub jobs: HashMap<String, f32>,
    /// What an answer is for: an older one is dropped
    asked: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

pub fn state() -> State {
    STATE.with(|s| s.borrow().clone())
}

fn change<T>(cx: &mut App, f: impl FnOnce(&mut State) -> T) -> T {
    let out = STATE.with(|s| f(&mut s.borrow_mut()));
    cx.refresh_windows();
    out
}

impl State {
    pub fn reads_mods(&self) -> bool {
        self.plan.is_some() && self.install.is_some()
    }

    pub fn stores(&self) -> Vec<Store> {
        self.plan
            .as_ref()
            .map(mod_stores::stores)
            .unwrap_or_default()
    }

    /// Whether some file of this mod is there.
    pub fn has(&self, found: &Found) -> bool {
        self.installed
            .iter()
            .any(|m| belongs(&m.note.id, &found.id))
    }
}

/// A mod with several files has one note for each: "gb:12#345".
fn belongs(note: &str, found: &str) -> bool {
    note.split('#').next() == Some(found)
}

fn note_id(found: &Found, file: &File, several: bool) -> String {
    let tail = file.url.trim_end_matches('/').rsplit('/').next();
    match tail {
        Some(tail) if several => format!("{}#{tail}", found.id),
        _ => found.id.clone(),
    }
}

// ---- the port -------------------------------------------------------------

struct Port {
    title: String,
    install: Option<PathBuf>,
    plan: Option<Plan>,
    installed: Vec<Installed>,
}

fn look_at(slug: &str, downloads: &Path) -> Port {
    let dir = hydra_recomp::default_cache_dir();
    let kept = hydra_recomp::fetch::shared_or_disk(&dir);
    let catalog = match kept {
        Some((catalog, false)) => Some(catalog),
        // an old copy may know nothing of the mods
        old => hydra_recomp::fetch::refresh_shared(&hydra_store::http_client(), &dir)
            .ok()
            .or(old.map(|(catalog, _)| catalog)),
    };
    let item = catalog.and_then(|c| c.items.iter().find(|i| i.slug == slug).cloned());
    let state = recomp::Ref::parse(&hydra_recomp::model::object_id(slug), slug)
        .map(|r| recomp::install_state(&crate::app::db(), &r, downloads));
    let install = state
        .filter(|s| s.installed)
        .and_then(|s| {
            // the mods folder stands beside the program
            let program = s.executable_path.as_deref().map(Path::new);
            program
                .and_then(Path::parent)
                .map(Path::to_path_buf)
                .or_else(|| s.install_path.map(PathBuf::from))
        })
        .or_else(dev_install);
    let plan = install.as_ref().and_then(|install| {
        Plan::for_install(item.as_ref().and_then(|i| i.mods.as_ref()), install)
    });
    let installed = shelf(plan.as_ref(), install.as_deref())
        .map(|s| s.list())
        .unwrap_or_default();
    Port {
        title: item.map(|i| i.name).unwrap_or_else(|| slug.to_string()),
        install,
        plan,
        installed,
    }
}

/// `HYDRA_DEV_MODS=<folder>`: a folder to stand for the port, in test mode.
fn dev_install() -> Option<PathBuf> {
    hydra_core::test_mode::account_writes_blocked()
        .then(|| std::env::var_os("HYDRA_DEV_MODS"))?
        .map(PathBuf::from)
}

fn shelf(plan: Option<&Plan>, install: Option<&Path>) -> Option<Shelf> {
    Shelf::new(plan?.clone(), install?)
}

/// The page opens on `slug`.
pub fn open(slug: &str, cx: &mut App) {
    let same = change(cx, |s| {
        let same = s.slug == slug;
        if !same {
            // the downloads under way go on, and are still shown
            let jobs = std::mem::take(&mut s.jobs);
            *s = State {
                slug: slug.to_string(),
                jobs,
                asked: s.asked + 1,
                ..State::default()
            };
        }
        same
    });
    let wanted = slug.to_string();
    ui_thread::spawn(
        "port-mods",
        {
            let slug = wanted.clone();
            let downloads = crate::pages::recompilation::downloads_path();
            move || look_at(&slug, &downloads)
        },
        move |port, cx| {
            let browse = change(cx, |s| {
                if s.slug != wanted {
                    return false;
                }
                let moved = s.plan != port.plan;
                s.known = true;
                s.title = port.title;
                s.install = port.install;
                s.plan = port.plan;
                s.installed = port.installed;
                if moved || !same {
                    s.store = s.stores().first().copied();
                }
                (moved || s.failed || s.found.is_empty()) && s.store.is_some() && !s.loading
            });
            if browse {
                restart(cx);
            }
        },
    );
}

fn refresh() {
    let s = state();
    let slug = s.slug.clone();
    ui_thread::spawn(
        "port-mods-list",
        move || shelf(s.plan.as_ref(), s.install.as_deref()).map(|s| s.list()),
        move |list, cx| {
            change(cx, |s| {
                if s.slug == slug {
                    s.installed = list.unwrap_or_default();
                }
            })
        },
    );
}

// ---- the sites ------------------------------------------------------------

fn restart(cx: &mut App) {
    change(cx, |s| {
        s.found.clear();
        s.page = 0;
        s.more = false;
        s.choosing = None;
    });
    ask(Duration::ZERO, cx);
}

/// Asks the site for the state's page, after `wait` without another ask.
fn ask(wait: Duration, cx: &mut App) {
    let (s, asked) = change(cx, |s| {
        s.asked += 1;
        s.loading = true;
        s.failed = false;
        (s.clone(), s.asked)
    });
    let (Some(plan), Some(store)) = (s.plan, s.store) else {
        change(cx, |s| s.loading = false);
        return;
    };
    let sort = if s.newest {
        Sort::Newest
    } else {
        Sort::Popular
    };
    ui_thread::spawn(
        "mod-store",
        move || {
            std::thread::sleep(wait);
            mod_stores::browse(
                &hydra_store::http_client(),
                &plan,
                store,
                sort,
                &s.search,
                s.page,
            )
        },
        move |answer, cx| {
            change(cx, |s| {
                if s.asked != asked {
                    return;
                }
                s.loading = false;
                match answer {
                    Ok((found, more)) => {
                        // the site's pages move while they are read
                        let new = found
                            .into_iter()
                            .filter(|m| !s.found.iter().any(|old| old.id == m.id))
                            .collect::<Vec<_>>();
                        s.found.extend(new);
                        s.more = more;
                    }
                    Err(error) => {
                        log::warn!("[mods] {store:?}: {error}");
                        s.failed = true;
                    }
                }
            })
        },
    );
}

pub fn pick_store(store: Store, cx: &mut App) {
    change(cx, |s| s.store = Some(store));
    restart(cx);
}

pub fn pick_sort(newest: bool, cx: &mut App) {
    change(cx, |s| s.newest = newest);
    restart(cx);
}

/// The search as it is typed: asked once the typing stops.
pub fn search(text: &str, cx: &mut App) {
    let text = text.trim();
    if state().search == text {
        return;
    }
    change(cx, |s| {
        s.search = text.to_string();
        s.found.clear();
        s.page = 0;
        s.more = false;
        s.choosing = None;
    });
    ask(Duration::from_millis(450), cx);
}

pub fn show_more(cx: &mut App) {
    if state().loading {
        return;
    }
    change(cx, |s| {
        if !s.failed {
            s.page += 1;
        }
    });
    ask(Duration::ZERO, cx);
}

pub fn retry(cx: &mut App) {
    ask(Duration::ZERO, cx);
}

// ---- putting one in -------------------------------------------------------

enum Failure {
    Site(String),
    /// The download or the player's file can't be unpacked
    Archive,
    Mod(Trouble),
}

fn failure_text(failure: &Failure) -> String {
    match failure {
        Failure::Site(error) => {
            log::warn!("[mods] {error}");
            say(
                "The download failed. Try again in a minute.",
                "Le téléchargement a échoué. Réessayez dans une minute.",
            )
            .into()
        }
        Failure::Archive => say(
            "This file couldn’t be opened. Nothing changed.",
            "Ce fichier n’a pas pu être ouvert. Rien n’a changé.",
        )
        .into(),
        Failure::Mod(trouble) => trouble_text(trouble),
    }
}

fn trouble_text(trouble: &Trouble) -> String {
    match trouble {
        Trouble::NoMod => say(
            "Nothing in this file is a mod this game reads. Nothing changed.",
            "Rien dans ce fichier n’est un mod que ce jeu lit. Rien n’a changé.",
        )
        .into(),
        Trouble::Taken(name) => format!(
            "{} {name}",
            say(
                "Another mod already has this file:",
                "Un autre mod a déjà ce fichier :",
            )
        ),
        Trouble::Disk(error) => {
            log::warn!("[mods] {error}");
            say(
                "The files couldn’t be changed. Close the game, then try again.",
                "Les fichiers n’ont pas pu être modifiés. Fermez le jeu, puis réessayez.",
            )
            .into()
        }
    }
}

/// Unpacks `file` when it is an archive, and puts its mods in.
fn put(shelf: &Shelf, shop: &Path, file: &Path, note: Note) -> Result<Note, Failure> {
    let disk = |e: std::io::Error| Failure::Mod(Trouble::Disk(e.to_string()));
    let unpacked = shop.join("unpacked");
    std::fs::create_dir_all(&unpacked).map_err(disk)?;
    if shelf.plan().is_bare(file) {
        let name = file.file_name().unwrap_or_default();
        std::fs::copy(file, unpacked.join(name)).map_err(disk)?;
    } else {
        hydra_archive::seven_zip::extract(file, &unpacked, &[], &|_| {}).map_err(|error| {
            log::warn!("[mods] {}: {error}", file.display());
            Failure::Archive
        })?;
    }
    shelf.install(&unpacked, note).map_err(Failure::Mod)
}

fn in_workshop<T>(
    shelf: &Shelf,
    work: impl FnOnce(&Path) -> Result<T, Failure>,
) -> Result<T, Failure> {
    let shop = shelf
        .workshop()
        .map_err(|e| Failure::Mod(Trouble::Disk(e.to_string())))?;
    let result = work(&shop);
    let _ = std::fs::remove_dir_all(&shop);
    result
}

/// One at a time: two could want the same file.
static WORKING: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn note_of(found: &Found, file: &File, several: bool) -> Note {
    Note {
        id: note_id(found, file, several),
        name: if several && !file.words.is_empty() {
            format!("{}, {}", found.name, file.words)
        } else {
            found.name.clone()
        },
        version: found.version.clone(),
        author: found.author.clone(),
        picture: found.picture.clone(),
        page: Some(found.page.clone()),
        files: Vec::new(),
    }
}

/// The download answered with the files to pick from.
enum Outcome {
    Pick(Vec<File>),
    Done(String),
}

/// Installs a mod; when it has several files, the page asks which first.
pub fn install(found: Found, file: Option<File>, cx: &mut App) {
    let s = state();
    if s.jobs.contains_key(&found.id) {
        return;
    }
    let Some(shelf) = shelf(s.plan.as_ref(), s.install.as_deref()) else {
        return;
    };
    let (slug, id) = (s.slug.clone(), found.id.clone());
    change(cx, |s| {
        s.jobs.insert(id.clone(), 0.);
        s.choosing = None;
    });
    let report = {
        let id = id.clone();
        move |part: f32| {
            let id = id.clone();
            ui_thread::invoke(move |cx| {
                change(cx, |s| {
                    if let Some(job) = s.jobs.get_mut(&id) {
                        *job = part;
                    }
                })
            });
        }
    };
    let there = s.installed;
    let community = s.plan.and_then(|p| p.thunderstore);
    ui_thread::spawn(
        "mod-install",
        move || fetch_and_put(&shelf, &there, community.as_deref(), &found, file, &report),
        move |result, cx| {
            change(cx, |s| s.jobs.remove(&id));
            match result {
                Ok(Outcome::Pick(files)) => change(cx, |s| {
                    if s.slug == slug {
                        s.choosing = Some((id, files));
                    }
                }),
                Ok(Outcome::Done(name)) => {
                    toast::success(format!("{} {name}", say("Installed:", "Installé :")), cx)
                }
                Err(failure) => toast::error(failure_text(&failure), cx),
            }
            refresh();
        },
    );
}

fn fetch_and_put(
    shelf: &Shelf,
    there: &[Installed],
    community: Option<&str>,
    found: &Found,
    file: Option<File>,
    report: &dyn Fn(f32),
) -> Result<Outcome, Failure> {
    let client = hydra_store::http_client();
    // the shared client gives up after 20 s, too soon for a texture pack
    let slow = reqwest::blocking::Client::builder()
        .user_agent(concat!("Hydra/", env!("CARGO_PKG_VERSION")))
        .timeout(None)
        .connect_timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| Failure::Site(e.to_string()))?;
    let several = file.is_some();
    let mut wanted: Vec<(Found, File)> = Vec::new();
    if let Some(file) = file {
        wanted.push((found.clone(), file));
    } else {
        let all = match community.filter(|_| !found.needs.is_empty()) {
            Some(community) => {
                mod_stores::thunderstore(&client, community).map_err(Failure::Site)?
            }
            None => Default::default(),
        };
        for part in mod_stores::with_needs(&all, found) {
            let needed = part.id != found.id;
            if needed && there.iter().any(|m| belongs(&m.note.id, &part.id)) {
                continue;
            }
            let mut files = mod_stores::files(&client, &part).map_err(Failure::Site)?;
            if files.len() > 1 && !needed {
                return Ok(Outcome::Pick(files));
            }
            if files.is_empty() {
                return Err(Failure::Mod(Trouble::NoMod));
            }
            wanted.push((part, files.remove(0)));
        }
    }
    let _one = WORKING.lock().unwrap_or_else(|e| e.into_inner());
    let parts = wanted.len() as f32;
    for (i, (part, file)) in wanted.iter().enumerate() {
        in_workshop(shelf, |shop| {
            let told = std::cell::Cell::new(-1i32);
            let path = mod_stores::download(&slow, file, shop, &|p| {
                let whole = (i as f32 + p) / parts;
                // a word for each percent, not for each block
                let percent = (whole * 100.) as i32;
                if told.replace(percent) != percent {
                    report(whole);
                }
            })
            .map_err(Failure::Site)?;
            put(shelf, shop, &path, note_of(part, file, several))
        })?;
    }
    Ok(Outcome::Done(found.name.clone()))
}

/// A file of the player's, picked on the disk.
pub fn add_from_disk() {
    let s = state();
    let (Some(plan), Some(shelf)) = (s.plan.clone(), shelf(s.plan.as_ref(), s.install.as_deref()))
    else {
        return;
    };
    ui_thread::spawn(
        "mod-file",
        move || -> Option<Result<String, Failure>> {
            let files = crate::services::file_dialog::FileDialog::new()
                .set_title(say("Add mods", "Ajouter des mods"))
                .add_filter("Mods", &plan.extensions())
                .pick_files()?;
            let _one = WORKING.lock().unwrap_or_else(|e| e.into_inner());
            let mut names = Vec::new();
            for file in files {
                let name = file
                    .file_stem()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let note = Note {
                    id: format!("disk:{name}"),
                    name: name.clone(),
                    ..Note::default()
                };
                if let Err(failure) = in_workshop(&shelf, |shop| put(&shelf, shop, &file, note)) {
                    return Some(Err(failure));
                }
                names.push(name);
            }
            Some(Ok(names.join(", ")))
        },
        |result, cx| {
            match result {
                None => return,
                Some(Ok(names)) => {
                    toast::success(format!("{} {names}", say("Installed:", "Installé :")), cx)
                }
                Some(Err(failure)) => toast::error(failure_text(&failure), cx),
            }
            refresh();
        },
    );
}

// ---- what is there --------------------------------------------------------

fn on_shelf(work: impl FnOnce(&Shelf) -> Result<(), Trouble> + Send + 'static) {
    let s = state();
    let Some(shelf) = shelf(s.plan.as_ref(), s.install.as_deref()) else {
        return;
    };
    ui_thread::spawn(
        "mod-change",
        move || {
            let _one = WORKING.lock().unwrap_or_else(|e| e.into_inner());
            work(&shelf)
        },
        |result, cx| {
            if let Err(trouble) = result {
                toast::error(trouble_text(&trouble), cx);
            }
            refresh();
        },
    );
}

pub fn turn(id: String, on: bool) {
    on_shelf(move |shelf| shelf.turn(&id, on));
}

pub fn remove(id: String) {
    on_shelf(move |shelf| shelf.remove(&id));
}

pub fn open_folder() {
    let s = state();
    if let Some(shelf) = shelf(s.plan.as_ref(), s.install.as_deref()) {
        let dir = shelf.dir().to_path_buf();
        ui_thread::spawn(
            "mods-folder",
            move || {
                let _ = std::fs::create_dir_all(&dir);
                crate::game::reveal(&dir);
            },
            |(), _| {},
        );
    }
}
