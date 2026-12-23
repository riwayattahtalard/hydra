//! The game page's hero: the game's hero art (the library hero's layers
//! and animated hero image), its logo or title, the short description and
//! the actions.

use gpui::{
    AnyElement, FontWeight, ImageSource, IntoElement, ObjectFit, ParentElement, Rgba, Styled,
    StyledImage, Window, div, img, prelude::*, px,
};
use hydra_bp_data::Obj;
use hydra_bp_data::helpers::preferred_assets::resolve_preferred_game_assets;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::library::LibraryGame;

use super::super::library::art::{self, Made, Premul};
use super::super::library::hero::{
    HeroState, background_layers, overlay_gradient, vertical_divider,
};
use super::ids;
use crate::big_picture::components::button::{Button, Size, Variant};
use crate::big_picture::components::exact;
use crate::big_picture::nav::{self, Handler, elements::Group, layout as nav_ids};
use crate::big_picture::theme;

/// The hero's height.
pub const HERO_HEIGHT: f32 = 620.;

pub struct HeroProps<'a> {
    pub shop_details: &'a Obj,
    /// The game as the hero presents it.
    pub game: Option<&'a LibraryGame>,
    /// The operational copy.
    pub operational: Option<&'a LibraryGame>,
    pub download_game: Option<&'a LibraryGame>,
    pub is_game_running: bool,
    pub can_add_to_library: bool,
    /// Where down leads (a block when nothing does).
    pub down: FocusOverrideTarget,
    pub sidebar_entry: FocusOverrideTarget,
    /// The cloud save button's icon and label, when it shows.
    pub cloud: Option<(&'static str, gpui::SharedString)>,
    /// Dev-OS fork: the player's figures (Marelle's card), and the shop and
    /// the id of the game.
    pub facts: super::marelle::Facts,
    pub identity: (&'a str, &'a str),
    /// Opens the download modal.
    pub on_download: Handler,
    /// Opens the game settings modal.
    pub on_open_settings: Handler,
    /// Toggles the favorite (a write through the main app's `set_favorite`).
    pub on_toggle_favorite: Handler,
    /// Adds the game to the library (a write through the main app's
    /// `add_to_library`).
    pub on_add_to_library: Handler,
    /// The finished download's steps: extract, install, select the
    /// executable.
    pub on_extract: Handler,
    pub on_install: Handler,
    pub on_select_executable: Handler,
}

pub fn render(state: &mut HeroState, mut props: HeroProps, window: &mut Window) -> AnyElement {
    let scale = window.scale_factor();
    // the hero spans the full page width
    let width = f32::from(window.viewport_size().width).max(1.);
    let hero_height = super::marelle::hero_height(window);
    let (device_w, device_h) = (
        (width * scale).round() as u32,
        (hero_height * scale).round() as u32,
    );
    let assets_obj = props
        .shop_details
        .get("assets")
        .and_then(serde_json::Value::as_object);
    let assets = resolve_preferred_game_assets(props.game.map(|g| &*g.0), assets_obj);
    let (layers, dominant) = background_layers(state, &assets.hero_src, device_w, device_h, window);

    // background: a 180deg gradient into Ocean Slate-Navy (#0b1119)
    let shell_bg = art::art(&format!("bp-game-hero-shell:{device_h}"), move |_| {
        Some(Made::from(art::linear_gradient_image(
            1,
            device_h,
            180.,
            &[
                (Premul::rgba(16, 26, 39, 1.), 0.),
                (Premul::rgba(11, 17, 25, 1.), 1.),
            ],
            &[None],
        )))
    });
    let overlay = overlay_gradient(device_h);
    let fill = |image| {
        img(ImageSource::Render(image))
            .absolute()
            .inset_0()
            .size_full()
            .object_fit(ObjectFit::Fill)
    };

    let facts = std::mem::take(&mut props.facts);
    let content = overlay_content(
        &props,
        &assets.logo_src,
        &assets.assets.title,
        dominant,
        facts,
        window,
    );
    div()
        .id("game-hero")
        .relative()
        .flex_none()
        .w_full()
        .h(px(hero_height))
        .overflow_hidden()
        .children(shell_bg.image().map(fill))
        .child(nav::elements::region_probe(ids::HERO_ACTIONS_REGION_ID))
        .children(layers)
        .children(overlay.image().map(fill))
        .child(content)
        .into_any_element()
}

