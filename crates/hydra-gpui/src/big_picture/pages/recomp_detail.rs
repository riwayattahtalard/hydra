//! Dev-OS fork: Big Picture RecompLauncher game details page (`/recompilation/:objectId/:slug`).
//!
//! Styled after the RecompLauncher Big Picture screenshots with a full-bleed
//! hero backdrop, left actions/features/"À propos du jeu" column, and a properly
//! constrained right-hand frosted glass metadata card (never clipped at the right
//! viewport edge).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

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
use hydra_recomp::filters::has_update;
use hydra_recomp::model::CatalogItem;

use crate::big_picture::components::icon;
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group},
};
use crate::big_picture::theme;
use crate::theme::{hex, rgba8, white};

const BACKDROP_FADE: f32 = 1.;
const PRIMARY_BTN_ID: &str = "recomp-detail-primary";
const LOCATE_BTN_ID: &str = "recomp-detail-locate";
const FOLDER_BTN_ID: &str = "recomp-detail-folder";
const LIBRARY_BTN_ID: &str = "recomp-detail-library";
const OPTIONS_BTN_ID: &str = "recomp-detail-options";
const RETRY_BTN_ID: &str = "recomp-detail-retry";
const SCROLL_ID: &str = "recomp-detail-scroll";

fn fr() -> bool {
    crate::app::i18n().language().starts_with("fr")
}

fn t(en: &'static str, fr_text: &'static str) -> &'static str {
    if fr() { fr_text } else { en }
}

fn format_count(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        let k = n as f64 / 1_000.0;
        if k >= 10.0 {
            format!("{}K", k.round() as u64)
        } else {
            format!("{k:.1}K")
        }
    } else {
        n.to_string()
    }
}

fn format_release_date(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "—".into();
    }
    let date_part = trimmed.split('T').next().unwrap_or(trimmed);
    if let Ok(date) = chrono::NaiveDate::parse_from_str(date_part, "%Y-%m-%d") {
        let month = match date.month0() {
            0 => {
                if fr() {
                    "janv."
                } else {
                    "Jan"
                }
            }
            1 => {
                if fr() {
                    "févr."
                } else {
                    "Feb"
                }
            }
            2 => {
                if fr() {
                    "mars"
                } else {
                    "Mar"
                }
            }
            3 => {
                if fr() {
                    "avr."
                } else {
                    "Apr"
                }
            }
            4 => {
                if fr() {
                    "mai"
                } else {
                    "May"
                }
            }
            5 => {
                if fr() {
                    "juin"
                } else {
                    "Jun"
                }
            }
            6 => {
                if fr() {
                    "juil."
                } else {
                    "Jul"
                }
            }
            7 => {
                if fr() {
                    "août"
                } else {
                    "Aug"
                }
            }
            8 => {
                if fr() {
                    "sept."
                } else {
                    "Sep"
                }
            }
            9 => {
                if fr() {
                    "oct."
                } else {
                    "Oct"
                }
            }
            10 => {
                if fr() {
                    "nov."
                } else {
                    "Nov"
                }
            }
            _ => {
                if fr() {
                    "déc."
                } else {
                    "Dec"
                }
            }
        };
        use chrono::Datelike;
        if fr() {
            return format!("{} {} {}", date.day(), month, date.year());
        }
        return format!("{} {}, {}", month, date.day(), date.year());
    }
    trimmed.to_string()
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
    options_open: bool,
    delete_confirm_open: bool,
    packs_expanded: bool,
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
            options_open: false,
            delete_confirm_open: false,
            packs_expanded: false,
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

        let missing_error = if item.is_none() {
            Some(
                t(
                    "Could not find this recompilation port in the catalog.",
                    "Impossible de trouver cette recompilation dans le catalogue.",
                )
                .to_string(),
            )
        } else {
            None
        };

        crate::ui_thread::invoke(move |cx| {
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

fn add_catalog_item_to_library(
    db: &hydra_db::Db,
    api: &hydra_core::api::HydraApi,
    item: &CatalogItem,
) {
    let key = hydra_db::keys::game("launchbox", &item.object_id);
    let _ = hydra_core::library_actions::add_to_library(
        db,
        api,
        "launchbox",
        &item.object_id,
        &item.name,
        item.origin_name.as_deref(),
    );
    let _ = hydra_core::library_actions::update_game_record(db, &key, |game| {
        game.insert("title".into(), serde_json::json!(item.name));
        game.insert(
            "platform".into(),
            serde_json::json!(item.origin_name.as_deref().unwrap_or("Recomp")),
        );
        if let Some(url) = &item.icon_url {
            game.insert("iconUrl".into(), serde_json::json!(url));
        }
        if let Some(url) = item.cover_url.as_ref().or(item.hero_url.as_ref()) {
            game.insert("coverImageUrl".into(), serde_json::json!(url));
            game.insert("libraryImageUrl".into(), serde_json::json!(url));
        }
        if let Some(url) = item.hero_url.as_ref().or(item.cover_url.as_ref()) {
            game.insert("libraryHeroImageUrl".into(), serde_json::json!(url));
        }
        game.insert("recompCatalogSlug".into(), serde_json::json!(item.slug));
    });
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
                        "{}: {reason}",
                        t("Installation failed", "Échec de l'installation")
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
                        "Game files or ROM required — click Locate installation.",
                        "ROM ou dossier de jeu requis — cliquez sur Localiser l'installation.",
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

        // Otherwise link an existing local port folder cleanly
        if path.is_dir() {
            let exe = recomp::find_executable(&path, &item.name, None);
            let marker = recomp::Marker {
                slug: item.slug.clone(),
                object_id: item.object_id.clone(),
                version: item.version.clone(),
                asset_name: "local".into(),
                executable_path: exe.as_ref().map(|p| p.to_string_lossy().into_owned()),
                installed_at: hydra_core::library_actions::now_iso(),
                name: Some(item.name.clone()),
                icon_url: Some(item.icon_url.clone()),
            };
            let _ = recomp::write_marker(&path, &marker);
            let _ = h.db.put_in(
                hydra_db::keys::RECOMPILATION_INSTALLS,
                &item.slug,
                &path_str,
            );
            add_catalog_item_to_library(&h.db, &h.api, &item);
            recomp::add_disc(&h.db, &r, &path, &item.name, item.icon_url.as_deref());
            crate::ui_thread::invoke(move |cx| {
                crate::big_picture::library::reload(cx);
                crate::shell::reload_library(cx);
                toast_msg(
                    ToastType::Success,
                    item.name,
                    t(
                        "Installation folder linked!",
                        "Dossier d'installation lié !",
                    ),
                    cx,
                );
                refresh_live_state();
            });
        }
    });
}

