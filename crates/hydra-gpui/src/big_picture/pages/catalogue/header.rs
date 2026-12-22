//! The catalogue's header: title, subtitle, active search indicator, and
//! Recompilations-style horizontal filter pills (Search, Sort & Filter, All,
//! quick category pills, plus removable active filter chips).

use std::collections::HashMap;

use gpui::{
    AnyElement, App, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use super::data::{FilterType, Metadata, Mode, Values, js_number};
use super::geometry::Position;
use crate::big_picture::components::icon;
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group};
use crate::big_picture::theme;
use crate::theme::{rgba8, white};

pub const HEADER_CONTROLS_REGION_ID: &str = "catalogue-header-controls";
pub const SEARCH_PILL_ID: &str = "catalogue-pill-search";
pub const FILTERS_BUTTON_ID: &str = "catalogue-filters-button";
pub const CLEAR_FILTERS_ID: &str = "catalogue-clear-filters";
pub const HIDDEN_FILTERS_BUTTON_ID: &str = "catalogue-hidden-filters-button";
const QUICK_PILL_PREFIX: &str = "catalogue-quick-pill:";
const CHIP_PREFIX: &str = "catalogue-filter-chip:";

fn is_fr() -> bool {
    crate::app::i18n().language().starts_with("fr")
}

fn t<'a>(en: &'a str, fr: &'a str) -> &'a str {
    if is_fr() { fr } else { en }
}

/// The focus id of an active filter's chip.
pub fn chip_focus_id(filter: FilterType, value: &str) -> String {
    format!("{CHIP_PREFIX}{}:{value}", filter.key())
}

/// The colour a filter chip's colour name stands for.
pub fn chip_color(name: &str) -> gpui::Rgba {
    match name {
        "teal" => rgba8(0, 128, 128, 1.),
        "magenta" => rgba8(255, 0, 255, 1.),
        "yellow" => rgba8(255, 255, 0, 1.),
        "red" => rgba8(255, 0, 0, 1.),
        "cyan" => rgba8(0, 255, 255, 1.),
        "lime" => rgba8(0, 255, 0, 1.),
        _ => theme::text(),
    }
}

/// An active filter.
#[derive(Clone, Debug, PartialEq)]
pub struct FilterItem {
    pub filter: FilterType,
    /// The value as the URL keeps it (a tag id printed by `js_number`).
    pub value: String,
    pub label: String,
}

/// Resolves every active filter to its label from `meta`.
pub fn active_filters(values: &Values, meta: &Metadata) -> Vec<FilterItem> {
    let label_of = |filter: FilterType, value: &str| -> String {
        match filter {
            FilterType::Platforms => meta
                .launchbox_platforms
                .iter()
                .find(|(k, _)| k == value)
                .map(|(_, l)| l.clone())
                .unwrap_or_else(|| value.to_string()),
            FilterType::Genres => value.to_string(),
            FilterType::Tags => meta
                .steam_tags
                .iter()
                .find(|(_, id)| js_number(*id) == value)
                .map(|(l, _)| l.clone())
                .unwrap_or_else(|| value.to_string()),
            FilterType::DownloadSourceFingerprints => meta
                .download_sources
                .iter()
                .find(|(_, _, fp)| fp == value)
                .map(|(_, l, _)| l.clone())
                .unwrap_or_else(|| value.to_string()),
            FilterType::Publishers | FilterType::Developers => value.to_string(),
        }
    };

    let mut list = Vec::new();
    for filter in [FilterType::Platforms, FilterType::Genres] {
        for value in values.strings(filter) {
            list.push(FilterItem {
                filter,
                label: label_of(filter, &value),
                value: value.clone(),
            });
        }
    }
    if values.mode == Mode::Modern {
        for tag in &values.tags {
            let value = js_number(*tag);
            list.push(FilterItem {
                filter: FilterType::Tags,
                label: label_of(FilterType::Tags, &value),
                value,
            });
        }
    }
    for (filter, items) in [
        (FilterType::Publishers, &values.publishers),
        (FilterType::Developers, &values.developers),
    ] {
        for value in items {
            list.push(FilterItem {
                filter,
                label: value.clone(),
                value: value.clone(),
            });
        }
    }
    for value in &values.download_source_fingerprints {
        list.push(FilterItem {
            filter: FilterType::DownloadSourceFingerprints,
            label: label_of(FilterType::DownloadSourceFingerprints, value),
            value: value.clone(),
        });
    }
    list
}