/// The hero's overlay.
fn overlay_content(
    props: &HeroProps,
    logo_src: &str,
    title: &str,
    dominant: Option<Rgba>,
    facts: super::marelle::Facts,
    window: &mut Window,
) -> AnyElement {
    let scale = window.scale_factor();
    // the logo: 337px wide, at most 50%, its height following
    let logo = (!logo_src.is_empty()).then(|| {
        // Dev-OS fork: larger in Marelle's hero
        let logo_w = if super::marelle::on() { 430. } else { 337. };
        let w = (logo_w * scale).round() as u32;
        art::picture(
            &format!("bp-game-logo:{w}:{logo_src}"),
            logo_src,
            // the overlay is a composited layer over the animated hero:
            // its logo is sampled from the full-size upload
            move |image| Made::from(art::contain_fit_trilinear(&image, w, w * 20)),
        )
    });
    let head = match &logo {
        Some(logo) => logo
            .ready()
            .map(|(image, (w, h))| {
                img(ImageSource::Render(image))
                    .flex_none()
                    .w(px(w as f32 / scale))
                    .h(px(h as f32 / scale))
                    .object_fit(ObjectFit::Fill)
                    .into_any_element()
            })
            // the image is there, empty, until the picture arrives
            .unwrap_or_else(|| div().w(px(337.)).into_any_element()),
        // the title
        None => div()
            .max_w(gpui::relative(0.5))
            .text_size(px(48.))
            .font_family(crate::marelle::title_font())
            .font_weight(FontWeight::BOLD)
            .line_height(px(52.8))
            .text_color(gpui::rgb(0xfafafa))
            .child(title.to_string())
            .into_any_element(),
    };
    let description = props
        .shop_details
        .get("short_description")
        .and_then(serde_json::Value::as_str)
        .map(hydra_bp_data::helpers::strings::inline_html_text)
        .unwrap_or_default();

    let platform_label = props
        .shop_details
        .get("platform")
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_uppercase)
        .unwrap_or_else(|| {
            if props.game.is_some_and(|g| g.shop() == "launchbox") {
                "CLASSIC".to_string()
            } else {
                "PC".to_string()
            }
        });
    let genres: Vec<String> = props
        .shop_details
        .get("genres")
        .and_then(serde_json::Value::as_array)
        .map(|arr| hydra_bp_data::game_details::extract_genre_names(arr))
        .unwrap_or_default();
    let eyebrow = if genres.is_empty() {
        platform_label
    } else {
        format!(
            "{} · {}",
            platform_label,
            genres
                .iter()
                .take(2)
                .map(|g| g.to_uppercase())
                .collect::<Vec<_>>()
                .join(" · ")
        )
    };
    let feature_pills = (!genres.is_empty()).then(|| {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .children(genres.iter().take(4).map(|tag| {
                div()
                    .px(px(12.))
                    .py(px(6.))
                    .rounded(px(10.))
                    .bg(crate::theme::rgba8(14, 21, 31, 0.78))
                    .border_1()
                    .border_color(crate::theme::white(0.12))
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::text_secondary())
                    .child(tag.clone())
            }))
    });

    // Dev-OS fork: Marelle's hero
    if super::marelle::on() {
        let (shop, object_id) = props.identity;
        let platform = props
            .shop_details
            .get("platform")
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.is_empty());
        let head = if logo.is_some() {
            head
        } else {
            crate::marelle::title(title.to_string(), 64.)
                .max_w(px(760.))
                .into_any_element()
        };
        return div()
            .compositing_layer()
            .absolute()
            .inset_0()
            .flex()
            .items_end()
            .gap(px(40.))
            .px(px(theme::spacing(16.)))
            .pt(px(theme::HEADER_HEIGHT))
            .pb(px(38.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(18.))
                    .child(super::marelle::tags(
                        shop,
                        object_id,
                        platform,
                        props.game.is_some_and(|g| g.str("gogId").is_some()),
                    ))
                    .child(head)
                    .when(!description.is_empty(), |d| {
                        d.child(
                            div()
                                .max_w(px(620.))
                                .text_size(px(17.))
                                .line_height(gpui::relative(1.4))
                                .line_clamp(3)
                                .text_color(crate::theme::hex(crate::marelle::INK))
                                .child(description),
                        )
                    })
                    .child(actions(props, None, window)),
            )
            .children(facts.render())
            .into_any_element();
    }

    // the overlay content is its own layer (over the animated hero
    // picture): RecompLauncher hero layout with eyebrow, logo, actions and pills
    div()
        .compositing_layer()
        .absolute()
        .inset_0()
        .flex()
        .flex_col()
        .items_start()
        .justify_end()
        .gap(px(theme::spacing(4.)))
        .pt(px(theme::HEADER_HEIGHT + theme::spacing(10.)))
        .pr(px(theme::spacing(16.)))
        .pb(px(theme::spacing(10.)))
        .pl(px(theme::spacing(16.)))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .w(px(7.))
                        .h(px(7.))
                        .rounded_full()
                        .bg(theme::accent_teal()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(crate::theme::white(0.72))
                        .child(eyebrow),
                ),
        )
        .child(head)
        .when(!description.is_empty(), |d| {
            d.child(
                div()
                    .max_w(px(560.))
                    .text_size(px(14.))
                    .line_height(theme::normal_line_height(14.))
                    .text_color(crate::theme::white(0.82))
                    .child(description),
            )
        })
        .child(actions(props, dominant, window))
        .children(feature_pills)
        .into_any_element()
}

