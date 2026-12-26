//! Dev-OS fork: a port's page as Marelle draws it: a wide picture with the
//! title and the buttons, what the player needs, the packs' games, the
//! README, and the facts on the right. The state, the buttons' work and the
//! dialogs are upstream's (mod.rs); a custom theme keeps upstream's page.

use std::time::Instant;

use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, linear_color_stop, linear_gradient,
    prelude::*, px, svg,
};
use hydra_emulators::recompilation as recomp;
use serde_json::Value;

use super::{RecompilationPage, handles, preload, t, with_ctx};
use crate::assets::icon;
use crate::components::button::{ButtonTheme, button};
use crate::components::cover::cover_rounded;
use crate::components::toast;
use crate::marelle::{self, french, say, tag};
use crate::pages::home::marelle_view::chip;
use crate::pages::recomp_words as words;
use crate::theme::{hex, white, with_alpha};
use crate::ui_thread;

const SIDE: f32 = 28.0;
const HERO: f32 = 420.0;
const RADIUS: f32 = 20.0;

fn panel() -> Div {
    div()
        .w_full()
        .p(px(22.))
        .rounded(px(RADIUS))
        .bg(hex(marelle::PANEL))
        .flex()
        .flex_col()
}

fn fact(label: &'static str, value: String) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .py(px(12.))
        .border_b_1()
        .border_color(white(0.08))
        .text_size(px(15.))
        .child(
            div()
                .flex_none()
                .text_color(hex(marelle::MUTE))
                .child(label),
        )
        .child(
            div()
                .min_w_0()
                .text_right()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(marelle::INK))
                .child(value),
        )
}

impl RecompilationPage {
    /// A port of the catalog, not one of Hydra's own.
    pub(super) fn from_catalog(&self) -> bool {
        hydra_recomp::is_catalog_object_id(&self.object_id())
    }

    /// The catalog no longer has it (`recomp_withdrawn`).
    pub(super) fn withdrawn(&self) -> bool {
        self.from_catalog()
            && self.catalog_text("/slug").is_some()
            && self.catalog_text("/repo").is_none()
    }

    fn presentation(&self) -> Option<String> {
        if self.withdrawn() {
            return Some(crate::pages::recomp_withdrawn::note().into());
        }
        self.catalog_text("/blurb")
    }

    /// Whether the installed port is older than the one to download.
    pub(super) fn update_ready(&self) -> bool {
        let latest = self.detail("/version");
        if !self.state.installed {
            return false;
        }
        if self.from_catalog() {
            // the catalog's "1.2" and a release's "v1.2" are the same
            return hydra_recomp::filters::has_update(self.state.version.as_deref(), &latest);
        }
        self.state.version.as_deref() != Some(latest.as_str())
    }

    /// What to say when the port's own launcher has an update to do.
    fn launcher_update(&self) -> Option<String> {
        let latest = self.catalog_text("/game_version")?;
        let item = hydra_recomp::model::CatalogItem {
            own_launcher: self.own_launcher(),
            game_version: Some(latest),
            ..Default::default()
        };
        let built = self.state.version.as_deref();
        let latest = item.update_for(built)?;
        Some(words::launcher_update(built?, latest))
    }

    /// The port installs its authors' launcher, which does the updates.
    pub(super) fn own_launcher(&self) -> bool {
        self.catalog("/own_launcher").and_then(Value::as_bool) == Some(true)
    }

    fn catalog(&self, pointer: &str) -> Option<&Value> {
        self.details
            .as_ref()?
            .get("catalog")?
            .pointer(pointer)
            .filter(|v| !v.is_null())
    }

    pub(super) fn catalog_text(&self, pointer: &str) -> Option<String> {
        self.catalog(pointer)?
            .as_str()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    }