/// What the header hands back to the page.
pub enum HeaderEvent {
    ToggleSearch,
    ToggleQuickFilter(FilterType, String),
    Remove(FilterItem, usize),
    RemoveAll,
    OpenFilters,
}

pub type OnEvent = std::rc::Rc<dyn Fn(HeaderEvent, &mut Window, &mut App)>;

/// The header's state between frames.
#[derive(Default)]
pub struct HeaderState {
    pub overrides: HashMap<String, FocusOverrides>,
    /// The header's focus ids at the last render.
    pub ids: Vec<String>,
}

pub struct HeaderProps<'a> {
    pub values: &'a Values,
    pub meta: &'a Metadata,
    pub count: usize,
    pub search_open: bool,
    pub filters_open: bool,
    pub grid_ids: &'a [String],
    pub suppress_auto_scroll: bool,
    pub on_event: OnEvent,
}

/// The positions of `ids` as the last layout measured them.
pub fn positions(ids: &[String]) -> Vec<Position> {
    ids.iter()
        .filter_map(|id| {
            let b = nav::item_bounds(id)?;
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            if w <= 0. || h <= 0. {
                return None;
            }
            Some(Position {
                id: id.clone(),
                left: f64::from(f32::from(b.origin.x)),
                top: f64::from(f32::from(b.origin.y)),
                width: f64::from(w),
                height: f64::from(h),
            })
        })
        .collect()
}

pub(super) fn localized_sort_label(value: &str) -> &'static str {
    match value {
        "popularity:desc" => t("Popular", "Populaires"),
        "releaseDate:desc" => t("Newest", "Plus récents"),
        "releaseDate:asc" => t("Oldest", "Plus anciens"),
        "alphabetical:asc" => t("Title (A-Z)", "Titre (A-Z)"),
        "alphabetical:desc" => t("Title (Z-A)", "Titre (Z-A)"),
        "hydraScore:desc" => t("Highest rating", "Mieux notés"),
        "hydraScore:asc" => t("Lowest rating", "Moins bien notés"),
        _ => t("Popular", "Populaires"),
    }
}

