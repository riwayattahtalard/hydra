//! Dev-OS fork: Marelle's Downloads in Big Picture: the running download in
//! one panel with its speed, then what waits on the left and what is done on
//! the right.

use gpui::{
    AnyElement, FontWeight, ImageSource, IntoElement, ObjectFit, ParentElement, Styled,
    StyledImage, Window, div, img, prelude::*, px, relative,
};
use hydra_bp_data::downloads::{DownloadsPageGames, download_cover_image_url};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::library::LibraryGame;

use super::super::library::art::{self, Made};
use super::{
    DownloadsPage, HERO_ACTIONS_REGION_ID, HERO_PAUSE_RESUME_ID, PAGE_REGION_ID, Variant2,
    live_stats, main_focus_id, moves,
};
use crate::big_picture::nav::{self, elements::Group};
use crate::big_picture::theme;
use crate::downloads_face as face;
use crate::marelle;
use crate::theme::hex;

impl DownloadsPage {
    /// The page while there is something to list.
    pub(super) fn render_marelle(
        &mut self,
        games: &DownloadsPageGames,
        window: &mut Window,
    ) -> AnyElement {
        Group::vertical(PAGE_REGION_ID).scope(|| {
            let hero = self.marelle_hero(games.active.as_ref(), window);
            // a card on the move needs the lists it can go to
            let moving = self.move_mode.is_some() || self.drag.as_ref().is_some_and(|d| d.started);
            let queued =
                (moving || !games.queued.is_empty() || games.paused.is_empty()).then(|| {
                    self.marelle_list(
                        marelle::say("Up next", "En attente"),
                        marelle::say("Nothing is waiting.", "Rien n'attend."),
                        &games.queued,
                        Variant2::Queued,
                        window,
                    )
                });
            let paused = (moving || !games.paused.is_empty()).then(|| {
                self.marelle_list(
                    marelle::say("Paused", "En pause"),
                    marelle::say("Drop here to pause.", "Déposez ici pour mettre en pause."),
                    &games.paused,
                    Variant2::Paused,
                    window,
                )
            });
            let completed = self.marelle_list(
                marelle::say("Completed", "Terminés"),
                marelle::say("Nothing yet.", "Rien pour l'instant."),
                &games.completed,
                Variant2::Completed,
                window,
            );
            let column = || div().flex_1().min_w_0().flex().flex_col().gap(px(26.));
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(26.))
                .px(px(theme::spacing(16.)))
                .pt(px(theme::HEADER_HEIGHT + 14.))
                .pb(px(40.))
                .child(nav::elements::region_probe(PAGE_REGION_ID))
                .child(hero)
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(24.))
                        .child(column().children(queued).children(paused))
                        .child(column().child(completed)),
                )
                .into_any_element()
        })
    }

    fn marelle_hero(&mut self, active: Option<&LibraryGame>, window: &mut Window) -> AnyElement {
        let aimed = self
            .drag
            .as_ref()
            .is_some_and(|d| d.target == Some(hydra_bp_data::download_moves::Target::Hero));
        let panel = div()
            .relative()
            .w_full()
            .rounded(px(22.))
            .bg(hex(if aimed {
                marelle::RAISED
            } else {
                marelle::PANEL
            }))
            .child(moves::rect_probe(&self.drop_rects, |r| &mut r.hero));
        let Some(game) = active else {
            return panel
                .p(px(26.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(marelle::title(
                    marelle::say("Nothing is downloading", "Rien ne se télécharge"),
                    28.,
                ))
                .child(
                    div()
                        .text_size(px(16.))
                        .text_color(hex(marelle::MUTE))
                        .child(marelle::say(
                            "Resume a waiting game, or pick one in PC games.",
                            "Reprenez un jeu en attente, ou choisissez-en un dans Jeux PC.",
                        )),
                )
                .into_any_element();
        };
        let stats = live_stats(active);
        let scale = window.scale_factor();
        let page_w = f32::from(window.viewport_size().width);
        let (art_w, art_h) = ((page_w * 0.29).clamp(260., 460.), 216.);
        let (cw, ch) = (
            (art_w * scale).round() as u32,
            (art_h * scale).round() as u32,
        );
        let cover = download_cover_image_url(game).map(|src| {
            art::picture(
                &format!("bp-dl-panel:{cw}x{ch}:{src}"),
                &src,
                move |image| {
                    Made::from(art::cover_fill_box(
                        &image,
                        cw,
                        ch,
                        art::Snap::img_dest(0., 0., art_w, art_h, scale),
                    ))
                },
            )
        });
        let number = |key: &str| {
            game.download()
                .and_then(|d| d.get(key))
                .and_then(serde_json::Value::as_f64)
        };
        let whole = number("fileSize");
        let done = whole.map_or(number("bytesDownloaded").unwrap_or(0.), |w| {
            w * stats.progress
        });
        let paused = game.download_status() == Some("paused");
        let note = if paused {
            marelle::say("Paused", "En pause").to_string()
        } else if stats.eta == "--" {
            stats.downloader.clone().unwrap_or_default()
        } else {
            stats.eta.clone()
        };
        let small = |text: String| div().whitespace_nowrap().child(text);
        let buttons = self.hero_buttons(game, None, window);
        panel
            .p(px(24.))
            .flex()
            .gap(px(28.))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w(px(art_w))
                    .h(px(art_h))
                    .rounded(px(16.))
                    .overflow_hidden()
                    .bg(hex(marelle::RAISED))
                    .children(cover.and_then(|c| c.image()).map(|image| {
                        img(ImageSource::Render(image))
                            .absolute()
                            .inset_0()
                            .size_full()
                            .rounded(px(16.))
                            .object_fit(ObjectFit::Fill)
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(20.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        marelle::title(game.title().to_string(), 34.)
                                            .line_height(relative(1.25))
                                            .truncate(),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(17.))
                                            .text_color(hex(marelle::MUTE))
                                            .child(note),
                                    ),
                            )
                            .child(
                                marelle::title(face::percent(stats.progress), 46.)
                                    .flex_none()
                                    .text_color(hex(marelle::CITRON)),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .items_end()
                            .py(px(14.))
                            .child(face::bars(stats.speed_history, 64.)),
                    )
                    .child(face::progress(stats.progress as f32, 8.))
                    .child(
                        div()
                            .pt(px(14.))
                            .flex()
                            .items_center()
                            .gap(px(24.))
                            .text_size(px(16.))
                            .text_color(hex(marelle::MUTE))
                            .child(small(face::transfer(done, whole)))
                            .when(!paused, |d| d.child(small(face::units(&stats.speed))))
                            .children(stats.seeds_peers.map(|(seeds, peers)| {
                                small(format!(
                                    "{} {}",
                                    seeds + peers,
                                    marelle::say("peers", "pairs")
                                ))
                            }))
                            .child(div().flex_1())
                            .child(buttons),
                    ),
            )
            .into_any_element()
    }

    /// The running download's two buttons.
    pub(super) fn hero_buttons_group(&self, pause: AnyElement, cancel: AnyElement) -> AnyElement {
        Group::horizontal(HERO_ACTIONS_REGION_ID).scope(|| {
            div()
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(12.))
                .child(nav::elements::region_probe(HERO_ACTIONS_REGION_ID))
                .child(pause)
                .child(cancel)
                .into_any_element()
        })
    }

    fn marelle_list(
        &mut self,
        title: &'static str,
        empty: &'static str,
        games: &[LibraryGame],
        variant: Variant2,
        window: &mut Window,
    ) -> AnyElement {
        use hydra_bp_data::download_moves::Target;
        let aimed = self.drag.as_ref().and_then(|d| d.target).is_some_and(|t| {
            matches!(
                (variant, t),
                (Variant2::Queued, Target::Queue(0)) | (Variant2::Paused, Target::Paused(0))
            )
        });
        let probe = match variant {
            Variant2::Queued => {
                Some(moves::rect_probe(&self.drop_rects, |r| &mut r.queue).into_any_element())
            }
            Variant2::Paused => {
                Some(moves::rect_probe(&self.drop_rects, |r| &mut r.paused).into_any_element())
            }
            Variant2::Completed => None,
        };
        let region = match variant {
            Variant2::Queued => "downloads-section-queued",
            Variant2::Paused => "downloads-section-paused",
            Variant2::Completed => "downloads-section-downloads-completed",
        };
        let list = Group::vertical(region).generated().scope(|| {
            let cards: Vec<AnyElement> = games
                .iter()
                .map(|game| self.render_card(game, variant, window))
                .collect();
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(12.))
                .children(probe)
                .child(nav::elements::region_probe(region))
                .when(games.is_empty(), |d| {
                    d.child(
                        div()
                            .h(px(84.))
                            .px(px(20.))
                            .flex()
                            .items_center()
                            .rounded(px(18.))
                            .bg(hex(if aimed {
                                marelle::RAISED
                            } else {
                                marelle::SINK
                            }))
                            .text_size(px(16.))
                            .text_color(hex(marelle::MUTE))
                            .child(empty),
                    )
                })
                .children(cards)
                .into_any_element()
        });
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(marelle::title(title, 22.))
            .child(list)
            .into_any_element()
    }

    /// Where the pad goes from a card or the panel: down each column, across
    /// between them.
    pub(super) fn marelle_overrides(&self, focus_id: &str) -> Option<FocusOverrides> {
        let ids = |list: &[LibraryGame]| -> Vec<String> {
            list.iter().map(|g| main_focus_id(g.id())).collect()
        };
        let mut waiting = ids(&self.shown.queued);
        waiting.extend(ids(&self.shown.paused));
        let done = ids(&self.shown.completed);
        let hero = self.shown.active.as_ref().map(|_| HERO_PAUSE_RESUME_ID);
        let item = |id: &String| FocusOverrideTarget::item(id.clone());
        if hero == Some(focus_id) {
            let down = waiting.first().or(done.first()).map(item);
            return Some(FocusOverrides::new().with(
                FocusDirection::Down,
                down.unwrap_or(FocusOverrideTarget::Block),
            ));
        }
        let place = |list: &[String]| list.iter().position(|id| id == focus_id);
        let (own, other, index, side, away) = match (place(&waiting), place(&done)) {
            (Some(i), _) => (
                &waiting,
                &done,
                i,
                FocusDirection::Right,
                FocusDirection::Left,
            ),
            (_, Some(i)) => (
                &done,
                &waiting,
                i,
                FocusDirection::Left,
                FocusDirection::Right,
            ),
            _ => return None,
        };
        let mut overrides = FocusOverrides::new()
            .with(
                FocusDirection::Down,
                own.get(index + 1).map_or(FocusOverrideTarget::Block, item),
            )
            .with(
                side,
                other
                    .get(index)
                    .or(other.last())
                    .map_or(FocusOverrideTarget::Block, item),
            )
            .with(away, FocusOverrideTarget::Block);
        let up = match index {
            0 => hero.map(FocusOverrideTarget::item),
            i => Some(item(&own[i - 1])),
        };
        if let Some(up) = up {
            overrides = overrides.with(FocusDirection::Up, up);
        }
        Some(overrides)
    }
}

/// A card's name over its note.
pub(super) fn copy(title: &str, note: String) -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .truncate()
                .text_size(px(18.))
                .line_height(relative(1.3))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(marelle::INK))
                .child(title.to_string()),
        )
        .child(
            div()
                .truncate()
                .text_size(px(15.))
                .line_height(relative(1.3))
                .text_color(hex(marelle::MUTE))
                .child(note),
        )
        .into_any_element()
}
