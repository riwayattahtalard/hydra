//! Dev-OS fork: Big Picture RecompLauncher catalog page (`/recompilations`).
//!
//! Styled after RecompLauncher Big Picture (Images 5 & 7): full-width 6–7
//! column portrait cover grid with rounded 16px artwork, clean white focus
//! outlines, horizontal pill filter strip (`Tout`, `Configuration facile`,
//! `Multijoueur`, `Super sur console portable`, `Installés`), and a slide-over
//! right `"Trier et filtrer"` drawer. Clicking or pressing A / Y on a game
//! navigates to `/recompilation/:objectId/:slug`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, RenderImage, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    Window, div, img, prelude::*, px,
};
use hydra_bp_data::toast::{FallbackVisual, ToastOptions, ToastType};
use hydra_bp_nav::layout::RECOMP_CATALOG_REGION_ID;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_emulators::recompilation as recomp;
use hydra_recomp::model::Catalog;
use hydra_recomp::query::{InstallInfo, Query, QueryResult, ResultItem, SortBy};

use crate::big_picture::components::icon;
use crate::big_picture::components::input::{Input, InputState};
use crate::big_picture::nav::{
    self, Handler, ItemActions,
    elements::{FocusItem, Group},
};
use crate::big_picture::theme;
use crate::theme::{rgba8, white};

const PAGE_SIZE: usize = 70;
const SCROLL_ID: &str = "recomp-catalog-scroll";
const SEARCH_PILL_ID: &str = "recomp-pill-search";
const FILTER_PILL_ID: &str = "recomp-pill-filters";
const ALL_PILL_ID: &str = "recomp-pill-all";
const EASY_PILL_ID: &str = "recomp-pill-easy";
const MP_PILL_ID: &str = "recomp-pill-mp";
const HANDHELD_PILL_ID: &str = "recomp-pill-handheld";
const INSTALLED_PILL_ID: &str = "recomp-pill-installed";
const DRAWER_SORT_ID: &str = "recomp-drawer-sort";
const DRAWER_ORIGIN_ID: &str = "recomp-drawer-origin";
const DRAWER_GENRE_ID: &str = "recomp-drawer-genre";
const DRAWER_HANDHELD_ID: &str = "recomp-drawer-handheld";
const DRAWER_INSTALLED_ID: &str = "recomp-drawer-installed";
const DRAWER_UPDATES_ID: &str = "recomp-drawer-updates";
const DRAWER_RESET_ID: &str = "recomp-drawer-reset";
const DRAWER_CLOSE_ID: &str = "recomp-drawer-close";
const SEARCH_INPUT_ID: &str = "recomp-search-input";

fn fr() -> bool {
    crate::app::i18n().language().starts_with("fr")
}

fn t(en: &'static str, fr_text: &'static str) -> &'static str {
    if fr() { fr_text } else { en }
}

#[derive(Default)]
enum Load {
    #[default]
    Loading,
    Ready(Arc<Catalog>),
    Error(String),
}