fn filter_pill(
    id: impl Into<String>,
    label: SharedString,
    leading_icon: Option<&'static str>,
    active: bool,
    overrides: FocusOverrides,
    suppress_auto_scroll: bool,
    handler: Handler,
) -> AnyElement {
    let id = id.into();
    let focused = nav::is_focus_visible(&id);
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

    FocusItem::new(id.clone())
        .label(label.to_string())
        .primary(handler.clone())
        .on_click(handler)
        .accept_mouse_in_gamepad_mode()
        .suppress_auto_scroll(suppress_auto_scroll)
        .navigation_overrides(overrides)
        .wrap(
            div()
                .id(SharedString::from(id))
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
                .cursor_pointer()
                .when(pointer, |d| d.hover(|s| s.opacity(0.92)))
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

pub fn render(
    state: &mut HeaderState,
    props: HeaderProps,
    _window: &mut Window,
    _cx: &mut App,
) -> AnyElement {
    Group::horizontal(HEADER_CONTROLS_REGION_ID).scope(|| render_controls(state, props))
}

struct QuickFilter {
    filter: FilterType,
    value: String,
    label: String,
    icon: Option<&'static str>,
}

fn quick_filters_for(mode: Mode, meta: &Metadata) -> Vec<QuickFilter> {
    match mode {
        Mode::Modern => [
            ("Action", t("Action", "Action"), Some("fire-bold")),
            ("Adventure", t("Adventure", "Aventure"), Some("compass")),
            ("RPG", "RPG", Some("sparkle")),
            ("Indie", t("Indie", "Indé"), Some("heart")),
            ("Strategy", t("Strategy", "Stratégie"), Some("squares-four")),
        ]
        .into_iter()
        .map(|(value, label, ic)| QuickFilter {
            filter: FilterType::Genres,
            value: value.to_string(),
            label: label.to_string(),
            icon: ic.filter(|name| *name != "compass"),
        })
        .collect(),
        Mode::Classics => {
            let targets: &[(&[&str], &str)] = &[
                (&["playstation 2", "ps2"], "PS2"),
                (&["playstation", "ps1", "psx"], "PS1"),
                (&["psp", "playstation portable"], "PSP"),
                (&["gamecube"], "GameCube"),
                (&["nintendo 64", "n64"], "N64"),
                (&["super nintendo", "snes"], "SNES"),
            ];
            let mut list = Vec::new();
            for (aliases, short_label) in targets {
                if let Some((key, _name)) = meta.launchbox_platforms.iter().find(|(k, n)| {
                    let kl = k.to_ascii_lowercase();
                    let nl = n.to_ascii_lowercase();
                    aliases
                        .iter()
                        .any(|a| kl == *a || nl == *a || nl.contains(a))
                }) {
                    list.push(QuickFilter {
                        filter: FilterType::Platforms,
                        value: key.clone(),
                        label: (*short_label).to_string(),
                        icon: Some("game-controller"),
                    });
                }
            }
            list
        }
    }
}

fn render_controls(state: &mut HeaderState, props: HeaderProps) -> AnyElement {
    let values = props.values;
    let filters = active_filters(values, props.meta);
    let current_sort = values.sort_option();
    let quick_list = quick_filters_for(values.mode, props.meta);

    let active_count = filters.len() + usize::from(values.sort != 0);
    let all_active = filters.is_empty() && values.title.is_empty() && values.sort == 0;

    // Exclude active chips already represented directly by a quick pill
    let visible_chips: Vec<FilterItem> = filters
        .iter()
        .filter(|f| {
            !quick_list
                .iter()
                .any(|q| q.filter == f.filter && q.value == f.value)
        })
        .take(3)
        .cloned()
        .collect();

    let mut pill_ids: Vec<String> = vec![
        SEARCH_PILL_ID.to_string(),
        FILTERS_BUTTON_ID.to_string(),
        CLEAR_FILTERS_ID.to_string(),
    ];
    for q in &quick_list {
        pill_ids.push(format!("{QUICK_PILL_PREFIX}{}:{}", q.filter.key(), q.value));
    }
    for chip in &visible_chips {
        pill_ids.push(chip_focus_id(chip.filter, &chip.value));
    }

    let header_up = FocusOverrideTarget::Region {
        region_id: crate::big_picture::nav::layout::BIG_PICTURE_HEADER_REGION_ID.into(),
        entry_direction: Some(FocusDirection::Down),
        initial_focus_id: crate::big_picture::layout::header::entry_focus_id(),
        prefer_remembered_focus: None,
    };
    let pill_down = props
        .grid_ids
        .first()
        .cloned()
        .map(FocusOverrideTarget::item)
        .unwrap_or(FocusOverrideTarget::Region {
            region_id: crate::big_picture::nav::layout::CATALOGUE_GRID_REGION_ID.into(),
            entry_direction: Some(FocusDirection::Down),
            initial_focus_id: None,
            prefer_remembered_focus: None,
        });

    let overrides_for = |idx: usize| -> FocusOverrides {
        let mut o = FocusOverrides::new()
            .with(FocusDirection::Up, header_up.clone())
            .with(FocusDirection::Down, pill_down.clone());
        if idx > 0 {
            o = o.with(
                FocusDirection::Left,
                FocusOverrideTarget::item(&pill_ids[idx - 1]),
            );
        }
        if idx + 1 < pill_ids.len() {
            o = o.with(
                FocusDirection::Right,
                FocusOverrideTarget::item(&pill_ids[idx + 1]),
            );
        }
        o
    };

    state.ids = pill_ids.clone();

    let on_event = props.on_event.clone();
    let emit = move |event: fn() -> HeaderEvent| {
        let on_event = on_event.clone();
        Handler::new(move |window, cx| on_event(event(), window, cx))
    };

    let page_title = if values.mode == Mode::Classics {
        t("Emulation Games", "Jeux Émulation")
    } else {
        t("PC Games", "Jeux PC")
    };

    let scope_desc = if values.mode == Mode::Classics {
        t(
            "Classics & retro console games",
            "Classiques & jeux consoles rétro",
        )
    } else {
        t("PC & Steam games catalog", "Catalogue de jeux PC & Steam")
    };

    let subtitle = if !values.title.is_empty() {
        format!(
            "{} “{}” · {}: {}",
            t("Search:", "Recherche :"),
            values.title,
            t("Sort", "Tri"),
            localized_sort_label(current_sort.value)
        )
    } else if props.count > 0 {
        format!(
            "{} {} · {} · {}: {}",
            props.count,
            t("games", "jeux"),
            scope_desc,
            t("Sort", "Tri"),
            localized_sort_label(current_sort.value)
        )
    } else {
        format!(
            "{} · {}: {}",
            scope_desc,
            t("Sort", "Tri"),
            localized_sort_label(current_sort.value)
        )
    };

    let mut pills = Vec::with_capacity(pill_ids.len());
    pills.push(filter_pill(
        SEARCH_PILL_ID,
        t("Search", "Rechercher").into(),
        Some("magnifying-glass"),
        props.search_open || !values.title.is_empty(),
        overrides_for(0),
        props.suppress_auto_scroll,
        emit(|| HeaderEvent::ToggleSearch),
    ));
    pills.push(filter_pill(
        FILTERS_BUTTON_ID,
        if active_count == 0 {
            t("Sort & filter", "Trier et filtrer").into()
        } else {
            format!(
                "{} ({})",
                t("Sort & filter", "Trier et filtrer"),
                active_count
            )
            .into()
        },
        Some("funnel"),
        props.filters_open || active_count > 0,
        overrides_for(1),
        props.suppress_auto_scroll,
        emit(|| HeaderEvent::OpenFilters),
    ));
    pills.push(filter_pill(
        CLEAR_FILTERS_ID,
        t("All", "Tout").into(),
        None,
        all_active,
        overrides_for(2),
        props.suppress_auto_scroll,
        emit(|| HeaderEvent::RemoveAll),
    ));

    let mut next_idx = 3;
    for q in quick_list {
        let idx = next_idx;
        next_idx += 1;
        let is_selected = values.strings(q.filter).iter().any(|v| v == &q.value);
        let on_toggle = props.on_event.clone();
        let filter = q.filter;
        let val = q.value.clone();
        let pill_id = pill_ids[idx].clone();
        pills.push(filter_pill(
            pill_id,
            q.label.into(),
            q.icon,
            is_selected,
            overrides_for(idx),
            props.suppress_auto_scroll,
            Handler::new(move |window, cx| {
                on_toggle(
                    HeaderEvent::ToggleQuickFilter(filter, val.clone()),
                    window,
                    cx,
                )
            }),
        ));
    }

    for (chip_i, chip) in visible_chips.into_iter().enumerate() {
        let idx = next_idx + chip_i;
        let on_remove = props.on_event.clone();
        let chip_id = chip_focus_id(chip.filter, &chip.value);
        let label = format!("{} ×", chip.label);
        pills.push(filter_pill(
            chip_id,
            label.into(),
            None,
            true,
            overrides_for(idx),
            props.suppress_auto_scroll,
            Handler::new(move |window, cx| {
                on_remove(HeaderEvent::Remove(chip.clone(), chip_i), window, cx)
            }),
        ));
    }

    div()
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(nav::elements::region_probe(HEADER_CONTROLS_REGION_ID))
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
                        .child(page_title),
                )
                .child(
                    div()
                        .text_size(px(14.))
                        .text_color(theme::text_secondary())
                        .child(subtitle),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(10.))
                .children(pills),
        )
        .into_any_element()
}
