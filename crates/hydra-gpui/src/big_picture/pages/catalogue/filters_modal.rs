//! Recompilations-style slide-over right-hand "Trier et filtrer" drawer
//! for Big Picture PC Games & Emulation Games.

use std::rc::Rc;

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, ScrollHandle, SharedString,
    Styled, Window, div, px,
};
use hydra_bp_nav::screen_actions::ScreenActionDefinition;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use super::CataloguePage;
use super::data::{FilterType, Mode, SORT_OPTIONS, Update, js_number};
use super::header::{FILTERS_BUTTON_ID, localized_sort_label};
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::filter_panel;
use crate::big_picture::components::input::{Input, InputState};
use crate::big_picture::nav::{
    self, Handler,
    elements::{Group, Layer},
};
use crate::big_picture::theme;

const DRAWER_LAYER_ID: &str = "catalogue-filter-drawer-layer";
const DRAWER_REGION_ID: &str = "catalogue-filter-drawer-region";
const DRAWER_SCROLL_ID: &str = "catalogue-filter-drawer-scroll";
const DRAWER_SORT_ID: &str = "catalogue-drawer-sort";
const DRAWER_RESET_ID: &str = "catalogue-drawer-reset";
const DRAWER_CLOSE_ID: &str = "catalogue-drawer-close";
const DRAWER_BACK_ID: &str = "catalogue-drawer-back";
const DRAWER_SEARCH_ID: &str = "catalogue-drawer-search";
const MAX_VISIBLE_OPTIONS: usize = 120;

fn is_fr() -> bool {
    crate::app::i18n().language().starts_with("fr")
}

fn t<'a>(en: &'a str, fr: &'a str) -> &'a str {
    if is_fr() { fr } else { en }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawerPicker {
    Sort,
    Filter(FilterType),
}

#[derive(Default)]
pub struct FiltersModal {
    pub visible: bool,
    pub picker: Option<DrawerPicker>,
    search: Option<Rc<InputState>>,
    search_query: String,
    scroll: ScrollHandle,
}

fn page_handler(
    page: &CataloguePage,
    f: impl Fn(&mut CataloguePage, &mut Window, &mut Context<BigPicture>) + 'static,
) -> Handler {
    let this = page.this.clone();
    let f = Rc::new(f);
    Handler::new(move |window, cx| {
        let this = this.clone();
        let f = f.clone();
        window.defer(cx, move |window, cx| {
            let _ = this.update(cx, |root, cx| {
                f(&mut root.pages.catalogue, window, cx);
                cx.notify();
            });
        });
    })
}

fn filter_icon(filter: FilterType) -> &'static str {
    match filter {
        FilterType::Platforms => "game-controller",
        FilterType::Genres => "bookmark-simple",
        FilterType::Tags => "sparkle",
        FilterType::DownloadSourceFingerprints => "squares-four",
        FilterType::Developers => "fe-file-code",
        FilterType::Publishers => "books",
    }
}

fn filter_title(filter: FilterType) -> &'static str {
    match filter {
        FilterType::Platforms => t("Consoles", "Consoles"),
        FilterType::Genres => t("Genres", "Genres"),
        FilterType::Tags => t("Tags", "Tags"),
        FilterType::DownloadSourceFingerprints => t("Download sources", "Sources"),
        FilterType::Developers => t("Developers", "Développeurs"),
        FilterType::Publishers => t("Publishers", "Éditeurs"),
    }
}

fn filter_empty_label(filter: FilterType) -> &'static str {
    match filter {
        FilterType::Platforms | FilterType::DownloadSourceFingerprints => t("All", "Toutes"),
        _ => t("All", "Tous"),
    }
}

fn drawer_row(
    id: impl Into<String>,
    icon_name: &'static str,
    title: impl Into<SharedString>,
    value: impl Into<SharedString>,
    active_accent: bool,
    overrides: FocusOverrides,
    handler: Handler,
) -> AnyElement {
    let opens = !matches!(icon_name, "circle" | "check-circle-fill" | "trash");
    filter_panel::row(
        &id.into(),
        icon_name,
        title,
        value,
        active_accent,
        opens,
        overrides,
        handler,
    )
}

fn drawer_pill(
    id: &'static str,
    label: SharedString,
    leading_icon: Option<&'static str>,
    active: bool,
    overrides: FocusOverrides,
    handler: Handler,
) -> AnyElement {
    filter_panel::button(
        id,
        label,
        leading_icon,
        if active {
            filter_panel::Tone::Main
        } else {
            filter_panel::Tone::Quiet
        },
        active,
        overrides,
        handler,
    )
}

