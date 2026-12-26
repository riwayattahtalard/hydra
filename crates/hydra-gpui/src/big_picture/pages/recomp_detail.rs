//! Dev-OS fork: Big Picture RecompLauncher game details page (`/recompilation/:objectId/:slug`).
//!
//! Marelle's look: the port's picture fills the first screen, its title and
//! buttons at the bottom left, the catalog's facts at the bottom right; the
//! pack's games, what the player needs and the rest of the facts are below.
//! X opens the options, a layer of its own like the dialogs.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::pages::recomp_adopt::add_catalog_item_to_library;
use gpui::{
    AnyElement, App, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, RenderImage, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    Window, div, img, linear_color_stop, linear_gradient, prelude::*, px,
};
use hydra_bp_data::toast::{FallbackVisual, ToastOptions, ToastType};
use hydra_bp_nav::layout::RECOMP_DETAIL_REGION_ID;
use hydra_bp_nav::screen_actions::ScreenActionDefinition;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_emulators::recompilation as recomp;
use hydra_recomp::filters::{RecompStatus, has_update};
use hydra_recomp::model::{CatalogItem, RecompOs};

use crate::big_picture::components::{filter_panel, icon};
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group, Layer},
};
use crate::big_picture::theme;
use crate::empty_art;
use crate::marelle;
use crate::pages::recomp_withdrawn;
use crate::pages::recomp_words as words;
use crate::theme::{hex, white};

const SIDE: f32 = theme::spacing(16.);
const PRIMARY_BTN_ID: &str = "recomp-detail-primary";
const LOCATE_BTN_ID: &str = "recomp-detail-locate";
const FOLDER_BTN_ID: &str = "recomp-detail-folder";
const PROJECT_BTN_ID: &str = "recomp-detail-project";
const OPTIONS_BTN_ID: &str = "recomp-detail-options";
const RETRY_BTN_ID: &str = "recomp-detail-retry";
const SCROLL_ID: &str = "recomp-detail-scroll";
const ACTIONS_REGION_ID: &str = "recomp-detail-actions-region";
const FILES_REGION_ID: &str = "recomp-detail-files-region";
const DIALOG_REGION_ID: &str = "recomp-detail-dialog-region";
const DIALOG_SCROLL_ID: &str = "recomp-detail-dialog-scroll";
const OPTIONS_FIRST_ID: &str = "recomp-detail-opt-project";
const CANCEL_BTN_ID: &str = "recomp-detail-cancel";

fn fr() -> bool {
    crate::app::i18n().language().starts_with("fr")
}

fn t(en: &'static str, fr_text: &'static str) -> &'static str {
    if fr() { fr_text } else { en }
}

/// What is open over the page.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialog {
    Options,
    Uninstall,
    Delete,
}

struct State {
    route_key: String,
    object_id: String,
    slug: String,
    loading: bool,
    item: Option<CatalogItem>,
    install: recomp::InstallState,
    rom: recomp::RomState,
    running: bool,
    in_library: bool,
    busy: bool,
    dialog: Option<Dialog>,
    dialog_scroll: ScrollHandle,
    last_poll: Instant,
    error: Option<String>,
    images: HashMap<String, Option<Arc<RenderImage>>>,
    scroll: ScrollHandle,
    needs_entry_focus: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            route_key: String::new(),
            object_id: String::new(),
            slug: String::new(),
            loading: false,
            item: None,
            install: recomp::InstallState::default(),
            rom: recomp::RomState::default(),
            running: false,
            in_library: false,
            busy: false,
            dialog: None,
            dialog_scroll: ScrollHandle::new(),
            last_poll: Instant::now(),
            error: None,
            images: HashMap::new(),
            scroll: ScrollHandle::new(),
            needs_entry_focus: false,
        }
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn notify_bp(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

fn toast_msg(
    toast_type: ToastType,
    title: impl Into<String>,
    message: impl Into<String>,
    cx: &mut App,
) {
    let mut opts = ToastOptions::default();
    opts.message = Some(message.into());
    opts.fallback_visual = Some(FallbackVisual::Hydra);
    crate::big_picture::components::toast::show(toast_type, title, opts, cx);
}

fn effective_slug(object_id: &str, slug: &str) -> String {
    if !slug.trim().is_empty() {
        slug.trim().to_string()
    } else {
        object_id
            .strip_prefix(hydra_recomp::OBJECT_ID_PREFIX)
            .unwrap_or(object_id)
            .to_string()
    }
}

fn effective_object_id(object_id: &str, slug: &str) -> String {
    if !object_id.trim().is_empty() {
        object_id.trim().to_string()
    } else {
        format!("{}{}", hydra_recomp::OBJECT_ID_PREFIX, slug.trim())
    }
}

fn load_details(object_id: String, slug: String, force_refresh: bool) {
    let slug_clean = effective_slug(&object_id, &slug);
    let obj_clean = effective_object_id(&object_id, &slug_clean);
    let route_key = format!("{obj_clean}:{slug_clean}");
    let h = crate::pages::recompilation::handles();
    let downloads = crate::pages::recompilation::downloads_path();

    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.route_key = route_key.clone();
        s.object_id = obj_clean.clone();
        s.slug = slug_clean.clone();
        s.loading = true;
        s.error = None;
    });

    std::thread::spawn(move || {
        let dir = hydra_recomp::default_cache_dir();
        let catalog = if force_refresh {
            hydra_recomp::fetch::refresh_shared(&hydra_store::http_client(), &dir)
                .ok()
                .or_else(|| hydra_recomp::fetch::shared_or_disk(&dir).map(|(c, _)| c))
        } else {
            hydra_recomp::fetch::shared_or_disk(&dir)
                .map(|(c, _)| c)
                .or_else(|| {
                    hydra_recomp::fetch::refresh_shared(&hydra_store::http_client(), &dir).ok()
                })
        };

        let item = catalog.as_ref().and_then(|c| {
            c.find(&slug_clean)
                .cloned()
                .or_else(|| c.items.iter().find(|i| i.object_id == obj_clean).cloned())
                .or_else(|| recomp_withdrawn::item(c, &obj_clean, &slug_clean))
        });
        let r_obj = item
            .as_ref()
            .map(|i| i.object_id.clone())
            .unwrap_or_else(|| obj_clean.clone());
        let r_slug = item
            .as_ref()
            .map(|i| i.slug.clone())
            .unwrap_or_else(|| slug_clean.clone());

        let (install, rom, running, in_library) = match recomp::Ref::parse(&r_obj, &r_slug) {
            Some(r) => {
                let install = recomp::install_state(&h.db, &r, &downloads);
                let rom = recomp::rom_state(&h.db, &r, &downloads);
                let running = recomp::is_running(&r);
                let key = hydra_db::keys::game("launchbox", &r.object_id);
                let in_library =
                    h.db.get_in::<serde_json::Value>(hydra_db::keys::GAMES, &key)
                        .is_some_and(|g| {
                            g.get("isDeleted").and_then(serde_json::Value::as_bool) != Some(true)
                        });
                (install, rom, running, in_library)
            }
            None => (
                recomp::InstallState::default(),
                recomp::RomState::default(),
                false,
                false,
            ),
        };

        crate::ui_thread::invoke(move |cx| {
            // the language is only known here, on the UI thread
            let missing_error = item.is_none().then(|| {
                t(
                    "Could not find this recompilation port in the catalog.",
                    "Impossible de trouver cette recompilation dans le catalogue.",
                )
                .to_string()
            });
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                if s.route_key != route_key {
                    return;
                }
                s.loading = false;
                s.item = item;
                s.install = install;
                s.rom = rom;
                s.running = running;
                s.in_library = in_library;
                s.error = missing_error;
                s.last_poll = Instant::now();
            });
            notify_bp(cx);
        });
    });
}