fn action_toggle_library(item: CatalogItem, in_library: bool, _cx: &mut App) {
    let h = crate::pages::recompilation::handles();
    let item_clone = item.clone();
    std::thread::spawn(move || {
        if in_library {
            let _ = hydra_core::library_actions::remove_from_library(
                &h.db,
                &h.api,
                "launchbox",
                &item_clone.object_id,
            );
        } else {
            add_catalog_item_to_library(&h.db, &h.api, &item_clone);
        }
        crate::ui_thread::invoke(move |cx| {
            crate::big_picture::library::reload(cx);
            crate::shell::reload_library(cx);
            toast_msg(
                ToastType::Success,
                item_clone.name,
                if in_library {
                    t("Removed from library", "Retiré de la bibliothèque")
                } else {
                    t("Added to library", "Ajouté à la bibliothèque")
                },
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
        s.options_open = false;
        s.delete_confirm_open = false;
        s.busy = true;
    });
    notify_bp(cx);

    let db = crate::app::db();
    let downloads = crate::pages::recompilation::downloads_path();
    std::thread::spawn(move || {
        let res = recomp::uninstall(&db, &r, &downloads);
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
        s.options_open = false;
        s.delete_confirm_open = false;
        s.busy = true;
    });
    notify_bp(cx);

    let h = crate::pages::recompilation::handles();
    let downloads = crate::pages::recompilation::downloads_path();
    std::thread::spawn(move || {
        if installed {
            let _ = recomp::uninstall(&h.db, &r, &downloads);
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

fn keycap(label: &'static str, bg: gpui::Rgba, fg: gpui::Rgba) -> gpui::Div {
    div()
        .min_w(px(22.))
        .h(px(22.))
        .px(px(6.))
        .rounded_full()
        .bg(bg)
        .text_color(fg)
        .text_size(px(12.))
        .font_weight(FontWeight::BOLD)
        .flex()
        .items_center()
        .justify_center()
        .child(label)
}

fn focus_pill_button(
    id: impl Into<String>,
    label: impl Into<SharedString>,
    leading: Option<AnyElement>,
    bg: gpui::Rgba,
    fg: gpui::Rgba,
    border: gpui::Rgba,
    overrides: FocusOverrides,
    handler: Handler,
) -> AnyElement {
    let focus_id = id.into();
    let focused = nav::is_focus_visible(&focus_id);
    let pointer = nav::pointer_events();
    let label: SharedString = label.into();

    FocusItem::new(focus_id.clone())
        .label(label.to_string())
        .on_click(handler.clone())
        .accept_mouse_in_gamepad_mode()
        .navigation_overrides(overrides)
        .wrap(
            div()
                .id(SharedString::from(focus_id))
                .relative()
                .h(px(48.))
                .px(px(20.))
                .rounded(px(14.))
                .bg(bg)
                .border(px(if focused { 3. } else { 1. }))
                .border_color(if focused { theme::ring() } else { border })
                .text_color(fg)
                .flex()
                .items_center()
                .gap(px(10.))
                .whitespace_nowrap()
                .when(pointer, |d| d.cursor_pointer().hover(|s| s.opacity(0.92)))
                .children(leading)
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(label),
                ),
        )
        .into_any_element()
}

fn meta_row(label: &'static str, value: impl Into<SharedString>, last: bool) -> gpui::Div {
    div()
        .w_full()
        .px(px(20.))
        .py(px(13.))
        .when(!last, |d| d.border_b_1().border_color(white(0.08)))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .child(
            div()
                .text_size(px(13.))
                .text_color(theme::text_secondary())
                .whitespace_nowrap()
                .child(label),
        )
        .child(
            div()
                .min_w_0()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::text())
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .child(value.into()),
        )
}

fn about_field(label: &'static str, value: impl Into<SharedString>) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .min_w_0()
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme::text_secondary())
                .child(label),
        )
        .child(
            div()
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::text())
                .overflow_hidden()
                .text_ellipsis()
                .child(value.into()),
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
            s.options_open = false;
            s.delete_confirm_open = false;
            s.packs_expanded = false;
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
            s.options_open,
            s.delete_confirm_open,
            s.packs_expanded,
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
        options_open,
        delete_confirm_open,
        packs_expanded,
        error,
        scroll,
    ) = snap;

    // Request animation frame while active background work is running
    if install.is_installing || install.is_preparing || running || busy {
        window.request_animation_frame();
    }

    if needs_entry_focus && item.is_some() && !options_open && !delete_confirm_open {
        STATE.with(|s| s.borrow_mut().needs_entry_focus = false);
        let focused_here =
            nav::current_focus_id().is_some_and(|id| id.starts_with("recomp-detail-"));
        if !focused_here {
            nav::set_focus(PRIMARY_BTN_ID, window);
        }
    }

    let viewport = window.viewport_size();
    let vw = f32::from(viewport.width).max(1.);
    let vh = f32::from(viewport.height).max(1.);

    // X button opens Options drawer
    let mut screen_actions = nav::ScreenActionSet::default();
    screen_actions.press.x = Some(ScreenActionDefinition::Handler(Handler::new(|_, cx| {
        STATE.with(|s| s.borrow_mut().options_open = !s.borrow().options_open);
        notify_bp(cx);
    })));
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
                    .child(focus_pill_button(
                        RETRY_BTN_ID,
                        t("Retry", "Réessayer"),
                        None,
                        theme::primary(),
                        theme::background(),
                        theme::primary(),
                        FocusOverrides::new(),
                        Handler::new(move |_, _| {
                            load_details(retry_obj.clone(), retry_slug.clone(), true);
                        }),
                    ))
                    .into_any_element()
            })
            .into_any_element();
    };

    // Preload hero, cover, icon, logo artwork
    let hero_src = item
        .hero_url
        .as_deref()
        .or(item.cover_url.as_deref())
        .unwrap_or("");
    let hero_img = ensure_image(
        hero_src,
        ((vw * window.scale_factor()).round() as u32).max(1280),
    );
    let logo_img = item.logo_url.as_deref().and_then(|u| ensure_image(u, 640));
    let icon_img = item.icon_url.as_deref().and_then(|u| ensure_image(u, 128));

    let hero_h = (vh * 0.85).max(520.);
    let backdrop = div()
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(px(hero_h))
        .overflow_hidden()
        .opacity(BACKDROP_FADE)
        .children(hero_img.map(|image| {
            img(ImageSource::Render(image))
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ObjectFit::Cover)
        }))
        // Horizontal scrim so left headline & right glass card both pop cleanly
        .child(div().absolute().inset_0().bg(linear_gradient(
            90.,
            linear_color_stop(theme::with_alpha(theme::background(), 0.94), 0.),
            linear_color_stop(theme::with_alpha(theme::background(), 0.42), 1.),
        )))
        // Vertical fade to deep slate ground
        .child(div().absolute().inset_0().bg(linear_gradient(
            180.,
            linear_color_stop(theme::with_alpha(theme::background(), 0.35), 0.),
            linear_color_stop(theme::background(), 1.),
        )));

    let update_available =
        install.installed && has_update(install.version.as_deref(), &item.version);
    let current_os = hydra_recomp::release::current_os();
    let supports_this_os = item.systems.is_empty() || item.systems.contains(&current_os);
    let is_soon = matches!(item.status, Some(hydra_recomp::filters::RecompStatus::Soon));

    let (primary_label, primary_bg, primary_fg): (String, gpui::Rgba, gpui::Rgba) = if running {
        (
            t("Close game", "Fermer le jeu").into(),
            hex(0xef4444),
            theme::text(),
        )
    } else if install.is_installing {
        (
            t("Installing...", "Installation...").into(),
            theme::accent_teal(),
            theme::background(),
        )
    } else if install.is_preparing {
        (
            t("Preparing...", "Préparation...").into(),
            theme::accent_teal(),
            theme::background(),
        )
    } else if update_available {
        (
            format!("{} · v{}", t("Update", "Mettre à jour"), item.version),
            theme::accent_teal(),
            theme::background(),
        )
    } else if install.installed {
        (
            t("Play", "Jouer").into(),
            theme::accent_coral(),
            theme::background(),
        )
    } else if is_soon || !supports_this_os {
        (
            t("Coming soon", "Bientôt disponible").into(),
            theme::glass_strong(),
            theme::text_secondary(),
        )
    } else {
        (
            format!(
                "{} · {}",
                t("Install", "Installer"),
                format_count(item.downloads)
            ),
            theme::accent_coral(),
            theme::background(),
        )
    };

    let primary_handler = {
        let item = item.clone();
        Handler::new(move |_, cx| {
            if running {
                action_close(item.clone(), cx);
            } else if install.is_installing || install.is_preparing || busy {
                // active job
            } else if update_available || !install.installed {
                if !is_soon && supports_this_os {
                    action_install(item.clone(), cx);
                }
            } else {
                action_play(item.clone(), None, cx);
            }
        })
    };

    let locate_label = if install.installed && rom.handles_rom {
        if rom.is_folder {
            t("Locate game dump", "Dossier du jeu")
        } else {
            t("Choose ROM", "Choisir la ROM")
        }
    } else {
        t("Locate installation", "Localiser l'installation")
    };
    let locate_handler = {
        let item = item.clone();
        let rom = rom.clone();
        let install = install.clone();
        Handler::new(move |_, cx| {
            action_locate(item.clone(), rom.clone(), install.clone(), cx);
        })
    };

    let folder_handler = {
        let install_path = install.install_path.clone();
        Handler::new(move |_, _| {
            if let Some(p) = &install_path {
                crate::game::reveal(std::path::Path::new(p));
            }
        })
    };

    let library_label = if in_library {
        t("In library", "Dans la bibliothèque")
    } else {
        t("Add to library", "Ajouter à la bibliothèque")
    };
    let library_handler = {
        let item = item.clone();
        Handler::new(move |_, cx| {
            action_toggle_library(item.clone(), in_library, cx);
        })
    };

    let options_handler = Handler::new(|_, cx| {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.options_open = !s.options_open;
        });
        notify_bp(cx);
    });

    // Focus graph along the action bar
    let has_folder_btn = install.installed && install.install_path.is_some();
    let header_up =
        FocusOverrideTarget::item(crate::big_picture::layout::header::HEADER_BACK_BUTTON_ID);
    let primary_btn = focus_pill_button(
        PRIMARY_BTN_ID,
        primary_label,
        Some(keycap("A", theme::background(), theme::text()).into_any_element()),
        primary_bg,
        primary_fg,
        primary_bg,
        FocusOverrides::new()
            .with(FocusDirection::Up, header_up.clone())
            .with(
                FocusDirection::Right,
                FocusOverrideTarget::item(LOCATE_BTN_ID),
            ),
        primary_handler,
    );

    let locate_next = if has_folder_btn {
        FOLDER_BTN_ID
    } else {
        LIBRARY_BTN_ID
    };
    let locate_btn = focus_pill_button(
        LOCATE_BTN_ID,
        locate_label,
        Some(icon("folder", 18., theme::text()).into_any_element()),
        theme::glass_strong(),
        theme::text(),
        theme::secondary_border(),
        FocusOverrides::new()
            .with(FocusDirection::Up, header_up.clone())
            .with(
                FocusDirection::Left,
                FocusOverrideTarget::item(PRIMARY_BTN_ID),
            )
            .with(
                FocusDirection::Right,
                FocusOverrideTarget::item(locate_next),
            ),
        locate_handler,
    );

    let folder_btn = has_folder_btn.then(|| {
        focus_pill_button(
            FOLDER_BTN_ID,
            t("Open folder", "Ouvrir le dossier"),
            Some(icon("folder", 18., theme::text()).into_any_element()),
            theme::glass_strong(),
            theme::text(),
            theme::secondary_border(),
            FocusOverrides::new()
                .with(FocusDirection::Up, header_up.clone())
                .with(
                    FocusDirection::Left,
                    FocusOverrideTarget::item(LOCATE_BTN_ID),
                )
                .with(
                    FocusDirection::Right,
                    FocusOverrideTarget::item(LIBRARY_BTN_ID),
                ),
            folder_handler,
        )
    });

    let lib_prev = if has_folder_btn {
        FOLDER_BTN_ID
    } else {
        LOCATE_BTN_ID
    };
    let library_btn = focus_pill_button(
        LIBRARY_BTN_ID,
        library_label,
        Some(
            icon(
                if in_library { "check" } else { "plus" },
                18.,
                if in_library {
                    theme::accent_teal()
                } else {
                    theme::text()
                },
            )
            .into_any_element(),
        ),
        theme::glass_strong(),
        theme::text(),
        if in_library {
            theme::with_alpha(theme::accent_teal(), 0.45)
        } else {
            theme::secondary_border()
        },
        FocusOverrides::new()
            .with(FocusDirection::Up, header_up.clone())
            .with(FocusDirection::Left, FocusOverrideTarget::item(lib_prev))
            .with(
                FocusDirection::Right,
                FocusOverrideTarget::item(OPTIONS_BTN_ID),
            ),
        library_handler,
    );

    let options_btn = focus_pill_button(
        OPTIONS_BTN_ID,
        t("Options", "Options"),
        Some(keycap("X", theme::text(), theme::background()).into_any_element()),
        theme::glass_strong(),
        theme::text(),
        theme::secondary_border(),
        FocusOverrides::new()
            .with(FocusDirection::Up, header_up.clone())
            .with(
                FocusDirection::Left,
                FocusOverrideTarget::item(LIBRARY_BTN_ID),
            ),
        options_handler,
    );

    let delete_btn = (install.installed || in_library).then(|| {
        focus_pill_button(
            "recomp-detail-delete",
            t("Delete", "Supprimer"),
            Some(icon("trash", 18., hex(0xf87171)).into_any_element()),
            theme::with_alpha(hex(0xef4444), 0.16),
            hex(0xfca5a5),
            theme::with_alpha(hex(0xef4444), 0.35),
            FocusOverrides::new()
                .with(FocusDirection::Up, header_up)
                .with(
                    FocusDirection::Left,
                    FocusOverrideTarget::item(OPTIONS_BTN_ID),
                ),
            Handler::new(|window, cx| {
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.options_open = false;
                    s.delete_confirm_open = true;
                });
                nav::set_focus("recomp-detail-del-confirm", window);
                notify_bp(cx);
            }),
        )
    });

    let pack_toggle_btn = (!item.games.is_empty()).then(|| {
        let count = item.games.len();
        focus_pill_button(
            "recomp-detail-packs",
            format!(
                "{count} {}",
                if count == 1 { "version" } else { "versions" }
            ),
            Some(icon("stack", 18., theme::text()).into_any_element()),
            theme::glass_strong(),
            theme::text(),
            theme::secondary_border(),
            FocusOverrides::new(),
            Handler::new(|_, cx| {
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.packs_expanded = !s.packs_expanded;
                });
                notify_bp(cx);
            }),
        )
    });

    // Feature pills
    let mut feature_pills: Vec<AnyElement> = Vec::new();
    for feat in item.features.iter().take(6) {
        feature_pills.push(
            div()
                .px(px(12.))
                .py(px(6.))
                .rounded(px(8.))
                .bg(theme::glass())
                .border_1()
                .border_color(white(0.10))
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::text())
                .whitespace_nowrap()
                .child(feat.clone())
                .into_any_element(),
        );
    }
    if feature_pills.is_empty() && item.handheld.as_ref().is_some_and(|h| h.ok) {
        feature_pills.push(
            div()
                .px(px(12.))
                .py(px(6.))
                .rounded(px(8.))
                .bg(theme::glass())
                .border_1()
                .border_color(theme::with_alpha(theme::accent_teal(), 0.35))
                .text_size(px(12.))
                .text_color(theme::accent_teal())
                .child(t("Handheld Friendly", "Console portable"))
                .into_any_element(),
        );
    }

    let origin_label = item
        .origin_name
        .clone()
        .or_else(|| item.origin.clone())
        .unwrap_or_else(|| "PC Recomp".into());
    let eyebrow = match &item.genre {
        Some(g) => format!("{} · {}", origin_label.to_uppercase(), g.to_uppercase()),
        None => origin_label.to_uppercase(),
    };
    let status_dot_color = if install.installed {
        theme::accent_teal()
    } else if is_soon {
        hex(0xf59e0b)
    } else {
        hex(0x22c55e)
    };

    let hero_title: AnyElement = if let Some(logo) = logo_img {
        img(ImageSource::Render(logo))
            .max_w(px(360.))
            .h(px(110.))
            .object_fit(ObjectFit::Contain)
            .into_any_element()
    } else {
        div()
            .text_size(px(42.))
            .font_family(crate::marelle::title_font())
            .line_height(px(46.))
            .font_weight(FontWeight::BOLD)
            .text_color(theme::text())
            .child(item.name.clone())
            .into_any_element()
    };

    let description_text = item
        .blurb
        .clone()
        .or_else(|| item.status_note.clone())
        .unwrap_or_else(|| {
            t(
                "Native PC recompilation port managed by Marelle. Bring your own legally dumped game files.",
                "Portage PC natif géré par Marelle. Fournissez vos propres fichiers de jeu.",
            )
            .to_string()
        });

    let about_card = div()
        .w_full()
        .p(px(22.))
        .rounded(px(16.))
        .bg(theme::glass())
        .border_1()
        .border_color(white(0.08))
        .flex()
        .flex_col()
        .gap(px(18.))
        .child(
            div()
                .text_size(px(15.))
                .line_height(px(24.))
                .text_color(theme::text())
                .child(description_text),
        )
        .child(
            div()
                .pt(px(14.))
                .border_t_1()
                .border_color(white(0.08))
                .grid()
                .grid_cols(2)
                .gap_x(px(24.))
                .gap_y(px(14.))
                .child(about_field(
                    t("Original game", "Jeu d'origine"),
                    item.game_title.clone(),
                ))
                .child(about_field(t("Platform", "Console"), origin_label.clone()))
                .child(about_field(t("Author", "Développeur"), item.author.clone()))
                .child(about_field(
                    t("Genre", "Genre"),
                    item.genre.clone().unwrap_or_else(|| "—".into()),
                ))
                .child(about_field(
                    t("Repository", "Dépôt GitHub"),
                    item.repo.clone(),
                ))
                .child(about_field(
                    t("Required", "Fichiers requis"),
                    item.needs
                        .clone()
                        .unwrap_or_else(|| t("Own copy of game", "Copie légale du jeu").into()),
                )),
        );

    let left_column = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .size(px(8.))
                        .rounded_full()
                        .bg(status_dot_color),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::text_secondary())
                        .child(eyebrow),
                ),
        )
        .child(hero_title)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(14.))
                        .text_color(theme::text_secondary())
                        .child("◎")
                        .child(t("Based on", "Basée sur"))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text())
                                .child(item.game_title.clone()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(14.))
                        .text_color(theme::text_secondary())
                        .children(icon_img.map(|img_src| {
                            img(ImageSource::Render(img_src))
                                .size(px(18.))
                                .rounded_full()
                                .object_fit(ObjectFit::Cover)
                        }))
                        .child(t("By", "Par"))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text())
                                .child(item.author.clone()),
                        ),
                ),
        )
        // Primary & Secondary buttons row
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(10.))
                .pt(px(4.))
                .child(primary_btn)
                .child(locate_btn)
                .children(folder_btn)
                .child(library_btn)
                .children(pack_toggle_btn)
                .child(options_btn)
                .children(delete_btn),
        )
        // Expandable pack games strip when present
        .when(packs_expanded && !item.games.is_empty(), |d| {
            let buttons: Vec<AnyElement> = item
                .games
                .iter()
                .enumerate()
                .map(|(idx, pg)| {
                    let item_c = item.clone();
                    let pg_id = pg.id.clone();
                    focus_pill_button(
                        format!("recomp-detail-pack-{idx}"),
                        pg.name.clone(),
                        Some(icon("play", 16., theme::accent_teal()).into_any_element()),
                        theme::glass(),
                        theme::text(),
                        white(0.12),
                        FocusOverrides::new(),
                        Handler::new(move |_, cx| {
                            action_play(item_c.clone(), Some(pg_id.clone()), cx);
                        }),
                    )
                })
                .collect();
            d.child(
                div()
                    .w_full()
                    .p(px(14.))
                    .rounded(px(14.))
                    .bg(theme::glass())
                    .border_1()
                    .border_color(white(0.08))
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .children(buttons),
            )
        })
        // Features row
        .when(!feature_pills.is_empty(), |d| {
            d.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .children(feature_pills),
            )
        })
        // ROM notice banner if ROM required & missing
        .when(install.installed && rom.handles_rom && !rom.is_ready && rom.rom_path.is_none(), |d| {
            d.child(
                div()
                    .px(px(14.))
                    .py(px(10.))
                    .rounded(px(12.))
                    .bg(theme::with_alpha(hex(0xf59e0b), 0.14))
                    .border_1()
                    .border_color(theme::with_alpha(hex(0xf59e0b), 0.35))
                    .text_size(px(13.))
                    .text_color(hex(0xfde68a))
                    .child(t(
                        "Game files or ROM needed before launch — use Locate installation.",
                        "Fichiers du jeu / ROM requis avant le lancement — utilisez Localiser l'installation.",
                    )),
            )
        })
        // À propos du jeu
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .pt(px(8.))
                .child(
                    div()
                        .text_size(px(19.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::text())
                        .child(t("About the game", "À propos du jeu")),
                )
                .child(about_card),
        );

    // Right frosted metadata card (strictly 360px wide inside padded container so it never clips)
    let systems_text = if item.systems.is_empty() {
        "Windows / Linux".to_string()
    } else {
        item.systems
            .iter()
            .map(|os| match os {
                hydra_recomp::model::RecompOs::Windows => "Windows",
                hydra_recomp::model::RecompOs::Linux => "Linux",
                hydra_recomp::model::RecompOs::Macos => "macOS",
            })
            .collect::<Vec<_>>()
            .join(" · ")
    };

    let status_text = if running {
        t("Running", "En cours d'exécution").to_string()
    } else if install.is_installing {
        t("Installing...", "Installation...").to_string()
    } else if update_available {
        format!(
            "{} (v{})",
            t("Update available", "Mise à jour dispo"),
            item.version
        )
    } else if install.installed {
        format!(
            "{}{}",
            t("Installed", "Installé"),
            install
                .version
                .as_deref()
                .map(|v| format!(" · v{v}"))
                .unwrap_or_default()
        )
    } else {
        t("Not installed", "Non installé").to_string()
    };

    let card_width = if vw >= 980. {
        360.
    } else {
        (vw - 96.).max(280.)
    };
    let metadata_card = div()
        .w(px(card_width))
        .flex_none()
        .rounded(px(18.))
        .bg(rgba8(14, 21, 31, 0.88))
        .border_1()
        .border_color(white(0.12))
        .overflow_hidden()
        .flex()
        .flex_col()
        // Compatibility header + green bar (matching Image 6)
        .child(
            div()
                .w_full()
                .p(px(18.))
                .border_b_1()
                .border_color(white(0.08))
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(if supports_this_os {
                                    hex(0x2dd4bf)
                                } else {
                                    hex(0xf59e0b)
                                })
                                .child(if item.handheld.as_ref().is_some_and(|h| h.ok) {
                                    t("Runs great on Handheld & PC", "Compatible PC & Portable")
                                } else if supports_this_os {
                                    t("Compatible on this PC", "Compatible sur ce PC")
                                } else {
                                    t("Other OS only", "Autre OS uniquement")
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(theme::text_secondary())
                                .child(systems_text),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(6.))
                        .rounded_full()
                        .bg(white(0.10))
                        .overflow_hidden()
                        .flex()
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(if supports_this_os { 0.85 } else { 0.35 }))
                                .bg(if supports_this_os {
                                    hex(0x10b981)
                                } else {
                                    hex(0xf59e0b)
                                }),
                        ),
                ),
        )
        .child(meta_row(
            t("Version", "Version"),
            format!("v{}", item.version),
            false,
        ))
        .child(meta_row(
            t("Latest release", "Dernière version"),
            format_release_date(&item.released_at),
            false,
        ))
        .child(meta_row(
            t("Downloads", "Téléchargements"),
            format_count(item.downloads),
            false,
        ))
        .child(meta_row(
            t("GitHub stars", "Étoiles sur GitHub"),
            format_count(item.stars),
            false,
        ))
        .child(meta_row(
            t("Size", "Taille"),
            item.size_label.clone().unwrap_or_else(|| "—".into()),
            false,
        ))
        .child(meta_row(t("Status", "Statut"), status_text, true));

    let side_by_side = vw >= 980.;
    let body_row = div()
        .relative()
        .w_full()
        .px(px(48.))
        .pt(px(90.))
        .pb(px(56.))
        .flex()
        .map(|d| {
            if side_by_side {
                d.flex_row().items_start().justify_between().gap(px(36.))
            } else {
                d.flex_col().gap(px(28.))
            }
        })
        .child(left_column)
        .child(metadata_card);

    // Optional Options overlay sheet (opened with Options button or X gamepad button)
    let options_modal = options_open.then(|| {
        let github_url = format!("https://github.com/{}", item.repo);
        let close_modal = Handler::new(|_, cx| {
            STATE.with(|s| s.borrow_mut().options_open = false);
            notify_bp(cx);
        });
        let open_gh = Handler::new(move |_, _| {
            crate::services::checkout::open_external(&github_url);
            STATE.with(|s| s.borrow_mut().options_open = false);
        });
        let uninstall_item = item.clone();
        let refresh_obj = eff_obj.clone();
        let refresh_slug = eff_slug.clone();

        div()
            .id("recomp-detail-options-backdrop")
            .absolute()
            .inset_0()
            .bg(rgba8(5, 9, 14, 0.72))
            .flex()
            .items_center()
            .justify_center()
            .on_click(|_, _, cx| {
                STATE.with(|s| s.borrow_mut().options_open = false);
                notify_bp(cx);
            })
            .child(
                div()
                    .id("recomp-detail-options-card")
                    .w(px(420.))
                    .max_w(px((vw - 64.).max(260.)))
                    .p(px(24.))
                    .rounded(px(20.))
                    .bg(rgba8(16, 23, 34, 0.96))
                    .border_1()
                    .border_color(white(0.14))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .pb(px(8.))
                            .text_size(px(18.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::text())
                            .child(format!("{} — {}", item.name, t("Options", "Options"))),
                    )
                    .child(focus_pill_button(
                        "recomp-detail-opt-github",
                        t("Open on GitHub", "Ouvrir sur GitHub"),
                        Some(icon("arrow-square-out", 18., theme::text()).into_any_element()),
                        theme::glass_strong(),
                        theme::text(),
                        white(0.10),
                        FocusOverrides::new(),
                        open_gh,
                    ))
                    .child(focus_pill_button(
                        "recomp-detail-opt-refresh",
                        t("Refresh catalog data", "Rafraîchir les infos"),
                        Some(icon("arrows-clockwise", 18., theme::text()).into_any_element()),
                        theme::glass_strong(),
                        theme::text(),
                        white(0.10),
                        FocusOverrides::new(),
                        Handler::new(move |_, cx| {
                            STATE.with(|s| s.borrow_mut().options_open = false);
                            load_details(refresh_obj.clone(), refresh_slug.clone(), true);
                            notify_bp(cx);
                        }),
                    ))
                    .when(install.installed, |d| {
                        d.child(focus_pill_button(
                            "recomp-detail-opt-uninstall",
                            t("Uninstall port", "Désinstaller les fichiers"),
                            Some(icon("trash", 18., hex(0xf87171)).into_any_element()),
                            theme::with_alpha(hex(0xef4444), 0.16),
                            hex(0xfca5a5),
                            theme::with_alpha(hex(0xef4444), 0.35),
                            FocusOverrides::new(),
                            Handler::new(move |_, cx| {
                                action_uninstall(uninstall_item.clone(), cx);
                            }),
                        ))
                    })
                    .when(install.installed || in_library, |d| {
                        let del_item = item.clone();
                        let was_installed = install.installed;
                        d.child(focus_pill_button(
                            "recomp-detail-opt-delete-all",
                            t("Delete game completely", "Supprimer complètement"),
                            Some(icon("trash", 18., hex(0xf87171)).into_any_element()),
                            theme::with_alpha(hex(0xef4444), 0.24),
                            hex(0xfecaca),
                            theme::with_alpha(hex(0xef4444), 0.45),
                            FocusOverrides::new(),
                            Handler::new(move |_, cx| {
                                action_delete_game(del_item.clone(), was_installed, cx);
                            }),
                        ))
                    })
                    .child(focus_pill_button(
                        "recomp-detail-opt-close",
                        t("Close", "Fermer"),
                        None,
                        theme::primary(),
                        theme::background(),
                        theme::primary(),
                        FocusOverrides::new(),
                        close_modal,
                    )),
            )
    });

    let delete_confirm_modal = delete_confirm_open.then(|| {
        let del_item_all = item.clone();
        let del_item_files = item.clone();
        let was_installed = install.installed;

        div()
            .id("recomp-detail-del-backdrop")
            .absolute()
            .inset_0()
            .bg(rgba8(5, 9, 14, 0.76))
            .flex()
            .items_center()
            .justify_center()
            .on_click(|_, _, cx| {
                STATE.with(|s| s.borrow_mut().delete_confirm_open = false);
                notify_bp(cx);
            })
            .child(
                div()
                    .id("recomp-detail-del-card")
                    .w(px(440.))
                    .max_w(px((vw - 64.).max(260.)))
                    .p(px(24.))
                    .rounded(px(20.))
                    .bg(rgba8(16, 23, 34, 0.96))
                    .border_1()
                    .border_color(white(0.14))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .text_size(px(19.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::text())
                            .child(format!("{} {}", t("Delete", "Supprimer"), item.name)),
                    )
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(theme::text_secondary())
                            .child(if was_installed {
                                t(
                                    "Choose to uninstall the port files only or completely delete the game from your library too.",
                                    "Choisissez de désinstaller uniquement les fichiers du port ou de supprimer complètement le jeu de votre bibliothèque.",
                                )
                            } else {
                                t(
                                    "Remove this recompilation from your library?",
                                    "Retirer cette recompilation de votre bibliothèque ?",
                                )
                            }),
                    )
                    .when(was_installed, |d| {
                        d.child(focus_pill_button(
                            "recomp-detail-del-files",
                            t("Uninstall files only", "Désinstaller les fichiers"),
                            Some(icon("trash", 18., hex(0xf87171)).into_any_element()),
                            theme::with_alpha(hex(0xef4444), 0.16),
                            hex(0xfca5a5),
                            theme::with_alpha(hex(0xef4444), 0.35),
                            FocusOverrides::new(),
                            Handler::new(move |_, cx| {
                                action_uninstall(del_item_files.clone(), cx);
                            }),
                        ))
                    })
                    .child(focus_pill_button(
                        "recomp-detail-del-confirm",
                        if was_installed {
                            t("Delete files & remove from library", "Supprimer (fichiers + bibliothèque)")
                        } else {
                            t("Remove from library", "Retirer de la bibliothèque")
                        },
                        Some(icon("trash", 18., theme::text()).into_any_element()),
                        hex(0xdc2626),
                        theme::text(),
                        hex(0xef4444),
                        FocusOverrides::new(),
                        Handler::new(move |_, cx| {
                            action_delete_game(del_item_all.clone(), was_installed, cx);
                        }),
                    ))
                    .child(focus_pill_button(
                        "recomp-detail-del-cancel",
                        t("Cancel", "Annuler"),
                        None,
                        theme::glass_strong(),
                        theme::text(),
                        white(0.12),
                        FocusOverrides::new(),
                        Handler::new(|_, cx| {
                            STATE.with(|s| s.borrow_mut().delete_confirm_open = false);
                            notify_bp(cx);
                        }),
                    )),
            )
    });

    Group::vertical(RECOMP_DETAIL_REGION_ID)
        .scope(|| {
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
                        .child(
                            div()
                                .id("recomp-detail-scroll-wrap")
                                .relative()
                                .size_full()
                                .child(nav::elements::scroll_probe(SCROLL_ID, &scroll))
                                .child(
                                    div()
                                        .id("recomp-detail-page")
                                        .relative()
                                        .size_full()
                                        .overflow_y_scroll()
                                        .track_scroll(&scroll)
                                        .child(backdrop)
                                        .child(body_row),
                                ),
                        ),
                )
                .children(options_modal)
                .children(delete_confirm_modal)
                .into_any_element()
        })
        .into_any_element()
}