/// The label, icon, action and disabled state for a library game that
/// isn't playable yet, from the finished download's step (the main
/// window's `game::finished_step`).
fn library_game_action(
    props: &HeroProps,
) -> (gpui::SharedString, &'static str, Option<Handler>, bool) {
    use crate::app::tr;
    use crate::game::finished_step::{Step, step};
    match props.download_game.and_then(step) {
        Some(Step::Checking) => (tr("downloads.checking_files"), "hourglass", None, true),
        Some(Step::Extracting) => (tr("game_details.extracting"), "archive", None, true),
        Some(Step::Extract) => (
            tr("downloads.extract"),
            "archive",
            Some(props.on_extract.clone()),
            false,
        ),
        Some(Step::Installing) => (tr("downloads.installing"), "hourglass", None, true),
        Some(Step::Install) => (
            tr("game_details.install"),
            "download-simple",
            Some(props.on_install.clone()),
            false,
        ),
        Some(Step::SelectExecutable) => (
            tr("downloads.select_executable"),
            "file",
            Some(props.on_select_executable.clone()),
            false,
        ),
        None => (
            download_label(),
            "download-simple",
            Some(props.on_download.clone()),
            is_downloading(props.download_game),
        ),
    }
}

/// Dev-OS fork: one word in Marelle.
fn download_label() -> gpui::SharedString {
    if super::marelle::on() {
        crate::marelle::say("Download", "Télécharger").into()
    } else {
        exact("Download Game")
    }
}

/// The game is downloading: active, or extracting.
fn is_downloading(game: Option<&LibraryGame>) -> bool {
    game.is_some_and(hydra_core::library::is_downloading)
}