fn refresh_live_state() {
    let (route_key, obj, slug) = STATE.with(|s| {
        let s = s.borrow();
        (s.route_key.clone(), s.object_id.clone(), s.slug.clone())
    });
    if slug.is_empty() {
        return;
    }
    let h = crate::pages::recompilation::handles();
    let downloads = crate::pages::recompilation::downloads_path();
    std::thread::spawn(move || {
        let Some(r) = recomp::Ref::parse(&obj, &slug) else {
            return;
        };
        let install = recomp::install_state(&h.db, &r, &downloads);
        let rom = recomp::rom_state(&h.db, &r, &downloads);
        let running = recomp::is_running(&r);
        let key = hydra_db::keys::game("launchbox", &r.object_id);
        let in_library = h
            .db
            .get_in::<serde_json::Value>(hydra_db::keys::GAMES, &key)
            .is_some_and(|g| g.get("isDeleted").and_then(serde_json::Value::as_bool) != Some(true));
        crate::ui_thread::invoke(move |cx| {
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                if s.route_key != route_key {
                    return;
                }
                s.install = install;
                s.rom = rom;
                s.running = running;
                s.in_library = in_library;
                s.busy = false;
                s.last_poll = Instant::now();
            });
            notify_bp(cx);
        });
    });
}

fn ensure_image(url: &str, max_width: u32) -> Option<Arc<RenderImage>> {
    if url.trim().is_empty() {
        return None;
    }
    let key = format!("{max_width}:{url}");
    let cached = STATE.with(|s| s.borrow().images.get(&key).cloned());
    if let Some(hit) = cached {
        return hit;
    }
    STATE.with(|s| {
        s.borrow_mut().images.insert(key.clone(), None);
    });
    let owned_url = url.to_string();
    crate::images::load_max_width(owned_url, max_width, move |image, cx| {
        let loaded = Some(image);
        STATE.with(|s| {
            s.borrow_mut().images.insert(key, loaded);
        });
        notify_bp(cx);
    });
    None
}

fn action_install(item: CatalogItem, cx: &mut App) {
    let Some(r) = recomp::Ref::parse(&item.object_id, &item.slug) else {
        return;
    };
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.busy = true;
        s.install.is_installing = true;
    });
    toast_msg(
        ToastType::Success,
        item.name.clone(),
        t(
            "Installing recompilation port...",
            "Installation du port en cours...",
        ),
        cx,
    );
    notify_bp(cx);

    let h = crate::pages::recompilation::handles();
    let item_clone = item.clone();
    std::thread::spawn(move || {
        add_catalog_item_to_library(&h.db, &h.api, &item_clone);
        let result =
            crate::pages::recompilation::with_ctx(&h, |ctx| recomp::install(ctx, &r, None));
        crate::ui_thread::invoke(move |cx| {
            crate::big_picture::library::reload(cx);
            crate::shell::reload_library(cx);
            if result.ok {
                toast_msg(
                    ToastType::Success,
                    item_clone.name,
                    t("Installation complete!", "Installation terminée !"),
                    cx,
                );
            } else if result.reason.as_deref() != Some("already_installing") {
                let reason = result.reason.unwrap_or_else(|| "error".into());
                toast_msg(
                    ToastType::Error,
                    item_clone.name,
                    format!(
                        "{}. {}",
                        t("Installation failed", "Échec de l'installation"),
                        crate::app::tr(&format!(
                            "recompilation.{}",
                            crate::pages::recompilation::install_error_key(Some(&reason))
                        ))
                    ),
                    cx,
                );
            }
            refresh_live_state();
        });
    });
}

fn action_play(item: CatalogItem, pack_game: Option<String>, cx: &mut App) {
    let Some(r) = recomp::Ref::parse(&item.object_id, &item.slug) else {
        return;
    };
    STATE.with(|s| {
        s.borrow_mut().busy = true;
    });
    notify_bp(cx);

    let h = crate::pages::recompilation::handles();
    let item_clone = item.clone();
    std::thread::spawn(move || {
        let result = crate::pages::recompilation::with_ctx(&h, |ctx| {
            if let Some(pg) = pack_game.as_deref() {
                recomp::play_pack_game(ctx, &r, Some(pg))
            } else {
                recomp::play(ctx, &r)
            }
        });
        crate::ui_thread::invoke(move |cx| {
            if !result.ok {
                let reason = result.reason.as_deref().unwrap_or("play_failed");
                let msg = match reason {
                    "already_running" | "running" => {
                        t("Game is already running.", "Le jeu est déjà lancé.")
                    }
                    "rom_required" | "rom_not_found" => t(
                        "Your copy of the game is missing: choose the ROM.",
                        "Il manque votre copie du jeu : choisissez la ROM.",
                    ),
                    _ => t("Failed to launch game.", "Impossible de lancer le jeu."),
                };
                toast_msg(ToastType::Error, item_clone.name, msg, cx);
            }
            refresh_live_state();
        });
    });
}

