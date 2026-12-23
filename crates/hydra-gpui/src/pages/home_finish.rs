//! Dev-OS fork: the home page's "To finish" (services/to_finish.rs): one
//! row of covers, with how long each story still takes. Nothing is drawn
//! while no game is marked "playing" or "to play".

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyElement, Context, IntoElement, ParentElement, Render, RenderImage,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use super::home::marelle_view::{columns, cover_grid, cover_tile};
use crate::marelle::{self, Kind, say};
use crate::services::to_finish;

pub struct HomeFinish {
    images: HashMap<String, Option<Arc<RenderImage>>>,
}

impl HomeFinish {
    pub fn new(_: &mut Context<Self>) -> Self {
        HomeFinish {
            images: HashMap::new(),
        }
    }

    fn image(&mut self, url: &str, width: f32, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        if let Some(image) = self.images.get(url) {
            return image.clone();
        }
        self.images.insert(url.to_string(), None);
        let (this, key) = (cx.entity().downgrade(), url.to_string());
        let device = (width * crate::app::scale()).ceil() as u32;
        crate::images::load_max_width(url.to_string(), device, move |image, cx| {
            let _ = this.update(cx, |section, cx| {
                section.images.insert(key, Some(image));
                cx.notify();
            });
        });
        None
    }
}

impl Render for HomeFinish {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (columns, width) = columns();
        let games = to_finish::list(&crate::app::library(), columns);
        if games.is_empty() {
            return div();
        }
        let tiles: Vec<AnyElement> = games
            .into_iter()
            .enumerate()
            .map(|(i, game)| {
                let image = game
                    .cover
                    .as_ref()
                    .and_then(|url| self.image(url, width, cx));
                let path = game.path();
                cover_tile(
                    ("home-finish", i),
                    width,
                    [None, image],
                    Kind::of(&game.shop, &game.object_id),
                    game.title.into(),
                    game.line.into(),
                )
                .on_click(move |_, _, cx| crate::shell::navigate(&path, cx))
                .into_any_element()
            })
            .collect();
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(marelle::title(say("To finish", "À finir"), 24.))
            .child(cover_grid(tiles))
    }
}