struct State {
    load: Load,
    installed: HashMap<String, InstallInfo>,
    query: Query,
    easy_only: bool,
    search_open: bool,
    drawer_open: bool,
    search_input: Option<Rc<InputState>>,
    images: HashMap<String, Option<Arc<RenderImage>>>,
    scroll: ScrollHandle,
    needs_entry_focus: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            load: Load::Loading,
            installed: HashMap::new(),
            query: Query {
                os: Some(hydra_recomp::release::current_os()),
                limit: Some(PAGE_SIZE),
                ..Query::default()
            },
            easy_only: false,
            search_open: false,
            drawer_open: false,
            search_input: None,
            images: HashMap::new(),
            scroll: ScrollHandle::new(),
            needs_entry_focus: true,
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

fn installed_map() -> HashMap<String, InstallInfo> {
    let db = crate::app::db();
    let downloads = crate::pages::recompilation::downloads_path();
    let entries: Vec<(String, String)> = db
        .entries(hydra_db::keys::RECOMPILATION_INSTALLS)
        .unwrap_or_default();
    entries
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
        .collect()
}

fn ensure_loaded() {
    let start = STATE.with(|s| {
        let s = s.borrow();
        matches!(s.load, Load::Loading)
    });
    if !start {
        return;
    }
    let map = installed_map();
    STATE.with(|s| {
        s.borrow_mut().installed = map;
    });

    std::thread::spawn(move || {
        let dir = hydra_recomp::default_cache_dir();
        if let Some((local_arc, _)) = hydra_recomp::fetch::shared_or_disk(&dir) {
            crate::ui_thread::invoke(move |cx| {
                STATE.with(|s| {
                    s.borrow_mut().load = Load::Ready(local_arc);
                });
                notify_bp(cx);
            });
            if let Ok(fresh_arc) =
                hydra_recomp::fetch::refresh_shared(&hydra_store::http_client(), &dir)
            {
                crate::ui_thread::invoke(move |cx| {
                    STATE.with(|s| {
                        s.borrow_mut().load = Load::Ready(fresh_arc);
                    });
                    notify_bp(cx);
                });
            }
            return;
        }

        match hydra_recomp::fetch::refresh_shared(&hydra_store::http_client(), &dir) {
            Ok(fresh_arc) => {
                crate::ui_thread::invoke(move |cx| {
                    STATE.with(|s| {
                        s.borrow_mut().load = Load::Ready(fresh_arc);
                    });
                    notify_bp(cx);
                });
            }
            Err(err) => {
                crate::ui_thread::invoke(move |cx| {
                    STATE.with(|s| {
                        s.borrow_mut().load = Load::Error(err);
                    });
                    notify_bp(cx);
                });
            }
        }
    });
}

fn refresh_installed_flags() {
    let map = installed_map();
    STATE.with(|s| {
        s.borrow_mut().installed = map;
    });
}

fn retry_load() {
    STATE.with(|s| {
        s.borrow_mut().load = Load::Loading;
    });
    ensure_loaded();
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

fn quick_install_or_play(row: &ResultItem, cx: &mut App) {
    let item = row.item.clone();
    let Some(r) = recomp::Ref::parse(&item.object_id, &item.slug) else {
        return;
    };
    let installed = row.installed && !row.update_available;
    let mut opts = ToastOptions::default();
    opts.fallback_visual = Some(FallbackVisual::Downloads);
    crate::big_picture::components::toast::show(ToastType::Success, item.name.clone(), opts, cx);

    let h = crate::pages::recompilation::handles();
    std::thread::spawn(move || {
        let res = crate::pages::recompilation::with_ctx(&h, |ctx| {
            if installed {
                recomp::play(ctx, &r)
            } else {
                let _ = hydra_core::library_actions::add_to_library(
                    &h.db,
                    &h.api,
                    "launchbox",
                    &item.object_id,
                    &item.name,
                    item.origin_name.as_deref(),
                );
                recomp::install(ctx, &r, None)
            }
        });
        crate::ui_thread::invoke(move |cx| {
            refresh_installed_flags();
            crate::big_picture::library::reload(cx);
            crate::shell::reload_library(cx);
            if !res.ok {
                let mut err_opts = ToastOptions::default();
                err_opts.message = res.reason;
                crate::big_picture::components::toast::show(
                    ToastType::Error,
                    item.name,
                    err_opts,
                    cx,
                );
            }
            notify_bp(cx);
        });
    });
}

fn is_easy_setup(item: &hydra_recomp::model::CatalogItem) -> bool {
    item.needs
        .as_deref()
        .is_none_or(|n| n.trim().is_empty() || n.to_lowercase().contains("nothing"))
        || item.tags.iter().any(|tag| tag.eq_ignore_ascii_case("easy"))
}

fn sort_label(sort: SortBy) -> &'static str {
    match sort {
        SortBy::Popular => t("Popular", "Populaires"),
        SortBy::Stars => t("Stars", "Étoiles GitHub"),
        SortBy::Recent => t("Recently updated", "Mis à jour récemment"),
        SortBy::Added => t("Recently added", "Ajouts récents"),
        SortBy::Name => t("Name", "Nom A-Z"),
    }
}

fn cycle_sort(sort: SortBy) -> SortBy {
    match sort {
        SortBy::Popular => SortBy::Stars,
        SortBy::Stars => SortBy::Recent,
        SortBy::Recent => SortBy::Added,
        SortBy::Added => SortBy::Name,
        SortBy::Name => SortBy::Popular,
    }
}

fn open_details(object_id: &str, slug: &str, cx: &mut App) {
    crate::big_picture::navigate(&format!("/recompilation/{object_id}/{slug}"), cx);
}

fn filter_pill(
    id: &'static str,
    label: SharedString,
    leading_icon: Option<&'static str>,
    active: bool,
    overrides: FocusOverrides,
    handler: Handler,
) -> AnyElement {
    let focused = nav::is_focus_visible(id);
    let pointer = nav::pointer_events();

    let bg = if active {
        theme::primary()
    } else if focused {
        theme::glass_strong()
    } else {
        theme::glass()
    };
    let fg = if active {
        theme::background()
    } else {
        theme::text()
    };
    let border = if focused {
        theme::ring()
    } else if active {
        theme::primary()
    } else {
        white(0.10)
    };

    FocusItem::new(id)
        .label(label.to_string())
        .on_click(handler)
        .accept_mouse_in_gamepad_mode()
        .navigation_overrides(overrides)
        .wrap(
            div()
                .id(id)
                .h(px(38.))
                .px(px(16.))
                .rounded(px(12.))
                .bg(bg)
                .border(px(if focused { 2. } else { 1. }))
                .border_color(border)
                .text_color(fg)
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .whitespace_nowrap()
                .when(pointer, |d| d.cursor_pointer().hover(|s| s.opacity(0.92)))
                .children(leading_icon.map(|ic| icon(ic, 15., fg)))
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(if active {
                            FontWeight::BOLD
                        } else {
                            FontWeight::SEMIBOLD
                        })
                        .child(label),
                ),
        )
        .into_any_element()
}