fn action_close(item: CatalogItem, cx: &mut App) {
    let Some(r) = recomp::Ref::parse(&item.object_id, &item.slug) else {
        return;
    };
    notify_bp(cx);
    std::thread::spawn(move || {
        let _ = recomp::close(&r);
        crate::ui_thread::invoke(|_| refresh_live_state());
    });
}

fn action_locate(
    item: CatalogItem,
    rom: recomp::RomState,
    install: recomp::InstallState,
    _cx: &mut App,
) {
    let Some(r) = recomp::Ref::parse(&item.object_id, &item.slug) else {
        return;
    };
    let h = crate::pages::recompilation::handles();
    let downloads = crate::pages::recompilation::downloads_path();
    let pick_folder = !install.installed || rom.is_folder;

    std::thread::spawn(move || {
        let picked: Option<PathBuf> = if pick_folder {
            crate::services::file_dialog::FileDialog::new().pick_folder()
        } else {
            let mut dlg = crate::services::file_dialog::FileDialog::new();
            if !rom.extensions.is_empty() {
                let exts: Vec<&str> = rom.extensions.iter().map(String::as_str).collect();
                dlg = dlg.add_filter("ROM / Game", &exts);
            }
            dlg.pick_file()
        };

        let Some(path) = picked else {
            return;
        };
        let path_str = path.to_string_lossy().into_owned();

        if install.installed && rom.handles_rom {
            let res = recomp::set_rom(&h.db, &r, "file", Some(&path_str), &downloads);
            crate::ui_thread::invoke(move |cx| {
                if res.ok {
                    toast_msg(
                        ToastType::Success,
                        item.name,
                        t(
                            "Game files linked successfully!",
                            "Fichiers du jeu associés !",
                        ),
                        cx,
                    );
                } else {
                    toast_msg(
                        ToastType::Error,
                        item.name,
                        res.reason.unwrap_or_else(|| {
                            t("Invalid ROM or folder", "ROM ou dossier invalide").into()
                        }),
                        cx,
                    );
                }
                refresh_live_state();
            });
            return;
        }

        // Otherwise link an existing local port folder
        let linked = crate::pages::recomp_adopt::link_folder(&h, &item, &path);
        crate::ui_thread::invoke(move |cx| {
            if linked {
                crate::big_picture::library::reload(cx);
                crate::shell::reload_library(cx);
                toast_msg(
                    ToastType::Success,
                    item.name,
                    t("Your game is linked", "Votre jeu est relié"),
                    cx,
                );
            } else {
                toast_msg(
                    ToastType::Error,
                    item.name,
                    t(
                        "No game was found in this folder",
                        "Aucun jeu trouvé dans ce dossier",
                    ),
                    cx,
                );
            }
            refresh_live_state();
        });
    });
}

fn action_add_to_library(item: CatalogItem) {
    let h = crate::pages::recompilation::handles();
    std::thread::spawn(move || {
        add_catalog_item_to_library(&h.db, &h.api, &item);
        crate::ui_thread::invoke(move |cx| {
            crate::big_picture::library::reload(cx);
            crate::shell::reload_library(cx);
            toast_msg(
                ToastType::Success,
                item.name,
                t("Added to library", "Ajouté à la bibliothèque"),
                cx,
            );
            refresh_live_state();
        });
    });
}

fn action_uninstall(item: CatalogItem, cx: &mut App) {
    let Some(r) = recomp::Ref::parse(&item.object_id, &item.slug) else {
        return;
    };
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.dialog = None;
        s.busy = true;
    });
    notify_bp(cx);

    let db = crate::app::db();
    let downloads = crate::pages::recompilation::downloads_path();
    std::thread::spawn(move || {
        let res = recomp::remove(&db, &r, &downloads);
        crate::ui_thread::invoke(move |cx| {
            if res.ok {
                toast_msg(
                    ToastType::Success,
                    item.name,
                    t("Port uninstalled", "Port désinstallé"),
                    cx,
                );
            } else {
                toast_msg(
                    ToastType::Error,
                    item.name,
                    t("Failed to uninstall port", "Échec de la désinstallation"),
                    cx,
                );
            }
            crate::big_picture::library::reload(cx);
            crate::shell::reload_library(cx);
            refresh_live_state();
        });
    });
}

fn action_delete_game(item: CatalogItem, installed: bool, cx: &mut App) {
    let Some(r) = recomp::Ref::parse(&item.object_id, &item.slug) else {
        return;
    };
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.dialog = None;
        s.busy = true;
    });
    notify_bp(cx);

    let h = crate::pages::recompilation::handles();
    let downloads = crate::pages::recompilation::downloads_path();
    std::thread::spawn(move || {
        if installed {
            let _ = recomp::remove(&h.db, &r, &downloads);
        }
        let _ = hydra_core::library_actions::remove_from_library(
            &h.db,
            &h.api,
            "launchbox",
            &item.object_id,
        );
        crate::ui_thread::invoke(move |cx| {
            toast_msg(
                ToastType::Success,
                item.name,
                t("Game deleted", "Jeu supprimé"),
                cx,
            );
            crate::big_picture::library::reload(cx);
            crate::shell::reload_library(cx);
            refresh_live_state();
        });
    });
}

/// A line of facts: its name on the left, its value on the right.
fn fact(label: &'static str, value: impl Into<SharedString>) -> gpui::Div {
    div()
        .w_full()
        .py(px(11.))
        .border_b_1()
        .border_color(white(0.08))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .text_size(px(15.5))
        .line_height(px(21.))
        .child(
            div()
                .flex_none()
                .text_color(theme::text_secondary())
                .child(label),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::text())
                .child(value.into()),
        )
}

fn panel() -> gpui::Div {
    div()
        .p(px(24.))
        .rounded(px(18.))
        .bg(hex(marelle::PANEL))
        .flex()
        .flex_col()
}

fn set_dialog(dialog: Option<Dialog>, cx: &mut App) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.dialog = dialog;
        s.dialog_scroll.set_offset(gpui::point(px(0.), px(0.)));
    });
    notify_bp(cx);
}

fn quiet_button(
    id: &str,
    label: impl Into<SharedString>,
    icon_name: &str,
    handler: Handler,
) -> AnyElement {
    filter_panel::button(
        id,
        label,
        Some(icon_name),
        filter_panel::Tone::Quiet,
        false,
        FocusOverrides::new(),
        handler,
    )
}