/// The hero's actions.
fn actions(props: &HeroProps, dominant: Option<Rgba>, window: &mut Window) -> AnyElement {
    let game = props.operational;
    let is_playable_classics = game.is_some_and(|g| {
        g.shop() == "launchbox"
            && g.0
                .get("discs")
                .and_then(serde_json::Value::as_array)
                .is_some_and(|d| !d.is_empty())
    });
    let has_primary = props.is_game_running
        || game.and_then(|g| g.str("executablePath")).is_some()
        || is_playable_classics
        || game.is_some()
        || props.can_add_to_library;
    let catalog_actions = game.is_none() && props.can_add_to_library;
    let show_favorite = game.is_some();
    let show_cloud = props.cloud.is_some();
    let last_right = props.sidebar_entry.clone();
    let down = props.down.clone();
    let item = FocusOverrideTarget::item;
    let home = nav::get_item_focus_target(nav_ids::sidebar_item_ids::HOME);

    let overrides = |left: FocusOverrideTarget, right: FocusOverrideTarget| {
        FocusOverrides::new()
            .with(FocusDirection::Left, left)
            .with(FocusDirection::Right, right)
            .with(FocusDirection::Down, down.clone())
    };
    // Dev-OS fork: a game that isn't here can be played from a PC that has it
    let offer = game
        .filter(|g| !g.is_playable() && !props.is_game_running)
        .and_then(|g| crate::services::elsewhere::offers(g).into_iter().next());
    let primary_right = if catalog_actions {
        item(ids::HERO_DOWNLOAD_OPTIONS_ID)
    } else if offer.is_some() {
        item(ids::HERO_STREAM_ID)
    } else if show_favorite {
        item(ids::HERO_OPEN_SETTINGS_ID)
    } else {
        last_right.clone()
    };
    let primary_overrides = overrides(home.clone(), primary_right);
    let settings_left = if catalog_actions {
        item(ids::HERO_DOWNLOAD_OPTIONS_ID)
    } else if offer.is_some() {
        item(ids::HERO_STREAM_ID)
    } else if has_primary {
        item(ids::HERO_PRIMARY_ACTION_ID)
    } else {
        home.clone()
    };
    let settings_right = if show_cloud {
        item(ids::HERO_OPEN_CLOUD_SAVE_ID)
    } else if show_favorite {
        item(ids::HERO_TOGGLE_FAVORITE_ID)
    } else {
        last_right.clone()
    };
    let settings_overrides = overrides(settings_left, settings_right);

    let options_button = |show: bool| {
        show.then(|| {
            let mut b = Button::new(
                ids::HERO_OPEN_SETTINGS_ID,
                crate::app::tr("game_details.options"),
            )
            .variant(Variant::Secondary)
            .icon("gear", 22.)
            .on_click(props.on_open_settings.clone())
            .accept_mouse_in_gamepad_mode()
            .navigation_overrides(settings_overrides.clone());
            b.radius = Some(14.);
            b
        })
    };

    let play_handler = {
        let game = game.cloned();
        Handler::new(move |_, cx| {
            let Some(game) = &game else { return };
            if game.shop() == "launchbox" {
                super::play_classics(game, cx);
            } else {
                crate::services::games::play(game.shop(), game.object_id(), cx);
            }
        })
    };

    let (primary, download_options, settings) = if props.is_game_running {
        let close = {
            let game = game.cloned();
            Handler::new(move |_, _| {
                if let Some(game) = &game {
                    crate::services::games::close(game.shop(), game.object_id());
                }
            })
        };
        let mut close_btn = Button::new(ids::HERO_PRIMARY_ACTION_ID, exact("Close Game"))
            .icon("x-circle", 22.)
            .on_click(close)
            .accept_mouse_in_gamepad_mode()
            .navigation_overrides(primary_overrides.clone());
        close_btn.radius = Some(14.);
        (Some(close_btn), None, options_button(show_favorite))
    } else if game.and_then(|g| g.str("executablePath")).is_some() || is_playable_classics {
        // Dev-OS fork: one word in Marelle
        let label = if super::marelle::on() {
            crate::marelle::say("Play", "Jouer").into()
        } else {
            exact("Launch Game")
        };
        let mut launch = Button::new(ids::HERO_PRIMARY_ACTION_ID, label)
            .icon("play-fill", 22.)
            .on_click(play_handler)
            .accept_mouse_in_gamepad_mode()
            .navigation_overrides(primary_overrides.clone());
        launch.icon_right = !super::marelle::on();
        launch.radius = Some(14.);
        launch.color = Some(dominant.unwrap_or_else(theme::accent_coral));
        (Some(launch), None, options_button(show_favorite))
    } else if game.is_some() {
        let (label, icon, action, disabled) = library_game_action(props);
        let mut download = Button::new(ids::HERO_PRIMARY_ACTION_ID, label)
            .icon(icon, 22.)
            .disabled(disabled)
            .accept_mouse_in_gamepad_mode()
            .navigation_overrides(primary_overrides.clone());
        if let Some(action) = action {
            download = download.on_click(action);
        }
        download.radius = Some(14.);
        download.color = Some(theme::accent_coral());
        (Some(download), None, options_button(true))
    } else if !props.can_add_to_library {
        (None, None, None)
    } else {
        let mut add = Button::new(ids::HERO_PRIMARY_ACTION_ID, exact("Add to Library"))
            .icon("plus-circle", 22.)
            .on_click(props.on_add_to_library.clone())
            .accept_mouse_in_gamepad_mode()
            .navigation_overrides(primary_overrides.clone());
        add.radius = Some(14.);
        add.color = Some(theme::accent_coral());
        let mut options = Button::new(ids::HERO_DOWNLOAD_OPTIONS_ID, download_label())
            .variant(Variant::Secondary)
            .icon("download-simple", 22.)
            .on_click(props.on_download.clone())
            .accept_mouse_in_gamepad_mode()
            .navigation_overrides(overrides(
                item(ids::HERO_PRIMARY_ACTION_ID),
                if show_favorite {
                    item(ids::HERO_OPEN_SETTINGS_ID)
                } else {
                    last_right.clone()
                },
            ));
        options.radius = Some(14.);
        (Some(add), Some(options), None)
    };

    // Dev-OS fork
    let stream = offer.map(|offer| {
        let mut b = Button::new(ids::HERO_STREAM_ID, offer.label())
            .variant(Variant::Secondary)
            .icon(offer.icons().1, 22.)
            .on_click(Handler::new(move |_, cx| offer.clone().take(cx)))
            .accept_mouse_in_gamepad_mode()
            .navigation_overrides(overrides(
                item(ids::HERO_PRIMARY_ACTION_ID),
                item(ids::HERO_OPEN_SETTINGS_ID),
            ));
        b.radius = Some(14.);
        b
    });

    let cloud = props.cloud.clone().map(|(icon, label)| {
        let mut b = Button::new(ids::HERO_OPEN_CLOUD_SAVE_ID, label)
            .variant(Variant::Secondary)
            .icon(icon, 22.)
            // the cloud save modal (or the sign-in / subscription
            // toast)
            .on_click(Handler::new(|_, cx| {
                if let Some(root) = crate::big_picture::root() {
                    root.update(cx, |root, cx| {
                        root.pages.game.cloud_modal.open(cx);
                        cx.notify();
                    });
                }
            }))
            .accept_mouse_in_gamepad_mode()
            .navigation_overrides(overrides(
                item(ids::HERO_OPEN_SETTINGS_ID),
                if show_favorite {
                    item(ids::HERO_TOGGLE_FAVORITE_ID)
                } else {
                    last_right.clone()
                },
            ));
        b.radius = Some(14.);
        b
    });

    let favorite = show_favorite.then(|| {
        let is_favorite = props.game.or(game).is_some_and(|g| g.flag("favorite"));
        let favorite_left = if show_cloud {
            item(ids::HERO_OPEN_CLOUD_SAVE_ID)
        } else if show_favorite {
            item(ids::HERO_OPEN_SETTINGS_ID)
        } else if catalog_actions && has_primary {
            item(ids::HERO_DOWNLOAD_OPTIONS_ID)
        } else if has_primary {
            item(ids::HERO_PRIMARY_ACTION_ID)
        } else {
            home.clone()
        };
        let mut heart = Button::new(ids::HERO_TOGGLE_FAVORITE_ID, "")
            .variant(Variant::Secondary)
            .size(Size::Icon)
            .icon(if is_favorite { "heart-fill" } else { "heart" }, 22.)
            .on_click(props.on_toggle_favorite.clone())
            .accept_mouse_in_gamepad_mode()
            .navigation_overrides(overrides(favorite_left, last_right.clone()));
        heart.radius = Some(14.);
        heart.label = None;
        heart
    });

    let has_divider = primary.is_some() && settings.is_some() && !super::marelle::on();
    Group::horizontal(ids::HERO_ACTIONS_REGION_ID).scope(|| {
        div()
            .relative()
            .flex()
            .items_center()
            .gap(px(16.))
            .children(primary.map(|b| b.render(window)))
            .children(download_options.map(|b| b.render(window)))
            .children(stream.map(|b| div().grayscale_text().child(b.render(window))))
            .when(has_divider, |d| d.child(vertical_divider()))
            // the translucent buttons' labels are grayscale (no opaque box under
            // them in their layer), the primary's LCD
            .children(settings.map(|b| div().grayscale_text().child(b.render(window))))
            .children(cloud.map(|b| div().grayscale_text().child(b.render(window))))
            .children(favorite.map(|b| div().grayscale_text().child(b.render(window))))
            .into_any_element()
    })
}