fn drawer_row(
    id: &'static str,
    icon_name: &'static str,
    title: &'static str,
    value: SharedString,
    active_accent: bool,
    handler: Handler,
) -> AnyElement {
    let focused = nav::is_focus_visible(id);
    let pointer = nav::pointer_events();

    FocusItem::new(id)
        .label(title)
        .on_click(handler)
        .accept_mouse_in_gamepad_mode()
        .wrap(
            div()
                .id(id)
                .w_full()
                .px(px(16.))
                .py(px(13.))
                .rounded(px(14.))
                .bg(if focused {
                    theme::glass_strong()
                } else {
                    theme::glass()
                })
                .border(px(if focused { 2. } else { 1. }))
                .border_color(if focused {
                    theme::ring()
                } else if active_accent {
                    theme::with_alpha(theme::accent_teal(), 0.45)
                } else {
                    white(0.08)
                })
                .flex()
                .items_center()
                .gap(px(14.))
                .when(pointer, |d| {
                    d.cursor_pointer().hover(|s| s.bg(theme::glass_strong()))
                })
                .child(icon(
                    icon_name,
                    18.,
                    if active_accent {
                        theme::accent_teal()
                    } else {
                        theme::text_secondary()
                    },
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text())
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(if active_accent {
                                    theme::accent_teal()
                                } else {
                                    theme::text_secondary()
                                })
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(value),
                        ),
                ),
        )
        .into_any_element()
}

fn cover_card(
    row: &ResultItem,
    card_w: f32,
    cover_h: f32,
    device_w: u32,
    overrides: FocusOverrides,
    cx: &mut App,
) -> AnyElement {
    let focus_id = format!("recomp-card:{}", row.item.slug);
    let focused = nav::is_focus_visible(&focus_id);
    let pointer = nav::pointer_events();
    let easy = is_easy_setup(&row.item);
    let pack_count = row.item.games.len();
    let cover_src = row
        .item
        .cover_url
        .as_deref()
        .or(row.item.hero_url.as_deref())
        .unwrap_or("");
    let cover_img = ensure_image(cover_src, device_w);

    let obj = row.item.object_id.clone();
    let slug = row.item.slug.clone();
    let open = Handler::new(move |_, cx| {
        open_details(&obj, &slug, cx);
    });

    let row_y = row.clone();
    let y_obj = row_y.item.object_id.clone();
    let y_slug = row_y.item.slug.clone();

    let row_x = row.clone();

    let mut card_actions = ItemActions::default();
    card_actions.press.y = Some(Handler::new(move |_, cx| {
        open_details(&y_obj, &y_slug, cx);
    }));
    card_actions.press.x = Some(Handler::new(move |_, cx| {
        quick_install_or_play(&row_x, cx);
    }));

    let _ = cx;

    FocusItem::new(focus_id.clone())
        .label(row.item.name.clone())
        .on_click(open)
        .accept_mouse_in_gamepad_mode()
        .navigation_overrides(overrides)
        .actions(card_actions)
        .wrap(
            div()
                .id(SharedString::from(focus_id))
                .w(px(card_w))
                .flex()
                .flex_col()
                .gap(px(8.))
                .when(pointer, |d| d.cursor_pointer())
                // Portrait rounded cover box
                .child(
                    div()
                        .relative()
                        .w(px(card_w))
                        .h(px(cover_h))
                        .rounded(px(16.))
                        .overflow_hidden()
                        .bg(theme::glass())
                        .border(px(if focused { 3. } else { 1. }))
                        .border_color(if focused { theme::ring() } else { white(0.08) })
                        .children(cover_img.map(|img_src| {
                            img(ImageSource::Render(img_src))
                                .absolute()
                                .inset_0()
                                .size_full()
                                .object_fit(ObjectFit::Cover)
                        }))
                        // Subtle bottom gradient inside cover for readability of overlay badges
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom_0()
                                .h(px(48.))
                                .bg(gpui::linear_gradient(
                                    180.,
                                    gpui::linear_color_stop(rgba8(11, 17, 25, 0.0), 0.),
                                    gpui::linear_color_stop(rgba8(11, 17, 25, 0.85), 1.),
                                )),
                        )
                        // Bottom badges row inside cover (matching Image 7!)
                        .child(
                            div()
                                .absolute()
                                .left(px(8.))
                                .right(px(8.))
                                .bottom(px(8.))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(6.))
                                .child(if easy {
                                    div()
                                        .px(px(8.))
                                        .py(px(3.))
                                        .rounded(px(8.))
                                        .bg(rgba8(11, 17, 25, 0.82))
                                        .border_1()
                                        .border_color(white(0.14))
                                        .text_size(px(10.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme::text())
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .whitespace_nowrap()
                                        .child(t("Easy setup", "Configuration facile"))
                                        .into_any_element()
                                } else {
                                    div()
                                        .size(px(20.))
                                        .rounded_full()
                                        .bg(rgba8(11, 17, 25, 0.78))
                                        .border_1()
                                        .border_color(theme::with_alpha(theme::accent_teal(), 0.5))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(10.))
                                        .text_color(theme::accent_teal())
                                        .child("◎")
                                        .into_any_element()
                                })
                                .children((pack_count > 1).then(|| {
                                    div()
                                        .px(px(7.))
                                        .py(px(3.))
                                        .rounded(px(6.))
                                        .bg(rgba8(11, 17, 25, 0.85))
                                        .border_1()
                                        .border_color(white(0.14))
                                        .text_size(px(10.))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme::text())
                                        .child(format!("◈ {pack_count}"))
                                })),
                        ),
                )
                // Title + teal check mark / update indicator below cover
                .child(
                    div()
                        .w_full()
                        .px(px(2.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if focused {
                                    theme::ring()
                                } else {
                                    theme::text()
                                })
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(row.item.name.clone()),
                        )
                        .when(row.installed, |d| {
                            d.child(
                                div()
                                    .size(px(15.))
                                    .rounded_full()
                                    .bg(theme::accent_teal())
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(icon("check", 10., theme::background())),
                            )
                        }),
                ),
        )
        .into_any_element()
}