pub fn render(object_id: &str, slug: &str, window: &mut Window, _cx: &mut App) -> AnyElement {
    let eff_slug = effective_slug(object_id, slug);
    let eff_obj = effective_object_id(object_id, &eff_slug);
    let route_key = format!("{eff_obj}:{eff_slug}");

    let (need_load, need_poll, needs_entry_focus) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let route_changed = s.route_key != route_key;
        if route_changed {
            s.route_key = route_key.clone();
            s.object_id = eff_obj.clone();
            s.slug = eff_slug.clone();
            s.item = None;
            s.dialog = None;
            s.scroll.set_offset(gpui::point(px(0.), px(0.)));
            s.busy = false;
            s.error = None;
            s.needs_entry_focus = true;
        }
        let active_poll =
            (s.install.is_installing || s.install.is_preparing || s.running || s.busy)
                && s.last_poll.elapsed() > Duration::from_millis(650);
        let focus = s.needs_entry_focus;
        (route_changed, active_poll, focus)
    });

    if need_load {
        load_details(eff_obj.clone(), eff_slug.clone(), false);
    } else if need_poll {
        STATE.with(|s| s.borrow_mut().last_poll = Instant::now());
        refresh_live_state();
        window.request_animation_frame();
    }

    let snap = STATE.with(|s| {
        let s = s.borrow();
        (
            s.loading,
            s.item.clone(),
            s.install.clone(),
            s.rom.clone(),
            s.running,
            s.in_library,
            s.busy,
            s.dialog,
            s.dialog_scroll.clone(),
            s.error.clone(),
            s.scroll.clone(),
        )
    });
    let (
        loading,
        item,
        install,
        rom,
        running,
        in_library,
        busy,
        dialog,
        dialog_scroll,
        error,
        scroll,
    ) = snap;

    // Request animation frame while active background work is running
    if install.is_installing || install.is_preparing || running || busy {
        window.request_animation_frame();
    }

    if needs_entry_focus && item.is_some() && dialog.is_none() {
        STATE.with(|s| s.borrow_mut().needs_entry_focus = false);
        let focused_here =
            nav::current_focus_id().is_some_and(|id| id.starts_with("recomp-detail-"));
        if !focused_here {
            nav::request_focus_when_available(PRIMARY_BTN_ID, window);
        }
    }

    let viewport = window.viewport_size();
    let vw = f32::from(viewport.width).max(1.);
    let vh = f32::from(viewport.height).max(1.);

    // X opens the options, B closes what is open
    let mut screen_actions = nav::ScreenActionSet::default();
    if dialog.is_some() {
        screen_actions.press.b = Some(ScreenActionDefinition::Handler(Handler::new(|_, cx| {
            set_dialog(None, cx)
        })));
    } else if item.is_some() {
        screen_actions.press.x = Some(ScreenActionDefinition::Handler(Handler::new(|_, cx| {
            set_dialog(Some(Dialog::Options), cx)
        })));
    }
    nav::screen_actions("recomp-detail-actions", screen_actions);

    if loading && item.is_none() {
        return div()
            .id("recomp-detail-loading")
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(16.))
            .text_color(theme::text_secondary())
            .child(t(
                "Loading game details...",
                "Chargement des détails du jeu...",
            ))
            .into_any_element();
    }

    let Some(item) = item else {
        let retry_obj = eff_obj.clone();
        let retry_slug = eff_slug.clone();
        return Group::vertical(RECOMP_DETAIL_REGION_ID)
            .scope(|| {
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(16.))
                    .px(px(48.))
                    .child(
                        div()
                            .text_size(px(22.))
                            .font_family(crate::marelle::title_font())
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::text())
                            .child(error.unwrap_or_else(|| {
                                t("Port not found", "Recompilation introuvable").into()
                            })),
                    )
                    .child(filter_panel::button(
                        RETRY_BTN_ID,
                        t("Retry", "Réessayer"),
                        Some("arrows-clockwise"),
                        filter_panel::Tone::Main,
                        false,
                        FocusOverrides::new(),
                        Handler::new(move |_, _| {
                            load_details(retry_obj.clone(), retry_slug.clone(), true);
                        }),
                    ))
                    .into_any_element()
            })
            .into_any_element();
    };

    let view = View {
        vw,
        page_h: (vh - theme::BOTTOM_BAR_HEIGHT).max(520.),
        item,
        install,
        rom,
        running,
        in_library,
        busy,
    };
    let page = Group::vertical(RECOMP_DETAIL_REGION_ID)
        .scope(|| nav::elements::in_scroll(SCROLL_ID, || view.page(window)));
    let open = dialog.map(|dialog| {
        Layer::new("recomp-detail-dialog-layer")
            .root_region(DIALOG_REGION_ID)
            .initial_focus(match dialog {
                Dialog::Options => OPTIONS_FIRST_ID,
                Dialog::Uninstall | Dialog::Delete => CANCEL_BTN_ID,
            })
            .scope(|| {
                nav::elements::without_region(|| {
                    Group::vertical(DIALOG_REGION_ID).scope(|| match dialog {
                        Dialog::Options => nav::elements::in_scroll(DIALOG_SCROLL_ID, || {
                            filter_panel::panel(
                                "recomp-detail-options-veil",
                                DIALOG_REGION_ID,
                                DIALOG_SCROLL_ID,
                                &dialog_scroll,
                                Handler::new(|_, cx| set_dialog(None, cx)),
                                view.options(),
                                window,
                            )
                        }),
                        _ => view.confirm(dialog == Dialog::Delete),
                    })
                })
            })
    });

    div()
        .relative()
        .size_full()
        .child(
            div()
                .absolute()
                .top(px(-theme::HEADER_HEIGHT))
                .left_0()
                .right_0()
                .bottom_0()
                .child(nav::elements::region_probe(RECOMP_DETAIL_REGION_ID))
                .child(nav::elements::scroll_probe(SCROLL_ID, &scroll))
                .child(
                    div()
                        .id("recomp-detail-page")
                        .relative()
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&scroll)
                        .child(page),
                ),
        )
        .children(open)
        .into_any_element()
}

/// The port as it is drawn this frame.
struct View {
    vw: f32,
    /// The height the picture fills: the window without the bottom bar.
    page_h: f32,
    item: CatalogItem,
    install: recomp::InstallState,
    rom: recomp::RomState,
    running: bool,
    in_library: bool,
    busy: bool,
}

impl View {
    fn update_available(&self) -> bool {
        self.install.installed && has_update(self.install.version.as_deref(), &self.item.version)
    }