fn chain_overrides(ids: &[String], index: usize) -> FocusOverrides {
    let mut o = FocusOverrides::new();
    if index > 0 {
        o = o.with(
            FocusDirection::Up,
            FocusOverrideTarget::item(&ids[index - 1]),
        );
    }
    if index + 1 < ids.len() {
        o = o.with(
            FocusDirection::Down,
            FocusOverrideTarget::item(&ids[index + 1]),
        );
    }
    o
}

impl CataloguePage {
    pub(super) fn show_filters(&mut self) {
        self.filters.visible = true;
        self.filters.picker = None;
        self.filters.search_query.clear();
    }

    fn hide_filters(&mut self, window: &mut Window) {
        self.filters.visible = false;
        self.filters_open = false;
        self.filters.picker = None;
        self.filters.search_query.clear();
        nav::set_focus(FILTERS_BUTTON_ID, window);
    }

    pub(super) fn filter_types(&self) -> Vec<FilterType> {
        match self.values.mode {
            Mode::Classics => super::data::CLASSICS_FILTER_TYPES.to_vec(),
            Mode::Modern => super::data::MODERN_FILTER_TYPES.to_vec(),
        }
    }

    fn ensure_drawer_search(&mut self, cx: &mut Context<BigPicture>) -> Rc<InputState> {
        if let Some(state) = &self.filters.search {
            return state.clone();
        }
        let state = Rc::new(InputState::new(cx));
        let text = state.text.clone();
        let this = self.this.clone();
        cx.subscribe(
            &text,
            move |root: &mut BigPicture, st, _: &gpui_elements::editable_text::TextChanged, cx| {
                let value = st.read(cx).as_str().to_string();
                let page = &mut root.pages.catalogue;
                if page.filters.search_query != value {
                    page.filters.search_query = value;
                    page.filters.scroll.set_offset(gpui::point(px(0.), px(0.)));
                    cx.notify();
                }
            },
        )
        .detach();
        let _ = this;
        self.filters.search = Some(state.clone());
        state
    }

    fn clear_drawer_search(&mut self, cx: &mut Context<BigPicture>) {
        self.filters.search_query.clear();
        if let Some(state) = &self.filters.search {
            state.set_value("", cx);
        }
        self.filters.scroll.set_offset(gpui::point(px(0.), px(0.)));
    }

    fn filter_summary(&self, filter: FilterType) -> (String, bool) {
        let selected = self.values.strings(filter);
        if selected.is_empty() {
            return (filter_empty_label(filter).to_string(), false);
        }
        let entries = self.meta.entries(filter, self.values.mode);
        let mut labels: Vec<String> = selected
            .iter()
            .map(|val| {
                entries
                    .iter()
                    .find(|(_, v)| v == val)
                    .map(|(l, _)| l.clone())
                    .unwrap_or_else(|| val.clone())
            })
            .collect();
        if labels.len() == 1 {
            (labels.remove(0), true)
        } else {
            let first = labels[0].clone();
            (format!("{first} +{}", labels.len() - 1), true)
        }
    }

    /// Renders the Recompilations-style slide-over "Trier et filtrer" drawer.
    pub(super) fn render_filters_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> Option<AnyElement> {
        if !self.filters_open || !self.filters.visible {
            return None;
        }
        let picker = self.filters.picker;
        let search_state = self.ensure_drawer_search(cx);
        let search_query = self.filters.search_query.clone();

        let mut actions = nav::ScreenActionSet::default();
        actions.press.b = Some(ScreenActionDefinition::Handler(page_handler(
            self,
            |page, window, cx| {
                if page.filters.picker.is_some() {
                    page.clear_drawer_search(cx);
                    filter_panel::focus_when_drawn(match page.filters.picker.take() {
                        Some(DrawerPicker::Filter(f)) => {
                            format!("catalogue-drawer-filter-{}", f.key())
                        }
                        _ => DRAWER_SORT_ID.to_string(),
                    });
                } else {
                    page.hide_filters(window);
                }
            },
        )));
        nav::screen_actions("catalogue-filter-drawer", actions);

        let initial_focus = match picker {
            None => DRAWER_SORT_ID.to_string(),
            Some(DrawerPicker::Sort) => format!("catalogue-drawer-sort-{}", self.values.sort),
            Some(DrawerPicker::Filter(_)) => DRAWER_BACK_ID.to_string(),
        };

        let close_backdrop = page_handler(self, |page, window, _| page.hide_filters(window));

        let drawer = Layer::new(DRAWER_LAYER_ID)
            .root_region(DRAWER_REGION_ID)
            .initial_focus(initial_focus)
            .scope(|| {
                nav::elements::without_region(|| {
                    Group::vertical(DRAWER_REGION_ID).scope(|| {
                        nav::elements::in_scroll(DRAWER_SCROLL_ID, || {
                            let body: Vec<AnyElement> = match picker {
                                None => self.render_drawer_main(window),
                                Some(DrawerPicker::Sort) => self.render_drawer_sort(),
                                Some(DrawerPicker::Filter(filter)) => self.render_drawer_filter(
                                    filter,
                                    &search_state,
                                    &search_query,
                                    window,
                                ),
                            };
                            filter_panel::panel(
                                "catalogue-filter-drawer-backdrop",
                                DRAWER_REGION_ID,
                                DRAWER_SCROLL_ID,
                                &self.filters.scroll,
                                close_backdrop,
                                body,
                                window,
                            )
                        })
                    })
                })
            });

        Some(drawer)
    }

