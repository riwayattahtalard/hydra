//! Dev-OS fork: the home page's "Recompilations" section, as in 4.x: the
//! catalog's ports sorted by popularity, stars or date, eight at a time,
//! with "See all" to the catalog page.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    BoxShadow, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use hydra_recomp::model::CatalogItem;
use hydra_recomp::query::{Query, SortBy};

use crate::theme::{self, hex};

const LIMIT: usize = 8;
/// Marelle's grid of covers (home_marelle.rs) shows full rows of them.
const GRID_LIMIT: usize = 24;

fn t(key: &str) -> &'static str {
    let fr = crate::app::i18n().language().starts_with("fr");
    let (en, fr_text) = match key {
        "title" => ("Native PC recompilations", "Recompilations PC natives"),
        "subtitle" => (
            "Console games rebuilt to run natively on PC",
            "Des jeux console reconstruits pour tourner nativement sur PC",
        ),
        "popular" => ("Popular", "Populaires"),
        "stars" => ("Most starred", "Mieux notés"),
        "recent" => ("Recent", "Récents"),
        "see_all" => ("See all", "Voir tout"),
        "loading" => ("Loading…", "Chargement…"),
        _ => ("", ""),
    };
    if fr { fr_text } else { en }
}

pub struct HomeRecomp {
    sort: SortBy,
    items: Option<Vec<CatalogItem>>,
    images: HashMap<String, Option<Arc<gpui::RenderImage>>>,
}

impl HomeRecomp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut section = HomeRecomp {
            // Marelle's chip asks for the new ones
            sort: if crate::sidebar::rail::on() {
                SortBy::Recent
            } else {
                SortBy::Popular
            },
            items: None,
            images: HashMap::new(),
        };
        section.load(cx);
        section
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let sort = self.sort;
        let limit = if crate::sidebar::rail::on() {
            GRID_LIMIT
        } else {
            LIMIT
        };
        let this = cx.entity().downgrade();
        crate::ui_thread::spawn(
            "home-recomp",
            move || {
                let dir = hydra_recomp::default_cache_dir();
                let catalog = match hydra_recomp::fetch::shared_or_disk(&dir) {
                    Some((catalog, _)) => catalog,
                    None => hydra_recomp::fetch::refresh_shared(&hydra_store::http_client(), &dir)
                        .ok()?,
                };
                let query = Query {
                    sort_by: sort,
                    hide_upcoming: true,
                    limit: Some(limit),
                    ..Query::default()
                };
                let result =
                    hydra_recomp::query::run(&catalog, &HashMap::new(), &query, chrono::Utc::now());
                Some(result.items.into_iter().map(|r| r.item).collect::<Vec<_>>())
            },
            move |items, cx| {
                let _ = this.update(cx, |section, cx| {
                    section.items = Some(items.unwrap_or_default());
                    section.request_images(cx);
                    cx.notify();
                });
            },
        );
    }

    fn request_images(&mut self, cx: &mut Context<Self>) {
        let urls: Vec<String> = self
            .items
            .iter()
            .flatten()
            .filter_map(|i| i.cover_url.clone().or_else(|| i.icon_url.clone()))
            .collect();
        for url in urls {
            if self.images.contains_key(&url) {
                continue;
            }
            self.images.insert(url.clone(), None);
            let this = cx.entity().downgrade();
            let key = url.clone();
            let device_w = (220.0 * crate::app::scale()).ceil() as u32;
            crate::images::load_max_width(url, device_w, move |image, cx| {
                let _ = this.update(cx, |section, cx| {
                    section.images.insert(key, Some(image));
                    cx.notify();
                });
            });
        }
    }

    fn pill(&self, sort: SortBy, key: &'static str, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.sort == sort;
        div()
            .id(gpui::ElementId::Name(format!("home-recomp-{key}").into()))
            .h(px(32.))
            .px(px(14.))
            .flex()
            .items_center()
            .rounded(px(999.))
            .border_1()
            .border_color(if active {
                theme::cyan(0.42)
            } else {
                theme::border()
            })
            .bg(if active {
                theme::cyan(0.14)
            } else {
                hex(theme::SURFACE_CARD)
            })
            .text_size(px(theme::SMALL_SIZE))
            .text_color(if active {
                hex(theme::ACCENT_CYAN)
            } else {
                hex(theme::BODY)
            })
            .cursor_pointer()
            .hover(|s| s.border_color(theme::cyan(0.42)))
            .on_click(cx.listener(move |section, _, _, cx| {
                if section.sort != sort {
                    section.sort = sort;
                    section.items = None;
                    section.load(cx);
                    cx.notify();
                }
            }))
            .child(t(key))
    }

    fn card(&self, item: &CatalogItem) -> impl IntoElement {
        let cover = item
            .cover_url
            .as_ref()
            .or(item.icon_url.as_ref())
            .and_then(|url| self.images.get(url).cloned().flatten());
        let search = item.name.clone();
        div()
            .id(gpui::ElementId::Name(
                format!("home-recomp-card-{}", item.slug).into(),
            ))
            .w(px(168.))
            .flex_none()
            .flex()
            .flex_col()
            .rounded(px(18.))
            .overflow_hidden()
            .border_1()
            .border_color(theme::border())
            .bg(hex(theme::SURFACE_CARD))
            .shadow(vec![
                BoxShadow::new(px(0.), px(10.), theme::navy_shadow(0.5)).blur_radius(px(26.)),
            ])
            .cursor_pointer()
            .hover(|s| {
                s.border_color(theme::cyan(0.42))
                    .bg(hex(theme::SURFACE_HOVER))
            })
            .on_click(move |_, _, cx| super::recomp_catalog::open_with_search(&search, cx))
            .child(
                div()
                    .w_full()
                    .h(px(224.))
                    .bg(hex(theme::SURFACE_ELEVATED))
                    .when_some(cover, |d, image| {
                        d.child(crate::components::cover::cover_rounded(image, 0.))
                    }),
            )
            .child(
                div()
                    .p(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(theme::MUTED))
                            .truncate()
                            .child(item.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .truncate()
                            .child(item.origin_name.clone().unwrap_or_default()),
                    ),
            )
    }
}