    fn working(&self) -> bool {
        self.install.is_installing || self.install.is_preparing
    }

    /// There is something to download for this system.
    fn installable(&self) -> bool {
        let os = hydra_recomp::release::current_os();
        let soon = matches!(self.item.status, Some(RecompStatus::Soon));
        !soon
            && !recomp_withdrawn::is(&self.item)
            && (self.item.systems.is_empty() || self.item.systems.contains(&os))
    }

    /// What going down from the buttons reaches.
    fn first_below(&self) -> String {
        if !self.item.games.is_empty() {
            pack_id(0)
        } else {
            self.first_file_button().into()
        }
    }

    fn first_file_button(&self) -> &'static str {
        if self.install.install_path.is_some() {
            FOLDER_BTN_ID
        } else {
            PROJECT_BTN_ID
        }
    }

    /// The catalog's size, when it gives one.
    fn size(&self) -> Option<String> {
        let label = self.item.size_label.as_deref()?.trim();
        (!label.is_empty()).then(|| words::size(label))
    }

    fn wants_rom(&self) -> bool {
        self.install.installed && self.rom.handles_rom
    }

    fn page(&self, window: &mut Window) -> AnyElement {
        let hero_src = self
            .item
            .hero_url
            .as_deref()
            .or(self.item.cover_url.as_deref())
            .unwrap_or("");
        let hero_w = ((self.vw * window.scale_factor()).round() as u32).max(1280);
        let mut hero = ensure_image(hero_src, hero_w);
        if hero
            .as_ref()
            .is_some_and(|image| empty_art::empty_middle_shown(hero_src, image))
            && let Some(other) = self.item.other_hero_url.as_deref()
        {
            hero = ensure_image(other, hero_w);
        }
        let ground = theme::background();
        let clear = |a| theme::with_alpha(ground, a);
        let backdrop =
            div()
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .h(px(self.page_h))
                .overflow_hidden()
                .children(hero.map(|image| {
                    img(ImageSource::Render(image))
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                }))
                .child(div().absolute().inset_0().bg(linear_gradient(
                    90.,
                    linear_color_stop(clear(0.92), 0.),
                    linear_color_stop(clear(0.), 0.85),
                )))
                .child(div().absolute().inset_0().bg(linear_gradient(
                    180.,
                    linear_color_stop(clear(0.), 0.35),
                    linear_color_stop(ground, 1.),
                )))
                // the header stays readable on a light picture
                .child(div().absolute().top_0().left_0().right_0().h(px(130.)).bg(
                    linear_gradient(
                        180.,
                        linear_color_stop(clear(0.75), 0.),
                        linear_color_stop(clear(0.), 1.),
                    ),
                ));
        let wide = self.vw >= 980.;
        // a withdrawn port has nothing more to tell than its first screen
        let gone = recomp_withdrawn::is(&self.item);
        let first = div()
            .relative()
            .w_full()
            .min_h(px(self.page_h))
            .px(px(SIDE))
            .pt(px(theme::HEADER_HEIGHT + 20.))
            .pb(px(38.))
            .flex()
            .gap(px(40.))
            .map(|d| {
                if wide {
                    d.items_end().justify_between()
                } else {
                    d.flex_col().justify_end()
                }
            })
            // the buttons' region is the whole first screen: going back up to
            // them shows all of it
            .child(nav::elements::region_probe(ACTIONS_REGION_ID))
            .child(self.headline())
            .when(!gone, |d| d.child(self.numbers(wide)));
        div()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .child(backdrop)
            .child(first)
            .when(!gone || self.install.installed, |d| {
                d.child(self.below(wide))
            })
            .into_any_element()
    }

    fn headline(&self) -> gpui::Div {
        let item = &self.item;
        let quiet = theme::with_alpha(hex(marelle::SINK), 0.86);
        let mut tags = vec![marelle::tag(
            "Recomp",
            hex(marelle::LILAC),
            hex(marelle::ON_ACCENT),
            14.,
        )];
        let mut add = |text: String| tags.push(marelle::tag(text, quiet, theme::text(), 14.));
        if let Some(console) = &item.origin_name {
            add(console.clone());
        }
        if self.install.installed {
            add(t("Installed", "Installé").into());
        } else if !recomp_withdrawn::is(item) && hydra_recomp::query::is_easy_setup(item) {
            add(t("Easy setup", "Configuration facile").into());
        }
        if !self.install.installed
            && let Some((label, _)) = words::badge(item, false, false)
        {
            add(label.into());
        }
        let size = match item.name.chars().count() {
            0..=14 => 84.,
            15..=24 => 62.,
            _ => 48.,
        };
        let gone = recomp_withdrawn::is(item).then(|| recomp_withdrawn::note().to_string());
        let text = gone
            .or_else(|| item.blurb.clone())
            .or_else(|| item.status_note.clone())
            .unwrap_or_else(|| {
                t(
                    "A native PC port. You bring your own copy of the game.",
                    "Un portage natif pour PC. Vous apportez votre propre copie du jeu.",
                )
                .into()
            });
        let missing_rom = self.wants_rom() && !self.rom.is_ready && self.rom.rom_path.is_none();
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(div().flex().flex_wrap().gap(px(8.)).children(tags))
            .child(marelle::title(item.name.clone(), size).pt(px(14.)))
            .child(
                div()
                    .pt(px(12.))
                    .max_w(px(640.))
                    .text_size(px(18.))
                    .line_height(px(25.))
                    .text_color(theme::text())
                    .line_clamp(3)
                    .child(text),
            )
            .when(missing_rom, |d| {
                d.child(
                    div()
                        .pt(px(10.))
                        .text_size(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(marelle::PEACH))
                        .child(t(
                            "Your copy of the game is missing: choose the ROM to play.",
                            "Il manque votre copie du jeu : choisissez la ROM pour jouer.",
                        )),
                )
            })
            .child(self.actions())
    }

    fn actions(&self) -> AnyElement {
        let up = FocusOverrides::new()
            .with(
                FocusDirection::Up,
                FocusOverrideTarget::item(
                    crate::big_picture::layout::header::HEADER_BACK_BUTTON_ID,
                ),
            )
            .with(
                FocusDirection::Down,
                FocusOverrideTarget::item(self.first_below()),
            );
        Group::horizontal(ACTIONS_REGION_ID)
            .navigation_overrides(up)
            .scope(|| {
                filter_panel::start_order();
                let mut buttons = vec![self.main_button()];
                if !self.install.installed || self.wants_rom() {
                    let (item, rom, install) =
                        (self.item.clone(), self.rom.clone(), self.install.clone());
                    buttons.push(quiet_button(
                        LOCATE_BTN_ID,
                        self.locate_label(),
                        "folder-open",
                        Handler::new(move |_, cx| {
                            action_locate(item.clone(), rom.clone(), install.clone(), cx)
                        }),
                    ));
                }
                if self.install.installed && self.item.mods.is_some() {
                    let path = format!("/mods/{}", self.item.slug);
                    buttons.push(quiet_button(
                        "recomp-detail-mods",
                        "Mods",
                        "puzzle-piece",
                        Handler::new(move |_, cx| {
                            crate::big_picture::navigate(&path, cx);
                        }),
                    ));
                }
                if !self.item.games.is_empty() {
                    let count = self.item.games.len();
                    buttons.push(quiet_button(
                        "recomp-detail-packs",
                        if count == 1 {
                            t("1 game", "1 jeu").to_string()
                        } else {
                            format!("{count} {}", t("games", "jeux"))
                        },
                        "squares-four",
                        Handler::new(|window, _| {
                            nav::set_focus(&pack_id(0), window);
                        }),
                    ));
                }
                buttons.push(quiet_button(
                    OPTIONS_BTN_ID,
                    "Options",
                    "dots-three-vertical-bold",
                    Handler::new(|_, cx| set_dialog(Some(Dialog::Options), cx)),
                ));
                div()
                    .relative()
                    .pt(px(26.))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(13.))
                    .children(buttons)
                    .into_any_element()
            })
    }

    fn locate_label(&self) -> &'static str {
        if !self.wants_rom() {
            t("I already have it", "J'ai déjà le jeu")
        } else if self.rom.is_folder {
            t("Choose the game folder", "Choisir le dossier du jeu")
        } else if self.rom.rom_path.is_some() {
            t("Change the ROM", "Changer la ROM")
        } else {
            t("Choose the ROM", "Choisir la ROM")
        }
    }

    fn main_button(&self) -> AnyElement {
        use filter_panel::Tone;
        let (label, glyph, tone): (String, &str, Tone) = if self.running {
            (
                t("Close the game", "Fermer le jeu").into(),
                "x",
                Tone::Danger,
            )
        } else if self.install.is_installing {
            (
                t("Installing…", "Installation…").into(),
                "download-simple",
                Tone::Quiet,
            )
        } else if self.install.is_preparing {
            (
                t("Preparing…", "Préparation…").into(),
                "download-simple",
                Tone::Quiet,
            )
        } else if self.update_available() {
            (
                format!(
                    "{} {}",
                    t("Update to", "Mettre à jour en"),
                    self.item.version
                ),
                "arrows-clockwise",
                Tone::Main,
            )
        } else if self.install.installed {
            (t("Play", "Jouer").into(), "play", Tone::Main)
        } else if !self.installable() {
            let soon = matches!(self.item.status, Some(RecompStatus::Soon));
            (
                if recomp_withdrawn::is(&self.item) {
                    t("No longer available", "Plus disponible").into()
                } else if soon {
                    t("Coming soon", "Bientôt disponible").into()
                } else {
                    t("Not for this system", "Pas pour ce système").into()
                },
                "clock",
                Tone::Quiet,
            )
        } else {
            let size = self.size();
            (
                match size {
                    Some(size) => format!("{}, {size}", t("Install", "Installer")),
                    None => t("Install", "Installer").into(),
                },
                "download-simple",
                Tone::Main,
            )
        };
        let item = self.item.clone();
        let idle = !self.working() && !self.busy;
        let download = self.update_available() || !self.install.installed;
        let (running, installable) = (self.running, self.installable());
        filter_panel::button(
            PRIMARY_BTN_ID,
            label,
            Some(glyph),
            tone,
            false,
            FocusOverrides::new(),
            Handler::new(move |_, cx| {
                if running {
                    action_close(item.clone(), cx);
                } else if idle && download && installable {
                    action_install(item.clone(), cx);
                } else if idle && !download {
                    action_play(item.clone(), None, cx);
                }
            }),
        )
    }

    /// The catalog's numbers, at the right of the first screen.
    fn numbers(&self, wide: bool) -> gpui::Div {
        let item = &self.item;
        let mut rows = Vec::new();
        if !item.version.is_empty() && item.version != "latest" {
            rows.push(fact(
                "Version",
                item.version.trim_start_matches('v').to_string(),
            ));
        }
        if let Some(date) = words::date(&item.released_at) {
            rows.push(fact(t("Released", "Publiée le"), date));
        }
        if item.stars > 0 {
            rows.push(fact(
                t("GitHub stars", "Étoiles GitHub"),
                words::count(item.stars),
            ));
        }
        if let Some(size) = self.size() {
            rows.push(fact(t("Size", "Taille"), size));
        }
        panel()
            .flex_none()
            .map(|d| if wide { d.w(px(347.)) } else { d.w_full() })
            .pb(px(14.))
            .when(item.downloads > 0, |d| {
                d.child(
                    marelle::title(words::count(item.downloads), 38.)
                        .text_color(theme::accent_teal()),
                )
                .child(
                    div()
                        .pb(px(12.))
                        .text_size(px(16.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text())
                        .child(t("downloads", "téléchargements")),
                )
            })
            .children(rows)
    }

    /// Under the first screen: the pack's games, the facts, the files.
    fn below(&self, wide: bool) -> gpui::Div {
        let item = &self.item;
        let left = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(28.))
            .when(!item.games.is_empty(), |d| d.child(self.pack_games()))
            .when(!recomp_withdrawn::is(item), |d| d.child(self.about()));
        div()
            .relative()
            .w_full()
            .px(px(SIDE))
            .pt(px(22.))
            .pb(px(48.))
            .flex()
            .gap(px(32.))
            .map(|d| if wide { d.items_start() } else { d.flex_col() })
            .child(left)
            .child(self.files(wide))
    }

    fn pack_games(&self) -> gpui::Div {
        let playable = self.install.installed && !self.running && !self.working();
        let rows = self.item.games.iter().enumerate().map(|(i, game)| {
            let id = pack_id(i);
            let focused = nav::is_focus_visible(&id);
            let pointer = nav::pointer_events();
            let item = self.item.clone();
            let game_id = game.id.clone();
            let mut overrides = FocusOverrides::new().with(
                FocusDirection::Right,
                FocusOverrideTarget::item(self.first_file_button()),
            );
            if i == 0 {
                overrides = overrides.with(
                    FocusDirection::Up,
                    FocusOverrideTarget::item(PRIMARY_BTN_ID),
                );
            }
            FocusItem::new(id.clone())
                .label(game.name.clone())
                .navigation_overrides(overrides)
                .on_click(Handler::new(move |_, cx| {
                    if playable {
                        action_play(item.clone(), Some(game_id.clone()), cx);
                    } else {
                        toast_msg(
                            ToastType::Error,
                            item.name.clone(),
                            t(
                                "Install the pack first to play its games.",
                                "Installez d'abord le pack pour jouer à ses jeux.",
                            ),
                            cx,
                        );
                    }
                }))
                .accept_mouse_in_gamepad_mode()
                .wrap(
                    div()
                        .id(SharedString::from(id))
                        .relative()
                        .w_full()
                        .h(px(66.))
                        .px(px(20.))
                        .rounded(px(16.))
                        .bg(hex(marelle::PANEL))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(16.))
                        .when(pointer, |d| {
                            d.cursor_pointer().hover(|s| s.bg(hex(marelle::RAISED)))
                        })
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(px(17.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text())
                                .child(game.name.clone()),
                        )
                        .children(
                            self.install
                                .installed
                                .then(|| icon("play", 20., theme::accent_teal())),
                        )
                        .when(focused, |d| d.child(filter_panel::ring(16.))),
                )
                .into_any_element()
        });
        let rows: Vec<AnyElement> = rows.collect();
        div()
            .flex()
            .flex_col()
            .gap(px(13.))
            .child(
                marelle::title(t("The games in this pack", "Les jeux de ce pack"), 28.).pb(px(4.)),
            )
            .children(rows)
    }

    fn about(&self) -> gpui::Div {
        let item = &self.item;
        let mut rows = vec![fact(
            t("Original game", "Jeu d'origine"),
            item.game_title.clone(),
        )];
        if let Some(console) = &item.origin_name {
            rows.push(fact("Console", console.clone()));
        }
        if !item.author.is_empty() {
            rows.push(fact(t("Made by", "Réalisé par"), item.author.clone()));
        }
        if let Some(genre) = &item.genre {
            rows.push(fact("Genre", words::genre(genre)));
        }
        if !item.systems.is_empty() {
            let systems = item.systems.iter().map(|os| match os {
                RecompOs::Windows => "Windows",
                RecompOs::Linux => "Linux",
                RecompOs::Macos => "macOS",
            });
            rows.push(fact(
                t("Runs on", "Fonctionne sur"),
                systems.collect::<Vec<_>>().join(", "),
            ));
        }
        if item.handheld.as_ref().is_some_and(|h| h.ok) {
            rows.push(fact(
                t("Handhelds", "Console portable"),
                t("Runs very well", "Tourne très bien"),
            ));
        }
        let features = item.feature_ids.iter().map(|id| {
            marelle::tag(
                crate::pages::recomp_catalog::feature_name(*id),
                hex(marelle::PANEL),
                theme::text(),
                15.,
            )
        });
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(marelle::title(t("About the game", "À propos du jeu"), 28.))
            .when(!item.feature_ids.is_empty(), |d| {
                d.child(div().flex().flex_wrap().gap(px(9.)).children(features))
            })
            .child(panel().py(px(12.)).children(rows))
    }

    /// What the player brings, and where the port is.
    fn files(&self, wide: bool) -> gpui::Div {
        let needs = self.item.needs.as_deref().map_or_else(
            || t("Nothing else is needed.", "Rien d'autre n'est nécessaire.").to_string(),
            words::needs,
        );
        let line = |head: &'static str, text: String| {
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(14.5))
                        .text_color(theme::text_secondary())
                        .child(head),
                )
                .child(
                    div()
                        .text_size(px(16.5))
                        .line_height(px(23.))
                        .text_color(theme::text())
                        .child(text),
                )
        };
        let mut around = FocusOverrides::new().with(
            FocusDirection::Up,
            FocusOverrideTarget::item(PRIMARY_BTN_ID),
        );
        if !self.item.games.is_empty() {
            around = around.with(FocusDirection::Left, FocusOverrideTarget::item(pack_id(0)));
        }
        let buttons = Group::horizontal(FILES_REGION_ID)
            .navigation_overrides(around)
            .scope(|| {
                filter_panel::start_order();
                let mut buttons = Vec::new();
                if let Some(path) = self.install.install_path.clone() {
                    buttons.push(quiet_button(
                        FOLDER_BTN_ID,
                        t("Open the folder", "Ouvrir le dossier"),
                        "folder-open",
                        Handler::new(move |_, _| crate::game::reveal(std::path::Path::new(&path))),
                    ));
                }
                if let Some(page) = self.item.page_url() {
                    buttons.push(quiet_button(
                        PROJECT_BTN_ID,
                        t("Project page", "Page du projet"),
                        "arrow-square-out",
                        Handler::new(move |_, _| crate::services::checkout::open_external(&page)),
                    ));
                }
                div()
                    .relative()
                    .pt(px(4.))
                    .flex()
                    .flex_wrap()
                    .gap(px(12.))
                    .child(nav::elements::region_probe(FILES_REGION_ID))
                    .children(buttons)
                    .into_any_element()
            });
        panel()
            .flex_none()
            .map(|d| if wide { d.w(px(430.)) } else { d.w_full() })
            .gap(px(16.))
            .child(marelle::title(
                if recomp_withdrawn::is(&self.item) {
                    t("Your copy", "Votre copie")
                } else {
                    t("What you need", "Ce qu'il vous faut")
                },
                24.,
            ))
            .when(!recomp_withdrawn::is(&self.item), |d| {
                d.child(line(t("Your files", "Vos fichiers"), needs))
            })
            .when(self.item.own_launcher, |d| {
                d.child(line(
                    t("Its launcher", "Son lanceur"),
                    words::own_launcher().to_string(),
                ))
            })
            .children(
                self.item
                    .update_for(self.install.version.as_deref())
                    .filter(|_| self.item.own_launcher && self.install.installed)
                    .map(|latest| {
                        let built = self.install.version.as_deref().unwrap_or_default();
                        line(
                            t("Update", "Mise à jour"),
                            words::launcher_update(built, latest),
                        )
                    }),
            )
            .children(
                self.rom
                    .rom_path
                    .as_deref()
                    .filter(|_| self.wants_rom())
                    .map(|path| {
                        let name = std::path::Path::new(path)
                            .file_name()
                            .map_or_else(|| path.into(), |n| n.to_string_lossy().into_owned());
                        line(t("Chosen ROM", "ROM choisie"), name)
                    }),
            )
            .children(
                self.install
                    .install_path
                    .clone()
                    .map(|path| line(t("Installed in", "Installé dans"), path)),
            )
            .child(buttons)
    }

    fn options(&self) -> Vec<AnyElement> {
        let row = |id: &str, glyph: &str, title: &'static str, value: String, handler: Handler| {
            filter_panel::row(
                id,
                glyph,
                title,
                value,
                false,
                false,
                FocusOverrides::new(),
                handler,
            )
        };
        let page = self.item.page_url();
        let (object_id, slug) = (self.item.object_id.clone(), self.item.slug.clone());
        let mut rows = vec![
            filter_panel::title("Options").into_any_element(),
            row(
                OPTIONS_FIRST_ID,
                "arrow-square-out",
                t("Project page", "Page du projet"),
                self.item.repo.clone(),
                Handler::new(move |_, cx| {
                    if let Some(page) = &page {
                        crate::services::checkout::open_external(page);
                    }
                    set_dialog(None, cx);
                }),
            ),
            row(
                "recomp-detail-opt-refresh",
                "arrows-clockwise",
                t("Refresh the details", "Actualiser les infos"),
                String::new(),
                Handler::new(move |_, cx| {
                    load_details(object_id.clone(), slug.clone(), true);
                    set_dialog(None, cx);
                }),
            ),
        ];
        let still = !self.running && !self.working();
        if !self.in_library {
            let item = self.item.clone();
            rows.push(row(
                "recomp-detail-opt-library",
                "plus",
                t("Add to the library", "Ajouter à la bibliothèque"),
                String::new(),
                Handler::new(move |_, cx| {
                    action_add_to_library(item.clone());
                    set_dialog(None, cx);
                }),
            ));
        }
        if self.install.installed && still {
            rows.push(row(
                "recomp-detail-opt-uninstall",
                "trash",
                if self.install.linked {
                    t("Unlink the folder", "Ne plus relier le dossier")
                } else {
                    t("Uninstall", "Désinstaller")
                },
                String::new(),
                Handler::new(|_, cx| set_dialog(Some(Dialog::Uninstall), cx)),
            ));
        }
        if self.in_library && still {
            rows.push(row(
                "recomp-detail-opt-delete",
                "trash",
                t("Remove from the library", "Retirer de la bibliothèque"),
                if self.install.installed && !self.install.linked {
                    t("Uninstalls it too", "Le désinstalle aussi").into()
                } else {
                    String::new()
                },
                Handler::new(|_, cx| set_dialog(Some(Dialog::Delete), cx)),
            ));
        }
        rows.push(
            div()
                .pt(px(8.))
                .child(filter_panel::button(
                    "recomp-detail-opt-close",
                    t("Close", "Fermer"),
                    None,
                    filter_panel::Tone::Main,
                    true,
                    FocusOverrides::new(),
                    Handler::new(|_, cx| set_dialog(None, cx)),
                ))
                .into_any_element(),
        );
        rows
    }

    /// The question before anything is taken away.
    fn confirm(&self, from_library: bool) -> AnyElement {
        let name = &self.item.name;
        let head = if from_library {
            if crate::marelle::french() {
                format!("Retirer {name} de la bibliothèque ?")
            } else {
                format!("Remove {name} from the library?")
            }
        } else {
            format!("{} {name} ?", t("Uninstall", "Désinstaller"))
        };
        let text: String = match &self.install.install_path {
            Some(_) if self.install.linked => t(
                "The app forgets this folder. Its files stay where they are.",
                "L'application oublie ce dossier. Ses fichiers restent en place.",
            )
            .into(),
            Some(path) => format!(
                "{} {path}",
                t(
                    "This folder is deleted, with the saves and mods inside it:",
                    "Ce dossier sera supprimé, avec les sauvegardes et les mods qu'il contient :",
                )
            ),
            None => t(
                "You can add it again from the catalog.",
                "Vous pourrez l'ajouter de nouveau depuis le catalogue.",
            )
            .into(),
        };
        let item = self.item.clone();
        let installed = self.install.installed;
        let go = if from_library {
            t("Remove", "Retirer")
        } else if self.install.linked {
            t("Unlink", "Ne plus relier")
        } else {
            t("Uninstall", "Désinstaller")
        };
        let buttons = Group::horizontal("recomp-detail-confirm-region").scope(|| {
            filter_panel::start_order();
            div()
                .relative()
                .pt(px(10.))
                .flex()
                .gap(px(13.))
                .child(nav::elements::region_probe("recomp-detail-confirm-region"))
                .child(quiet_button(
                    CANCEL_BTN_ID,
                    t("Cancel", "Annuler"),
                    "x",
                    Handler::new(|_, cx| set_dialog(None, cx)),
                ))
                .child(filter_panel::button(
                    "recomp-detail-confirm",
                    go,
                    Some("trash"),
                    filter_panel::Tone::Danger,
                    false,
                    FocusOverrides::new(),
                    Handler::new(move |_, cx| {
                        if from_library {
                            action_delete_game(item.clone(), installed, cx);
                        } else {
                            action_uninstall(item.clone(), cx);
                        }
                    }),
                ))
                .into_any_element()
        });
        filter_panel::veil(
            "recomp-detail-confirm-veil",
            Handler::new(|_, cx| set_dialog(None, cx)),
            div()
                .id("recomp-detail-confirm-box")
                .m_auto()
                .relative()
                .w(px(540.))
                .p(px(30.))
                .rounded(px(20.))
                .bg(hex(marelle::PANEL))
                .flex()
                .flex_col()
                .gap(px(12.))
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(nav::elements::region_probe(DIALOG_REGION_ID))
                .child(marelle::title(head, 26.))
                .child(
                    div()
                        .text_size(px(16.5))
                        .line_height(px(24.))
                        .text_color(theme::text_secondary())
                        .child(text),
                )
                .child(buttons),
        )
    }
}

fn pack_id(index: usize) -> String {
    format!("recomp-detail-pack-{index}")
}