    fn render_drawer_main(&self, _window: &mut Window) -> Vec<AnyElement> {
        let filter_types = self.filter_types();
        let mut ids: Vec<String> = vec![DRAWER_SORT_ID.to_string()];
        for f in &filter_types {
            ids.push(format!("catalogue-drawer-filter-{}", f.key()));
        }
        ids.push(DRAWER_RESET_ID.to_string());
        ids.push(DRAWER_CLOSE_ID.to_string());

        let sort_opt = self.values.sort_option();
        let sort_active = self.values.sort != 0;

        let mut rows: Vec<AnyElement> = Vec::with_capacity(ids.len() + 1);
        rows.push(filter_panel::title(t("Sort and filter", "Trier et filtrer")).into_any_element());

        rows.push(drawer_row(
            DRAWER_SORT_ID,
            "sort-ascending",
            t("Sort by", "Trier"),
            localized_sort_label(sort_opt.value),
            sort_active,
            chain_overrides(&ids, 0),
            page_handler(self, |page, _, cx| {
                page.filters.picker = Some(DrawerPicker::Sort);
                page.clear_drawer_search(cx);
                let target = format!("catalogue-drawer-sort-{}", page.values.sort);
                filter_panel::focus_when_drawn(target);
            }),
        ));

        for (i, filter) in filter_types.iter().enumerate() {
            let (summary, active) = self.filter_summary(*filter);
            let f = *filter;
            let row_id = ids[1 + i].clone();
            rows.push(drawer_row(
                row_id,
                filter_icon(f),
                filter_title(f),
                summary,
                active,
                chain_overrides(&ids, 1 + i),
                page_handler(self, move |page, _, cx| {
                    page.filters.picker = Some(DrawerPicker::Filter(f));
                    page.clear_drawer_search(cx);
                    filter_panel::focus_when_drawn(DRAWER_BACK_ID);
                }),
            ));
        }

        let reset_idx = 1 + filter_types.len();
        rows.push(drawer_row(
            DRAWER_RESET_ID,
            "trash",
            t("Clear all filters", "Tout effacer"),
            t("Reset to default", "Réinitialiser"),
            false,
            chain_overrides(&ids, reset_idx),
            page_handler(self, |page, _, cx| {
                page.clear_all_filters(cx);
            }),
        ));

        let close_idx = reset_idx + 1;
        rows.push(
            div()
                .pt(px(8.))
                .child(drawer_pill(
                    DRAWER_CLOSE_ID,
                    t("Close", "Fermer").into(),
                    None,
                    true,
                    chain_overrides(&ids, close_idx),
                    page_handler(self, |page, window, _| {
                        page.hide_filters(window);
                    }),
                ))
                .into_any_element(),
        );

        rows
    }