impl HomeRecomp {
    /// Marelle's grid of covers.
    fn covers(&self) -> gpui::AnyElement {
        use super::home::marelle_view::{columns, cover_grid, cover_tile};
        let Some(items) = &self.items else {
            return div()
                .text_color(hex(theme::SUBTLE))
                .child(t("loading"))
                .into_any_element();
        };
        let (_, width) = columns();
        let tiles = items
            .iter()
            .map(|item| {
                let image = item
                    .cover_url
                    .as_ref()
                    .or(item.icon_url.as_ref())
                    .and_then(|url| self.images.get(url).cloned().flatten());
                let search = item.name.clone();
                cover_tile(
                    gpui::ElementId::Name(format!("home-recomp-cover-{}", item.slug).into()),
                    width,
                    [image, None],
                    crate::marelle::Kind::Recomp,
                    item.name.clone().into(),
                    item.origin_name
                        .clone()
                        .unwrap_or_else(|| "Recomp".into())
                        .into(),
                )
                .on_click(move |_, _, cx| super::recomp_catalog::open_with_search(&search, cx))
                .into_any_element()
            })
            .collect();
        cover_grid(tiles).into_any_element()
    }
}

impl Render for HomeRecomp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if crate::sidebar::rail::on() {
            return self.covers();
        }
        let header = div()
            .flex()
            .items_end()
            .justify_between()
            .flex_wrap()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                gpui::svg()
                                    .path(crate::assets::icon("cpu-16"))
                                    .size(px(18.))
                                    .text_color(hex(theme::ACCENT_CYAN)),
                            )
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(theme::MUTED))
                                    .child(t("title")),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(hex(theme::SUBTLE))
                            .child(t("subtitle")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(self.pill(SortBy::Popular, "popular", cx))
                    .child(self.pill(SortBy::Stars, "stars", cx))
                    .child(self.pill(SortBy::Recent, "recent", cx))
                    .child(
                        crate::components::button(
                            "home-recomp-all",
                            crate::components::ButtonTheme::Outline,
                        )
                        .small(true)
                        .label(t("see_all"))
                        .on_click(|_, _, cx| crate::shell::navigate("/recomp-catalog", cx)),
                    ),
            );
        let body = match &self.items {
            None => div()
                .text_color(hex(theme::SUBTLE))
                .child(t("loading"))
                .into_any_element(),
            Some(items) => div()
                .flex()
                .flex_wrap()
                .gap(px(16.))
                .children(items.iter().map(|item| self.card(item)))
                .into_any_element(),
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.))
            .p(px(20.))
            .rounded(px(14.))
            .border_1()
            .border_color(theme::border())
            .bg(hex(theme::DARK_BACKGROUND))
            .child(header)
            .child(body)
            .into_any_element()
    }
}