    pub(super) fn render_marelle(
        &mut self,
        page: f32,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let width = page - 9.0 - 2.0 * SIDE;
        let side = (width * 0.3).clamp(290.0, 380.0);
        let main = width - side - 24.0;
        let hero = self.marelle_hero(width, now, window, cx);
        let left = self.marelle_main(main, window, cx);
        let right = self.marelle_side(side, cx);
        div()
            .px(px(SIDE))
            .pt(px(8.))
            .pb(px(SIDE))
            .flex()
            .flex_col()
            .gap(px(24.))
            .child(hero)
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(24.))
                    .child(left)
                    .child(right),
            )
    }

    fn marelle_hero(
        &mut self,
        width: f32,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut actions = self.hero_actions(now, window, cx);
        let idle = !self.state.installed && !self.state.is_installing && self.progress.is_none();
        if self.from_catalog() && idle {
            let at = actions.len().saturating_sub(1);
            actions.insert(
                at,
                button("recomp-link", ButtonTheme::Outline)
                    .glyph("ph-folder-open", 18.)
                    .label(say("I already have it", "J’ai déjà le jeu"))
                    .on_click(cx.listener(|page, _, _, cx| page.link_installed(cx)))
                    .into_any_element(),
            );
        }
        if self.state.installed
            && self.catalog("/mods").is_some()
            && let Some(slug) = self.catalog_text("/slug")
        {
            let at = actions.len().saturating_sub(1);
            actions.insert(
                at,
                button("recomp-mods", ButtonTheme::Outline)
                    .glyph("bp-puzzle-piece", 18.)
                    .label("Mods")
                    .on_click(move |_, _, cx| crate::shell::navigate(&format!("/mods/{slug}"), cx))
                    .into_any_element(),
            );
        }
        let name = self.detail("/name");
        let size = match name.chars().count() {
            0..=18 => 56.,
            19..=32 => 44.,
            _ => 34.,
        };
        let quiet = with_alpha(hex(marelle::SINK), 0.86);
        let ink = hex(marelle::INK);
        let mut tags = vec![tag(
            "Recomp",
            hex(marelle::LILAC),
            hex(marelle::ON_ACCENT),
            13.,
        )];
        if let Some(console) = self.catalog_text("/origin_name") {
            tags.push(tag(console, quiet, ink, 13.));
        }
        if self.state.installed {
            let version = super::format_version(self.state.version.as_deref());
            let installed = say("Installed", "Installé");
            tags.push(tag(
                if version.is_empty() {
                    installed.to_string()
                } else {
                    format!("{installed}, {version}")
                },
                quiet,
                ink,
                13.,
            ));
        }
        let bold = |text: String| div().font_weight(FontWeight::BOLD).child(text);
        let base = self.detail("/game/title");
        let author = self.catalog_text("/author");
        let credit = (!base.is_empty()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .gap_x(px(5.))
                .child(say("Based on", "Basée sur"))
                .child(bold(base))
                .when_some(author, |d, author| {
                    d.child(say("by", "par")).child(bold(author))
                })
        });
        let shade = |angle, from, to| {
            div()
                .absolute()
                .inset_0()
                .rounded(px(RADIUS))
                .bg(linear_gradient(
                    angle,
                    linear_color_stop(with_alpha(hex(marelle::SINK), from), 0.),
                    linear_color_stop(with_alpha(hex(marelle::SINK), to), 1.),
                ))
        };
        div()
            .relative()
            .w(px(width))
            .min_h(px(HERO))
            .rounded(px(RADIUS))
            .overflow_hidden()
            .bg(hex(marelle::PANEL))
            .flex()
            .flex_col()
            .justify_end()
            .children(self.backdrop.clone().map(|image| {
                div()
                    .absolute()
                    .inset_0()
                    .child(cover_rounded(image, RADIUS))
            }))
            .child(shade(90., 0.92, 0.))
            .child(shade(0., 0.6, 0.))
            .child(
                div()
                    .relative()
                    .p(px(32.))
                    .max_w(px((width * 0.78).max(560.)))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .text_size(px(16.))
                    .text_color(ink)
                    .child(div().flex().flex_wrap().gap(px(8.)).children(tags))
                    .child(marelle::title(name, size))
                    .children(credit)
                    .children(self.presentation().map(|text| {
                        div()
                            .max_w(px(620.))
                            .line_height(px(24.))
                            .line_clamp(2)
                            .child(text)
                    }))
                    .children(
                        self.playtime()
                            .filter(|_| self.state.installed)
                            .map(|text| {
                                div()
                                    .text_size(px(14.))
                                    .text_color(hex(marelle::MUTE))
                                    .child(text)
                            }),
                    )
                    .child(
                        div()
                            .pt(px(4.))
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(10.))
                            .children(actions),
                    )
                    // a withdrawn port says why above
                    .when(self.shows_no_file_note() && !self.withdrawn(), |d| {
                        d.child(
                            div()
                                .text_size(px(14.))
                                .text_color(hex(marelle::MUTE))
                                .child(t("no_file_for_this_pc")),
                        )
                    }),
            )
    }

    fn marelle_main(&mut self, width: f32, window: &mut Window, cx: &mut Context<Self>) -> Div {
        // a catalog port has one release and no notes: no tabs
        let tabs = (!self.from_catalog()).then(|| {
            let releases: SharedString = match self.releases.len() {
                0 => t("tab_releases"),
                count => format!("{} ({count})", t("tab_releases")).into(),
            };
            div().flex().gap(px(8.)).children(
                [("about", t("tab_about")), ("releases", releases)].map(|(id, label)| {
                    chip(id, label, self.tab == id).on_click(cx.listener(move |page, _, _, cx| {
                        page.tab = id;
                        cx.notify();
                    }))
                }),
            )
        });
        let column = div()
            .w(px(width))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(28.))
            .children(tabs);
        if self.tab != "about" && !self.from_catalog() {
            return column.child(self.render_releases(width, window, cx));
        }
        let play = self.render_play_section(cx);
        let needs = self.catalog_text("/needs").map(|text| {
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .child(cell("file-20", hex(marelle::RAISED), hex(marelle::INK)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(hex(marelle::INK))
                                .child(say("Your game files", "Vos fichiers du jeu")),
                        )
                        .child(
                            div()
                                .text_size(px(14.))
                                .text_color(hex(marelle::MUTE))
                                .child(words::needs(&text)),
                        ),
                )
        });
        let launcher = self.own_launcher();
        let behind = self.launcher_update();
        // nothing is left of a withdrawn port's project to read
        let about = (!self.withdrawn()).then(|| self.render_about(width, window, cx));
        let reviews = self.render_reviews(width, window, cx);
        column
            .child(
                panel()
                    .gap(px(14.))
                    .text_size(px(16.))
                    .child(marelle::title(
                        say("What you need", "Ce qu’il vous faut"),
                        22.,
                    ))
                    .children(needs)
                    .when(launcher, |d| {
                        d.child(
                            div()
                                .text_size(px(14.))
                                .text_color(hex(marelle::MUTE))
                                .child(words::own_launcher()),
                        )
                    })
                    .children(behind.map(|text| {
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(marelle::CITRON))
                            .child(text)
                    }))
                    // the section keeps its own 16px sides
                    .child(div().mx(px(-16.)).mb(px(-16.)).mt(px(-8.)).child(play)),
            )
            .children(self.pack_games(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .children(about)
                    .children(reviews.map(|r| div().w(px(width)).child(r))),
            )
    }

    /// The games of a pack, each with its own button once installed.
    fn pack_games(&self, cx: &mut Context<Self>) -> Option<Div> {
        let games: Vec<(String, String)> = self
            .catalog("/games")?
            .as_array()?
            .iter()
            .filter_map(|game| {
                let text = |key: &str| Some(game.get(key)?.as_str()?.to_string());
                Some((text("id")?, text("name")?))
            })
            .collect();
        if games.len() < 2 {
            return None;
        }
        let title = if french() {
            format!("{} jeux dans ce portage", games.len())
        } else {
            format!("{} games in this port", games.len())
        };
        let ready = self.state.installed && !self.running && !self.launching;
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(marelle::title(title, 22.))
                .children(games.into_iter().map(|(id, name)| {
                    let element = gpui::ElementId::Name(format!("recomp-pack-{id}").into());
                    div()
                        .min_h(px(68.))
                        .px(px(18.))
                        .py(px(12.))
                        .rounded(px(14.))
                        .bg(hex(marelle::PANEL))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(16.))
                        .child(
                            div()
                                .min_w_0()
                                .text_size(px(16.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(hex(marelle::INK))
                                .child(name),
                        )
                        .when(ready, |d| {
                            d.child(
                                button(element, ButtonTheme::Outline)
                                    .glyph("play", 16.)
                                    .label(t("play"))
                                    .on_click(cx.listener(move |page, _, _, cx| {
                                        page.play_pack(id.clone(), cx)
                                    })),
                            )
                        })
                })),
        )
    }

    fn marelle_side(&mut self, width: f32, cx: &mut Context<Self>) -> Div {
        let mut facts: Vec<(&'static str, String)> = Vec::new();
        let version = self.detail("/version");
        if !version.is_empty() && version != "latest" {
            facts.push((
                say("Latest version", "Dernière version"),
                super::format_version(Some(&version)),
            ));
        }
        let released = self.catalog_text("/released_at").or_else(|| {
            let latest = self.releases.first()?;
            Some(latest.get("publishedAt")?.as_str()?.to_string())
        });
        if let Some(date) = released.and_then(|iso| words::date(&iso)) {
            facts.push((say("Released on", "Publiée le"), date));
        }
        let number = |pointer: &str| {
            self.details
                .as_ref()
                .and_then(|d| d.pointer(pointer))
                .and_then(Value::as_f64)
                .filter(|n| *n > 0.)
                .map(|n| words::count(n as u64))
        };
        if let Some(count) = number("/downloadCount") {
            facts.push((say("Downloads", "Téléchargements"), count));
        }
        if let Some(count) = number("/catalog/stars") {
            facts.push((say("GitHub stars", "Étoiles sur GitHub"), count));
        }
        if let Some(size) = self.catalog_text("/size_label") {
            facts.push((say("Size", "Taille"), words::size(&size)));
        }
        if let Some(genre) = self.catalog_text("/genre") {
            facts.push(("Genre", words::genre(&genre)));
        }
        let systems: Vec<&str> = self
            .details
            .as_ref()
            .and_then(|d| d.get("systems"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|system| match system {
                "windows" => "Windows",
                "linux" => "Linux",
                "macos" => "macOS",
                other => other,
            })
            .collect();
        if !systems.is_empty() {
            facts.push((say("Systems", "Systèmes"), systems.join(", ")));
        }
        if self.catalog("/handheld/ok").and_then(Value::as_bool) == Some(true) {
            let devices: Vec<&str> = self
                .catalog("/handheld/devices")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let value = if devices.is_empty() {
                say("Works", "Compatible").to_string()
            } else {
                devices.join(", ")
            };
            facts.push((say("Handheld", "Console portable"), value));
        }
        let license = self.detail("/license");
        if !license.is_empty() {
            facts.push((say("License", "Licence"), license));
        }

        let tested = (!self.from_catalog()).then(|| {
            panel()
                .child(marelle::title(t("tested_title"), 18.))
                .child(div().mx(px(-16.)).mb(px(-16.)).child(self.tested_body()))
        });

        let mut manage: Vec<AnyElement> = Vec::new();
        let repository = self.detail("/repository/url");
        if !repository.is_empty() {
            manage.push(
                button("recomp-side-github", ButtonTheme::Outline)
                    .map(|b| {
                        if repository.starts_with("https://github.com/") {
                            b.glyph("mark-github-16", 16.)
                                .label(say("Open on GitHub", "Ouvrir sur GitHub"))
                        } else {
                            b.glyph("link-external-14", 14.)
                                .label(say("Project page", "Page du projet"))
                        }
                    })
                    .on_click(move |_, _, _| crate::services::checkout::open_external(&repository))
                    .into_any_element(),
            );
        }
        if self.state.installed {
            let busy = self.running || self.is_preparing();
            manage.push(
                button("recomp-side-folder", ButtonTheme::Outline)
                    .glyph("ph-folder-open", 18.)
                    .label(t("open_folder"))
                    .on_click(cx.listener(|page, _, _, _| page.open_folder()))
                    .into_any_element(),
            );
            manage.push(
                button("recomp-side-uninstall", ButtonTheme::Outline)
                    .disabled(busy)
                    .child(
                        svg()
                            .path(icon("trash-16"))
                            .size(px(16.))
                            .text_color(hex(marelle::CORAL)),
                    )
                    .child(div().text_color(hex(marelle::CORAL)).child(t("uninstall")))
                    .on_click(cx.listener(|page, _, _, cx| page.confirm_uninstall(cx)))
                    .into_any_element(),
            );
        }
        div()
            .w(px(width))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(16.))
            .when(!facts.is_empty(), |d| {
                d.child(
                    panel()
                        .child(marelle::title(say("In short", "En bref"), 22.))
                        .children(facts.into_iter().map(|(label, value)| fact(label, value))),
                )
            })
            .children(tested)
            .when(!manage.is_empty(), |d| {
                d.child(
                    panel()
                        .gap(px(10.))
                        .child(marelle::title(say("Manage", "Gérer"), 18.))
                        .children(manage),
                )
            })
    }

    fn play_pack(&mut self, game: String, cx: &mut Context<Self>) {
        let Some(r) = self.current.clone() else {
            return;
        };
        self.launching = true;
        cx.notify();
        let weak = cx.entity().downgrade();
        let h = handles();
        ui_thread::spawn(
            "recompilation-play-pack",
            move || with_ctx(&h, |ctx| recomp::play_pack_game(ctx, &r, Some(&game))),
            move |result, cx| {
                if !result.ok {
                    log::error!(
                        "Failed to launch a pack's game: {}",
                        result.reason.as_deref().unwrap_or_default()
                    );
                    toast::error(t("play_failed"), cx);
                }
                let _ = weak.update(cx, |page, cx| {
                    page.launching = false;
                    page.refresh_state(cx);
                });
            },
        );
    }

    /// "I already have it": a folder with the port in it.
    fn link_installed(&mut self, cx: &mut Context<Self>) {
        let (object_id, slug) = (self.object_id(), self.slug());
        let weak = cx.entity().downgrade();
        let h = handles();
        ui_thread::spawn(
            "recompilation-link",
            move || {
                let folder = crate::services::file_dialog::FileDialog::new().pick_folder()?;
                let item = preload::find_catalog_item(&object_id, &slug)?;
                Some(crate::pages::recomp_adopt::link_folder(&h, &item, &folder))
            },
            move |linked, cx| {
                match linked {
                    Some(true) => {
                        crate::shell::reload_library(cx);
                        toast::success(say("Your game is linked", "Votre jeu est relié"), cx);
                    }
                    Some(false) => toast::error(
                        say(
                            "No game was found in this folder",
                            "Aucun jeu trouvé dans ce dossier",
                        ),
                        cx,
                    ),
                    None => {}
                }
                let _ = weak.update(cx, |page, cx| page.refresh_state(cx));
            },
        );
    }
}

fn cell(glyph: &str, background: gpui::Rgba, ink: gpui::Rgba) -> Div {
    div()
        .size(px(44.))
        .flex_none()
        .rounded(px(12.))
        .bg(background)
        .flex()
        .items_center()
        .justify_center()
        .child(svg().path(icon(glyph)).size(px(20.)).text_color(ink))
}