    fn render_drawer_sort(&self) -> Vec<AnyElement> {
        let mut ids: Vec<String> = vec![DRAWER_BACK_ID.to_string()];
        for i in 0..SORT_OPTIONS.len() {
            ids.push(format!("catalogue-drawer-sort-{i}"));
        }

        let mut rows: Vec<AnyElement> = Vec::with_capacity(ids.len() + 1);
        rows.push(
            {
                filter_panel::start_order();
                div()
            }
            .pb(px(8.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(drawer_pill(
                DRAWER_BACK_ID,
                t("Back", "Retour").into(),
                Some("arrow-left"),
                false,
                chain_overrides(&ids, 0),
                page_handler(self, |page, _, cx| {
                    page.filters.picker = None;
                    page.clear_drawer_search(cx);
                    filter_panel::focus_when_drawn(DRAWER_SORT_ID);
                }),
            ))
            .child(
                div()
                    .text_size(px(20.))
                    .font_family(crate::marelle::title_font())
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::text())
                    .child(t("Sort by", "Trier")),
            )
            .into_any_element(),
        );

        for (i, opt) in SORT_OPTIONS.iter().enumerate() {
            let active = self.values.sort == i;
            let row_id = ids[1 + i].clone();
            rows.push(drawer_row(
                row_id,
                if active {
                    "check-circle-fill"
                } else {
                    "circle"
                },
                localized_sort_label(opt.value),
                if active {
                    t("Selected", "Sélectionné")
                } else {
                    ""
                },
                active,
                chain_overrides(&ids, 1 + i),
                page_handler(self, move |page, _, cx| {
                    page.set_sort_index(i, cx);
                    page.filters.picker = None;
                    filter_panel::focus_when_drawn(DRAWER_SORT_ID);
                }),
            ));
        }
        rows
    }

    fn render_drawer_filter(
        &self,
        filter: FilterType,
        search_state: &InputState,
        search_query: &str,
        window: &mut Window,
    ) -> Vec<AnyElement> {
        let selected = self.values.strings(filter);
        let all_entries = self.meta.entries(filter, self.values.mode);
        let query_lower = search_query.trim().to_lowercase();

        let mut matching: Vec<(String, String, bool)> = all_entries
            .into_iter()
            .filter(|(label, _)| {
                query_lower.is_empty() || label.to_lowercase().contains(&query_lower)
            })
            .map(|(label, value)| {
                let checked = selected.iter().any(|s| s == &value);
                (label, value, checked)
            })
            .collect();
        // Selected items float to the top when not searching so they are easy to uncheck
        if query_lower.is_empty() {
            matching.sort_by_key(|(_, _, checked)| !*checked);
        }
        let truncated = matching.len() > MAX_VISIBLE_OPTIONS;
        matching.truncate(MAX_VISIBLE_OPTIONS);

        let mut ids: Vec<String> = vec![DRAWER_BACK_ID.to_string()];
        for (_, val, _) in &matching {
            ids.push(format!("catalogue-drawer-opt:{}:{val}", filter.key()));
        }

        let mut rows: Vec<AnyElement> = Vec::with_capacity(matching.len() + 4);
        rows.push(
            {
                filter_panel::start_order();
                div()
            }
            .pb(px(6.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(drawer_pill(
                DRAWER_BACK_ID,
                t("Back", "Retour").into(),
                Some("arrow-left"),
                false,
                chain_overrides(&ids, 0),
                page_handler(self, move |page, _, cx| {
                    page.filters.picker = None;
                    page.clear_drawer_search(cx);
                    let target = format!("catalogue-drawer-filter-{}", filter.key());
                    filter_panel::focus_when_drawn(target);
                }),
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(20.))
                    .font_family(crate::marelle::title_font())
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::text())
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(filter_title(filter)),
            )
            .into_any_element(),
        );

        let input_el = Input {
            state: search_state,
            focus_id: DRAWER_SEARCH_ID,
            placeholder: t("Search...", "Rechercher...").into(),
            icon_left: Some("magnifying-glass"),
            navigation_overrides: None,
            collapsed: false,
        }
        .render(window);
        rows.push(div().pb(px(4.)).child(input_el).into_any_element());

        if matching.is_empty() {
            rows.push(
                div()
                    .py(px(20.))
                    .text_size(px(13.))
                    .text_color(theme::text_secondary())
                    .child(if filter == FilterType::DownloadSourceFingerprints {
                        t(
                            "No download sources added in Settings yet.",
                            "Aucune source configurée dans Paramètres.",
                        )
                    } else {
                        t("No options found.", "Aucune option trouvée.")
                    })
                    .into_any_element(),
            );
        } else {
            for (idx, (label, value, checked)) in matching.into_iter().enumerate() {
                let id = ids[1 + idx].clone();
                let val_clone = value.clone();
                rows.push(drawer_row(
                    id,
                    if checked {
                        "check-circle-fill"
                    } else {
                        "circle"
                    },
                    label,
                    if checked { t("Active", "Activé") } else { "" },
                    checked,
                    chain_overrides(&ids, 1 + idx),
                    page_handler(self, move |page, _, cx| {
                        page.toggle_filter_value(filter, &val_clone, cx);
                    }),
                ));
            }
            if truncated {
                rows.push(
                    div()
                        .pt(px(6.))
                        .text_size(px(12.))
                        .text_color(theme::text_secondary())
                        .child(t(
                            "Type above to filter all results.",
                            "Tapez ci-dessus pour filtrer toute la liste.",
                        ))
                        .into_any_element(),
                );
            }
        }
        rows
    }
}

/// Keeps numeric tags clean for URL serialization.
#[allow(dead_code)]
fn _keep_js_number_used(v: f64) -> String {
    js_number(v)
}

#[allow(dead_code)]
fn _keep_update_used(u: Update) -> Update {
    u
}