pub fn render(window: &mut Window, cx: &mut App) -> AnyElement {
    ensure_loaded();

    // Ensure search InputState exists and is subscribed once
    let search_input = STATE.with(|s| {
        let mut s = s.borrow_mut();
        if let Some(existing) = &s.search_input {
            return existing.clone();
        }
        let state = Rc::new(InputState::new_in(cx));
        let text = state.text.clone();
        cx.subscribe(
            &text,
            |st, _: &gpui_elements::editable_text::TextChanged, cx| {
                let value = st.read(cx).as_str().to_string();
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    if s.query.search != value {
                        s.query.search = value;
                        s.query.limit = Some(PAGE_SIZE);
                    }
                });
                notify_bp(cx);
            },
        )
        .detach();
        s.search_input = Some(state.clone());
        state
    });

    let snap = STATE.with(|s| {
        let s = s.borrow();
        let catalog = match &s.load {
            Load::Loading => None,
            Load::Ready(c) => Some(Ok(c.clone())),
            Load::Error(e) => Some(Err(e.clone())),
        };
        (
            catalog,
            s.installed.clone(),
            s.query.clone(),
            s.easy_only,
            s.search_open,
            s.drawer_open,
            s.scroll.clone(),
            s.needs_entry_focus,
        )
    });
    let (
        catalog_res,
        installed,
        query,
        easy_only,
        search_open,
        drawer_open,
        scroll,
        needs_entry_focus,
    ) = snap;

    if needs_entry_focus {
        STATE.with(|s| s.borrow_mut().needs_entry_focus = false);
        let already = nav::current_focus_id().is_some_and(|id| id.starts_with("recomp-"));
        if !already {
            nav::set_focus(ALL_PILL_ID, window);
        }
    }

    let viewport = window.viewport_size();
    let vw = f32::from(viewport.width).max(1.);
    let side_pad = 40.;
    let grid_w = (vw - 2. * side_pad).max(1.);
    let cols: usize = if vw >= 1440. {
        7
    } else if vw >= 1160. {
        6
    } else if vw >= 920. {
        5
    } else if vw >= 680. {
        4
    } else {
        3
    };
    let gap = 16.;
    let card_w = ((grid_w - (cols.saturating_sub(1) as f32) * gap) / cols as f32).floor();
    let cover_h = (card_w * 1.42).round();
    let device_w = ((card_w * window.scale_factor()).round() as u32).max(200);

    let (result_opt, load_error): (Option<QueryResult>, Option<String>) = match catalog_res {
        None => (None, None),
        Some(Err(e)) => (None, Some(e)),
        Some(Ok(catalog)) => {
            let now = chrono::Utc::now();
            let mut qr = hydra_recomp::query::run(&catalog, &installed, &query, now);
            if easy_only {
                qr.items.retain(|r| is_easy_setup(&r.item));
                qr.total = qr.items.len();
            }
            (Some(qr), None)
        }
    };

    let total_count = result_opt.as_ref().map(|r| r.all_count).unwrap_or(0);
    let visible_items = result_opt
        .as_ref()
        .map(|r| r.items.clone())
        .unwrap_or_default();
    let origins = result_opt
        .as_ref()
        .map(|r| r.origins.clone())
        .unwrap_or_default();
    let genres = result_opt
        .as_ref()
        .map(|r| r.genres.clone())
        .unwrap_or_default();

    let header_up = FocusOverrideTarget::Region {
        region_id: crate::big_picture::nav::layout::BIG_PICTURE_HEADER_REGION_ID.into(),
        entry_direction: Some(FocusDirection::Down),
        initial_focus_id: crate::big_picture::layout::header::entry_focus_id(),
        prefer_remembered_focus: None,
    };

    let first_card_id = visible_items
        .first()
        .map(|r| format!("recomp-card:{}", r.item.slug));
    let pill_down = first_card_id
        .clone()
        .map(FocusOverrideTarget::item)
        .unwrap_or(FocusOverrideTarget::Region {
            region_id: RECOMP_CATALOG_REGION_ID.into(),
            entry_direction: Some(FocusDirection::Down),
            initial_focus_id: None,
            prefer_remembered_focus: None,
        });

    let all_active = !easy_only
        && !query.multiplayer_only
        && !query.handheld_only
        && !query.installed_only
        && !query.updates_only
        && query.origin.is_none()
        && query.genre.is_none();

    let pills_row = div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(10.))
        .child(filter_pill(
            SEARCH_PILL_ID,
            t("Search", "Rechercher").into(),
            Some("magnifying-glass"),
            search_open || !query.search.is_empty(),
            FocusOverrides::new()
                .with(FocusDirection::Up, header_up.clone())
                .with(
                    FocusDirection::Right,
                    FocusOverrideTarget::item(FILTER_PILL_ID),
                )
                .with(FocusDirection::Down, pill_down.clone()),
            Handler::new(|_, cx| {
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.search_open = !s.search_open;
                });
                notify_bp(cx);
            }),
        ))
        .child(filter_pill(
            FILTER_PILL_ID,
            t("Sort & filter", "Trier et filtrer").into(),
            Some("funnel"),
            drawer_open || query.origin.is_some() || query.genre.is_some(),
            FocusOverrides::new()
                .with(FocusDirection::Up, header_up.clone())
                .with(
                    FocusDirection::Left,
                    FocusOverrideTarget::item(SEARCH_PILL_ID),
                )
                .with(
                    FocusDirection::Right,
                    FocusOverrideTarget::item(ALL_PILL_ID),
                )
                .with(FocusDirection::Down, pill_down.clone()),
            Handler::new(|window, cx| {
                let opened = STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.drawer_open = !s.drawer_open;
                    s.drawer_open
                });
                if opened {
                    nav::set_focus(DRAWER_SORT_ID, window);
                }
                notify_bp(cx);
            }),
        ))
        .child(filter_pill(
            ALL_PILL_ID,
            t("All", "Tout").into(),
            None,
            all_active,
            FocusOverrides::new()
                .with(FocusDirection::Up, header_up.clone())
                .with(
                    FocusDirection::Left,
                    FocusOverrideTarget::item(FILTER_PILL_ID),
                )
                .with(
                    FocusDirection::Right,
                    FocusOverrideTarget::item(EASY_PILL_ID),
                )
                .with(FocusDirection::Down, pill_down.clone()),
            Handler::new(|_, cx| {
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.easy_only = false;
                    s.query.origin = None;
                    s.query.genre = None;
                    s.query.multiplayer_only = false;
                    s.query.handheld_only = false;
                    s.query.installed_only = false;
                    s.query.updates_only = false;
                });
                notify_bp(cx);
            }),
        ))
        .child(filter_pill(
            EASY_PILL_ID,
            t("Easy setup", "Configuration facile").into(),
            Some("sparkle"),
            easy_only,
            FocusOverrides::new()
                .with(FocusDirection::Up, header_up.clone())
                .with(FocusDirection::Left, FocusOverrideTarget::item(ALL_PILL_ID))
                .with(FocusDirection::Right, FocusOverrideTarget::item(MP_PILL_ID))
                .with(FocusDirection::Down, pill_down.clone()),
            Handler::new(|_, cx| {
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.easy_only = !s.easy_only;
                });
                notify_bp(cx);
            }),
        ))
        .child(filter_pill(
            MP_PILL_ID,
            t("Multiplayer", "Multijoueur").into(),
            Some("users-bold"),
            query.multiplayer_only,
            FocusOverrides::new()
                .with(FocusDirection::Up, header_up.clone())
                .with(
                    FocusDirection::Left,
                    FocusOverrideTarget::item(EASY_PILL_ID),
                )
                .with(
                    FocusDirection::Right,
                    FocusOverrideTarget::item(HANDHELD_PILL_ID),
                )
                .with(FocusDirection::Down, pill_down.clone()),
            Handler::new(|_, cx| {
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.query.multiplayer_only = !s.query.multiplayer_only;
                });
                notify_bp(cx);
            }),
        ))
        .child(filter_pill(
            HANDHELD_PILL_ID,
            t("Great on Handheld", "Super sur console portable").into(),
            Some("game-controller"),
            query.handheld_only,
            FocusOverrides::new()
                .with(FocusDirection::Up, header_up.clone())
                .with(FocusDirection::Left, FocusOverrideTarget::item(MP_PILL_ID))
                .with(
                    FocusDirection::Right,
                    FocusOverrideTarget::item(INSTALLED_PILL_ID),
                )
                .with(FocusDirection::Down, pill_down.clone()),
            Handler::new(|_, cx| {
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.query.handheld_only = !s.query.handheld_only;
                });
                notify_bp(cx);
            }),
        ))
        .child(filter_pill(
            INSTALLED_PILL_ID,
            format!("{} ({})", t("Installed", "Installés"), installed.len()).into(),
            Some("check-circle"),
            query.installed_only,
            FocusOverrides::new()
                .with(FocusDirection::Up, header_up)
                .with(
                    FocusDirection::Left,
                    FocusOverrideTarget::item(HANDHELD_PILL_ID),
                )
                .with(FocusDirection::Down, pill_down),
            Handler::new(|_, cx| {
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.query.installed_only = !s.query.installed_only;
                });
                notify_bp(cx);
            }),
        ));

    // Optional inline search input bar when open
    let search_bar = search_open.then(|| {
        let input_el = Input {
            state: &search_input,
            focus_id: SEARCH_INPUT_ID,
            placeholder: t(
                "Search recompilations by name, game or console...",
                "Rechercher par titre, jeu ou console...",
            )
            .into(),
            icon_left: Some("magnifying-glass"),
            navigation_overrides: None,
            collapsed: false,
        }
        .render(window);
        div().pt(px(2.)).max_w(px(grid_w.min(540.))).child(input_el)
    });

    // Grid body
    let body: AnyElement = if let Some(err) = load_error {
        div()
            .w_full()
            .py(px(64.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(16.))
                    .text_color(theme::text())
                    .child(format!(
                        "{}: {err}",
                        t("Catalog unavailable", "Catalogue indisponible")
                    )),
            )
            .child(filter_pill(
                "recomp-retry-btn",
                t("Retry", "Réessayer").into(),
                Some("arrows-clockwise"),
                true,
                FocusOverrides::new(),
                Handler::new(|_, _| retry_load()),
            ))
            .into_any_element()
    } else if result_opt.is_none() {
        div()
            .w_full()
            .py(px(64.))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(15.))
            .text_color(theme::text_secondary())
            .child(t(
                "Loading recompilations catalog...",
                "Chargement des recompilations...",
            ))
            .into_any_element()
    } else if visible_items.is_empty() {
        div()
            .w_full()
            .py(px(64.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(18.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::text())
                    .child(t(
                        "No matching ports",
                        "Aucune recompilation correspondante",
                    )),
            )
            .child(filter_pill(
                "recomp-empty-reset",
                t("Reset filters", "Réinitialiser les filtres").into(),
                None,
                true,
                FocusOverrides::new(),
                Handler::new(|_, cx| {
                    STATE.with(|s| {
                        let mut s = s.borrow_mut();
                        s.easy_only = false;
                        s.query.search.clear();
                        s.query.origin = None;
                        s.query.genre = None;
                        s.query.multiplayer_only = false;
                        s.query.handheld_only = false;
                        s.query.installed_only = false;
                        s.query.updates_only = false;
                    });
                    notify_bp(cx);
                }),
            ))
            .into_any_element()
    } else {
        let mut cards = Vec::with_capacity(visible_items.len());
        let len = visible_items.len();
        for (i, row) in visible_items.iter().enumerate() {
            let mut overrides = FocusOverrides::new();
            if i < cols {
                overrides =
                    overrides.with(FocusDirection::Up, FocusOverrideTarget::item(ALL_PILL_ID));
            } else {
                let up_slug = &visible_items[i - cols].item.slug;
                overrides = overrides.with(
                    FocusDirection::Up,
                    FocusOverrideTarget::item(&format!("recomp-card:{up_slug}")),
                );
            }
            if i + cols < len {
                let down_slug = &visible_items[i + cols].item.slug;
                overrides = overrides.with(
                    FocusDirection::Down,
                    FocusOverrideTarget::item(&format!("recomp-card:{down_slug}")),
                );
            }
            if i > 0 {
                let left_slug = &visible_items[i - 1].item.slug;
                overrides = overrides.with(
                    FocusDirection::Left,
                    FocusOverrideTarget::item(&format!("recomp-card:{left_slug}")),
                );
            }
            if i + 1 < len {
                let right_slug = &visible_items[i + 1].item.slug;
                overrides = overrides.with(
                    FocusDirection::Right,
                    FocusOverrideTarget::item(&format!("recomp-card:{right_slug}")),
                );
            }
            cards.push(cover_card(row, card_w, cover_h, device_w, overrides, cx));
        }

        div()
            .w_full()
            .flex()
            .flex_wrap()
            .gap(px(gap))
            .children(cards)
            .into_any_element()
    };

    // Slide-over right "Trier et filtrer" drawer (matching Image 5)
    let drawer = drawer_open.then(|| {
        let current_origin = query
            .origin
            .clone()
            .unwrap_or_else(|| t("All", "Tous").into());
        let current_genre = query
            .genre
            .clone()
            .unwrap_or_else(|| t("All", "Tous").into());

        let origins_list = origins.clone();
        let genres_list = genres.clone();

        div()
            .id("recomp-filter-drawer-backdrop")
            .absolute()
            .inset_0()
            .bg(rgba8(5, 9, 14, 0.56))
            .flex()
            .justify_end()
            .on_click(|_, _, cx| {
                STATE.with(|s| s.borrow_mut().drawer_open = false);
                notify_bp(cx);
            })
            .child(
                div()
                    .id("recomp-filter-drawer")
                    .w(px(380.))
                    .h_full()
                    .bg(rgba8(11, 17, 25, 0.96))
                    .border_l_1()
                    .border_color(white(0.10))
                    .px(px(22.))
                    .py(px(28.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .overflow_y_scroll()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .pb(px(8.))
                            .text_size(px(20.))
                            .font_family(crate::marelle::title_font())
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::text())
                            .child(t("Sort & filter", "Trier et filtrer")),
                    )
                    .child(drawer_row(
                        DRAWER_SORT_ID,
                        "sort-ascending",
                        t("Sort by", "Trier"),
                        sort_label(query.sort_by).into(),
                        query.sort_by != SortBy::Popular,
                        Handler::new(|_, cx| {
                            STATE.with(|s| {
                                let mut s = s.borrow_mut();
                                s.query.sort_by = cycle_sort(s.query.sort_by);
                            });
                            notify_bp(cx);
                        }),
                    ))
                    .child(drawer_row(
                        DRAWER_ORIGIN_ID,
                        "game-controller",
                        t("Console", "Console"),
                        current_origin.into(),
                        query.origin.is_some(),
                        Handler::new(move |_, cx| {
                            STATE.with(|s| {
                                let mut s = s.borrow_mut();
                                if origins_list.is_empty() {
                                    s.query.origin = None;
                                    return;
                                }
                                let next = match s.query.origin.as_deref() {
                                    None => Some(origins_list[0].id.clone()),
                                    Some(cur) => origins_list
                                        .iter()
                                        .position(|o| o.id == cur)
                                        .and_then(|idx| origins_list.get(idx + 1))
                                        .map(|o| o.id.clone()),
                                };
                                s.query.origin = next;
                            });
                            notify_bp(cx);
                        }),
                    ))
                    .child(drawer_row(
                        DRAWER_GENRE_ID,
                        "bookmark-simple",
                        t("Genre", "Genre"),
                        current_genre.into(),
                        query.genre.is_some(),
                        Handler::new(move |_, cx| {
                            STATE.with(|s| {
                                let mut s = s.borrow_mut();
                                if genres_list.is_empty() {
                                    s.query.genre = None;
                                    return;
                                }
                                let next = match s.query.genre.as_deref() {
                                    None => Some(genres_list[0].id.clone()),
                                    Some(cur) => genres_list
                                        .iter()
                                        .position(|g| g.id == cur)
                                        .and_then(|idx| genres_list.get(idx + 1))
                                        .map(|g| g.id.clone()),
                                };
                                s.query.genre = next;
                            });
                            notify_bp(cx);
                        }),
                    ))
                    .child(drawer_row(
                        DRAWER_HANDHELD_ID,
                        "check",
                        t("Great on Handheld", "Tourne super bien"),
                        if query.handheld_only {
                            t("Enabled", "Activé").into()
                        } else {
                            t("Disabled", "Désactivé").into()
                        },
                        query.handheld_only,
                        Handler::new(|_, cx| {
                            STATE.with(|s| {
                                let mut s = s.borrow_mut();
                                s.query.handheld_only = !s.query.handheld_only;
                            });
                            notify_bp(cx);
                        }),
                    ))
                    .child(drawer_row(
                        DRAWER_INSTALLED_ID,
                        "check-circle",
                        t("Installed only", "Installés uniquement"),
                        if query.installed_only {
                            t("Enabled", "Activé").into()
                        } else {
                            t("Disabled", "Désactivé").into()
                        },
                        query.installed_only,
                        Handler::new(|_, cx| {
                            STATE.with(|s| {
                                let mut s = s.borrow_mut();
                                s.query.installed_only = !s.query.installed_only;
                            });
                            notify_bp(cx);
                        }),
                    ))
                    .child(drawer_row(
                        DRAWER_UPDATES_ID,
                        "arrows-clockwise",
                        t("Updates available", "Mises à jour disponibles"),
                        if query.updates_only {
                            t("Enabled", "Activé").into()
                        } else {
                            t("Disabled", "Désactivé").into()
                        },
                        query.updates_only,
                        Handler::new(|_, cx| {
                            STATE.with(|s| {
                                let mut s = s.borrow_mut();
                                s.query.updates_only = !s.query.updates_only;
                            });
                            notify_bp(cx);
                        }),
                    ))
                    .child(drawer_row(
                        DRAWER_RESET_ID,
                        "trash",
                        t("Clear all filters", "Tout effacer"),
                        t("Reset to default", "Réinitialiser").into(),
                        false,
                        Handler::new(|_, cx| {
                            STATE.with(|s| {
                                let mut s = s.borrow_mut();
                                s.easy_only = false;
                                s.query.search.clear();
                                s.query.origin = None;
                                s.query.genre = None;
                                s.query.multiplayer_only = false;
                                s.query.handheld_only = false;
                                s.query.installed_only = false;
                                s.query.updates_only = false;
                                s.query.sort_by = SortBy::Popular;
                            });
                            notify_bp(cx);
                        }),
                    ))
                    .child(div().pt(px(8.)).child(filter_pill(
                        DRAWER_CLOSE_ID,
                        t("Close", "Fermer").into(),
                        None,
                        true,
                        FocusOverrides::new(),
                        Handler::new(|window, cx| {
                            STATE.with(|s| s.borrow_mut().drawer_open = false);
                            nav::set_focus(FILTER_PILL_ID, window);
                            notify_bp(cx);
                        }),
                    ))),
            )
    });

    Group::vertical(RECOMP_CATALOG_REGION_ID)
        .scope(|| {
            div()
                .relative()
                .size_full()
                .child(
                    div()
                        .id("recomp-catalog-scroll-area")
                        .relative()
                        .size_full()
                        .child(nav::elements::scroll_probe(SCROLL_ID, &scroll))
                        .child(
                            div()
                                .id("recomp-catalog-page")
                                .size_full()
                                .overflow_y_scroll()
                                .track_scroll(&scroll)
                                .px(px(side_pad))
                                .pt(px(16.))
                                .pb(px(44.))
                                .flex()
                                .flex_col()
                                .gap(px(18.))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(4.))
                                        .child(
                                            div()
                                                .text_size(px(30.))
                                                .font_family(crate::marelle::title_font())
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(theme::text())
                                                .child(t("Recompilations", "Recompilations")),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(14.))
                                                .text_color(theme::text_secondary())
                                                .child(format!(
                                                    "{total_count} {} · {}",
                                                    t("recompilations", "recompilations"),
                                                    t(
                                                        "Bring your own legally dumped copy of each game.",
                                                        "Vous apportez votre propre copie de chaque jeu."
                                                    )
                                                )),
                                        ),
                                )
                                .child(pills_row)
                                .children(search_bar)
                                .child(body),
                        ),
                )
                .children(drawer)
                .into_any_element()
        })
        .into_any_element()
}
