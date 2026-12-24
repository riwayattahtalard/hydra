//! The settings page: the settings tabs (the `settings` look of `Tabs`
//! between LB / RB badges; the bumpers step them) over the selected
//! section, with the page's fade-in and the tab panels' cross-fade.
//!
//! Motion: the page fades in over 240ms ease-out; a tab change fades the
//! panel out (180ms ease-out), then the next one in. The new panel's first
//! item takes the focus a frame after it mounts.
//!
//! The Screenshots tab always shows: Hydra has no feature list yet.

mod account_privacy;
mod bigpicture;
mod compatibility;
mod content;
mod downloads;
pub(in crate::big_picture::pages) mod emulation;
mod general;
mod integrations;
mod language_modal;
mod notifications;
mod screenshots;
mod section;
// Dev-OS fork: Marelle's column of sections
pub(in crate::big_picture) mod side;

use std::time::Instant;

use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, ScrollHandle,
    StatefulInteractiveElement, Styled, WeakEntity, Window, div, prelude::*, px,
};

use crate::big_picture::app::BigPicture;
use crate::big_picture::components::bumper_badge;
use crate::big_picture::components::tabs::{Tabs, TabsItem, Variant as TabsVariant};
use crate::big_picture::motion::{Tween, ease_out};
use crate::big_picture::nav::{
    self, Handler,
    elements::Group,
    input::{Listen, PadButton},
    layout as nav_ids,
};
use crate::big_picture::pages::library::art;
use crate::big_picture::theme;

/// The page's scroll box (the test script's `scroll page`).
const SCROLL_ID: &str = "page";

/// Every settings tab, in order.
const ALL_TABS: &[(&str, &str, &str)] = &[
    ("general", "General", "Général"),
    ("downloads", "Downloads", "Téléchargements"),
    ("notifications", "Notifications", "Notifications"),
    ("content", "Content", "Contenu"),
    ("screenshots", "Screenshots", "Captures"),
    ("big-picture", "Big Picture", "Big Picture"),
    ("emulation", "Emulation", "Émulation"),
    ("integrations", "Integrations", "Intégrations"),
    ("compatibility", "Compatibility", "Compatibilité"),
    (
        "account-privacy",
        "Account and Privacy",
        "Compte & Confidentialité",
    ),
];

pub struct SettingsPage {
    this: WeakEntity<BigPicture>,
    mounted: bool,
    tab: String,
    /// `?tab=` of the location.
    search_tab: Option<String>,
    /// The emulation deep link's system (`?tab=emulation&system=`): a disc
    /// system, or "retroarch".
    emulation_link: Option<String>,
    scroll: ScrollHandle,
    page_fade: Tween,
    /// The panel drawn, the one leaving, and the cross-fade.
    shown: Option<String>,
    leaving: Option<String>,
    panel_opacity: Tween,
    /// The initial focus target waiting for its panel.
    pending_focus: Option<String>,
    general: general::GeneralState,
    pub(super) downloads: downloads::DownloadsState,
    pub(in crate::big_picture::pages) emulation: emulation::EmulationState,
    integrations: integrations::IntegrationsState,
    compatibility: compatibility::CompatibilityState,
    account_privacy: account_privacy::AccountPrivacyState,
    language: language_modal::LanguageModalState,
    /// Add Directory's `FileExplorerModal`.
    file_picker: crate::big_picture::modals::file_explorer::FileExplorerModal,
}

impl SettingsPage {
    pub fn new(this: WeakEntity<BigPicture>) -> Self {
        SettingsPage {
            this,
            mounted: false,
            tab: "general".into(),
            search_tab: None,
            emulation_link: None,
            scroll: ScrollHandle::new(),
            page_fade: Tween::new(0., 240., ease_out),
            shown: None,
            leaving: None,
            panel_opacity: Tween::new(1., 180., ease_out),
            pending_focus: None,
            general: Default::default(),
            downloads: Default::default(),
            emulation: Default::default(),
            integrations: Default::default(),
            compatibility: Default::default(),
            account_privacy: Default::default(),
            language: Default::default(),
            file_picker: crate::big_picture::modals::file_explorer::FileExplorerModal::new(
                |root| &mut root.pages.settings.file_picker,
                "download-directories-file-picker",
            ),
        }
    }

    /// The location changed: `?tab=` and the page's (un)mount.
    pub fn location_changed(&mut self, settings: bool, search: &str) {
        if !settings {
            screenshots::unmount();
            if self.mounted {
                let this = self.this.clone();
                *self = SettingsPage::new(this);
            }
            return;
        }
        let tab = search
            .trim_start_matches('?')
            .split('&')
            .find_map(|pair| pair.strip_prefix("tab="))
            .filter(|tab| ALL_TABS.iter().any(|(id, _, _)| id == tab))
            .map(str::to_string);
        if let Some(tab) = &tab
            && self.mounted
        {
            self.select(tab);
        }
        self.search_tab = tab;
        // the section's effect on the deep link: that detail view
        self.emulation_link = emulation::deep_link_system(search);
        if self.emulation.requested {
            emulation::apply_deep_link(&mut self.emulation, self.emulation_link.clone());
        }
    }

    fn visible_tabs(&self) -> Vec<(&'static str, &'static str)> {
        let signed_in = crate::app::user_details().is_some();
        let fr = crate::app::i18n().language().starts_with("fr");
        ALL_TABS
            .iter()
            .copied()
            .filter(|(id, _, _)| *id != "account-privacy" || signed_in)
            // every debrid service turned off: nothing to show
            .filter(|(id, _, _)| *id != "integrations" || integrations::first_checkbox().is_some())
            .map(|(id, en, fr_label)| (id, if fr { fr_label } else { en }))
            .collect()
    }

    fn mount(&mut self, cx: &mut Context<BigPicture>) {
        self.mounted = true;
        self.page_fade = Tween::new(0., 240., ease_out);
        self.page_fade.set(1., Instant::now());
        if let Some(tab) = self.search_tab.clone() {
            self.tab = tab;
        }
        self.pending_focus = self.initial_focus();
        reload_general_with(self.this.clone(), cx);
    }

    /// The selected tab.
    pub fn tab(&self) -> &str {
        &self.tab
    }

    /// Selects a tab.
    fn select(&mut self, tab: &str) -> bool {
        if self.tab == tab {
            return false;
        }
        self.tab = tab.to_string();
        true
    }

    /// The settings page, for `/settings`.
    pub fn render(
        &mut self,
        route: &crate::big_picture::router::Route,
        window: &mut Window,
        cx: &mut Context<BigPicture>,
    ) -> AnyElement {
        art::begin_frame();
        if !self.mounted {
            self.mount(cx);
        }
        let now = Instant::now();
        let tabs = self.visible_tabs();
        if !tabs.iter().any(|(id, _)| *id == self.tab) {
            self.tab = tabs.first().map_or("general", |t| t.0).to_string();
        }
        let index = tabs.iter().position(|(id, _)| *id == self.tab).unwrap_or(0);

        // the old panel fades out, then the new one fades in and takes the
        // focus
        match &self.shown {
            None => self.shown = Some(self.tab.clone()),
            Some(shown) if *shown != self.tab && self.leaving.is_none() => {
                self.leaving = self.shown.take();
                self.panel_opacity.set(0., now);
            }
            _ => {}
        }
        if let Some(_leaving) = &self.leaving
            && !self.panel_opacity.running(now)
        {
            self.leaving = None;
            self.shown = Some(self.tab.clone());
            self.panel_opacity = Tween::new(0., 180., ease_out);
            self.panel_opacity.set(1., now);
            self.pending_focus = self.initial_focus();
        }
        if self.page_fade.running(now) || self.panel_opacity.running(now) {
            window.request_animation_frame();
        }
        // a tab's data on its first showing (on mount)
        if self.shown.as_deref() == Some("downloads") {
            if !self.downloads.requested {
                self.downloads.requested = true;
                downloads::refresh(cx);
            }
        } else {
            self.downloads.requested = false;
        }
        if self.shown.as_deref() != Some("screenshots") {
            screenshots::unmount();
        }
        // the Emulation section mounts (its loading) and unmounts (its state
        // goes)
        if self.shown.as_deref() == Some("emulation") {
            if !self.emulation.requested {
                self.emulation.requested = true;
                // the initial view: the deep link's detail
                emulation::apply_deep_link(&mut self.emulation, self.emulation_link.clone());
                emulation::load(cx);
            }
        } else if self.emulation.requested {
            let on_emulators = matches!(route, crate::big_picture::router::Route::Emulators);
            if !on_emulators {
                self.emulation = Default::default();
            }
        }
        // Integrations: its token fields live while it is mounted
        if self.shown.as_deref() == Some("integrations") {
            if self.integrations.inputs.is_empty() {
                self.integrations.inputs = (0..4)
                    .map(|_| crate::big_picture::components::input::InputState::new(cx))
                    .collect();
            }
        } else if !self.integrations.inputs.is_empty() {
            self.integrations = Default::default();
        }
        // Compatibility: the common redistributables' check on mount, then every 5s
        if self.shown.as_deref() == Some("compatibility") {
            if !self.compatibility.requested {
                self.compatibility.requested = true;
                compatibility::poll(true, cx);
            }
        } else if self.compatibility.requested {
            self.compatibility = Default::default();
        }
        // Account and Privacy: the blocked users on mount
        if self.shown.as_deref() == Some("account-privacy") {
            if !self.account_privacy.requested {
                self.account_privacy.requested = true;
                account_privacy::load(cx);
            }
        } else if self.account_privacy.requested {
            self.account_privacy = Default::default();
        }
        // the new panel's focus, on the next frame
        if self.leaving.is_none()
            && let Some(id) = self.pending_focus.take()
        {
            window.on_next_frame(move |window, _| {
                nav::set_focus(&id, window);
            });
        }

        // LB / RB: the previous / next tab, the scroll cue
        let this = self.this.clone();
        let step = |delta: isize| {
            let this = this.clone();
            let ids: Vec<String> = tabs.iter().map(|t| t.0.to_string()).collect();
            Handler::new(move |_, cx| {
                let this = this.clone();
                let ids = ids.clone();
                cx.defer(move |cx| {
                    let _ = this.update(cx, |root, cx| {
                        // the bumpers are the virtual keyboard's while it is open
                        if root.keyboard.is_open()
                            || root.header_search_open()
                            || !nav::page_layer_active()
                        {
                            return;
                        }
                        let page = &mut root.pages.settings;
                        let index = ids.iter().position(|id| *id == page.tab).unwrap_or(0) as isize;
                        let next = index + delta;
                        // Dev-OS fork: past the first or the last tab, the
                        // bumpers go on to the header's sections
                        if next < 0 || next as usize >= ids.len() {
                            nav::audio::play(nav::audio::Cue::Scroll);
                            let target = if next < 0 { "/downloads" } else { "/" };
                            root.navigate(target, false, cx);
                            return;
                        }
                        if page.select(&ids[next as usize]) {
                            nav::audio::play(nav::audio::Cue::Scroll);
                            cx.notify();
                        }
                    });
                });
            })
        };
        nav::input::listen(
            "settings-lb",
            Listen::Button(PadButton::LeftBumper),
            step(-1),
        );
        nav::input::listen(
            "settings-rb",
            Listen::Button(PadButton::RightBumper),
            step(1),
        );
        let _ = index;

        let viewport = window.viewport_size();
        let page_w = f32::from(viewport.width);
        let shown = self.shown.clone().unwrap_or_else(|| self.tab.clone());
        let panel_opacity = self.panel_opacity.value(now);
        let this = self.this.clone();
        let tab_items: Vec<TabsItem> = tabs
            .iter()
            .map(|(id, label)| TabsItem::new(*id, crate::big_picture::components::exact(label)))
            .collect();
        let content_w = self.content_width(window);
        // Dev-OS fork: Marelle's sections stand in a column at the left
        let side = side::on() && content_w >= 760.;
        // an emulator's own page takes the whole width
        let alone = side
            && shown == "emulation"
            && matches!(self.emulation.view, emulation::View::Detail(_));
        let side_w = if alone { 0. } else { side::WIDTH + side::GAP };
        let two_col = !side && content_w >= 860.;
        let panel_w = if side {
            content_w - side_w
        } else if two_col {
            (content_w - 320. - 32.).max(360.)
        } else {
            content_w
        };
        let general = &self.general;
        let downloads = &self.downloads;
        let emulation_state = &self.emulation;
        let integrations_state = &self.integrations;
        let compatibility_state = &self.compatibility;
        let account_privacy_state = &self.account_privacy;
        // an active subscription (the Content tab's souvenirs)
        let subscribed = {
            let session = crate::app::session(cx).read(cx);
            session.signed_in && session.has_subscription
        };
        let prev_tab = (index > 0).then(|| tabs[index - 1].0.to_string());
        let next_tab = (index + 1 < tabs.len()).then(|| tabs[index + 1].0.to_string());
        let bumper_click = |target: Option<String>, id: &'static str, label: &'static str| {
            let this = this.clone();
            bumper_badge::bumper_badge(label, false)
                .id(id)
                .when_some(target, |d, target| {
                    d.cursor_pointer().on_click(move |_, _, cx| {
                        let this = this.clone();
                        let target = target.clone();
                        cx.defer(move |cx| {
                            let _ = this.update(cx, |root, cx| {
                                if root.pages.settings.select(&target) {
                                    nav::audio::play(nav::audio::Cue::Scroll);
                                    cx.notify();
                                }
                            });
                        });
                    })
                })
                .into_any_element()
        };
        let this_tabs = this.clone();
        let tabs_el = Tabs::new(
            "settings-page-tabs",
            tab_items,
            self.tab.clone(),
            move |value, _, cx| {
                let this = this_tabs.clone();
                let value = value.to_string();
                cx.defer(move |cx| {
                    let _ = this.update(cx, |root, cx| {
                        if root.pages.settings.select(&value) {
                            nav::audio::play(nav::audio::Cue::Scroll);
                            cx.notify();
                        }
                    });
                });
            },
        )
        .variant(TabsVariant::Settings)
        .before_tabs(bumper_click(prev_tab, "settings-tab-lb-btn", "LB"))
        .after_tabs(bumper_click(next_tab, "settings-tab-rb-btn", "RB"))
        .render(window, cx);
        language_modal::ensure_search(&mut self.language, cx);
        // the download directories' `FileExplorerModal` (in the modal layer)
        if let Some(picker) = self.file_picker.render(window, cx) {
            crate::big_picture::components::modal::layer_portal(picker);
        }
        // the download directories' context menu (Remove), a portal
        if shown == "general"
            && let Some(menu) = general::render_directory_menu(window)
        {
            crate::big_picture::components::modal::layer_portal(menu);
        }
        let app: &App = cx;
        // the language picker modal (General's language section holds it)
        if let Some(modal) = language_modal::render(&self.language, window, app) {
            crate::big_picture::components::modal::layer_portal(modal);
        }
        let content = nav::elements::in_scroll(SCROLL_ID, || {
            let mut region = Group::vertical(nav_ids::SETTINGS_PAGE_REGION_ID);
            if side && !alone {
                region = region.navigation_overrides(side::from_rows(&self.tab));
            }
            region.scope(|| {
                let panel = match shown.as_str() {
                    "general" => general::render(general, panel_w, window),
                    "downloads" => downloads::render(downloads, window),
                    "notifications" => notifications::render(panel_w, window),
                    "content" => content::render(subscribed, window),
                    "screenshots" => screenshots::render(panel_w, window),
                    "big-picture" => bigpicture::render(panel_w, window),
                    "emulation" => emulation::render(emulation_state, panel_w, window),
                    "integrations" => integrations::render(integrations_state, window, app),
                    "compatibility" => compatibility::render(compatibility_state, window),
                    "account-privacy" => {
                        account_privacy::render(account_privacy_state, panel_w, window)
                    }
                    _ => div().into_any_element(),
                };
                // Dev-OS fork: the rows, beside the column
                if side {
                    return div()
                        .relative()
                        .w(px(page_w))
                        .pt(px(theme::spacing(24.)))
                        .pb(px(theme::spacing(12.)))
                        .pl(px((page_w - content_w) / 2. + side_w))
                        .child(nav::elements::region_probe(
                            nav_ids::SETTINGS_PAGE_REGION_ID,
                        ))
                        .child(
                            div()
                                .w(px(panel_w))
                                .opacity(panel_opacity)
                                .text_color(theme::text_secondary())
                                .line_height(gpui::relative(1.4))
                                .flex()
                                .flex_col()
                                .gap(px(20.))
                                .when(!alone, |d| d.child(side::heading(&tabs, &shown)))
                                .child(panel),
                        )
                        .into_any_element();
                }
                // the stack: as wide as its content, centered
                div()
                    .relative()
                    .flex()
                    .justify_center()
                    .items_start()
                    .w(px(page_w))
                    .pt(px(theme::spacing(24.)))
                    .px(px(theme::spacing(12.)))
                    .pb(px(theme::spacing(12.)))
                    .child(nav::elements::region_probe(
                        nav_ids::SETTINGS_PAGE_REGION_ID,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_stretch()
                            .gap(px(theme::spacing(8.)))
                            .w(px(content_w + 2. * theme::spacing(6.)))
                            .max_w_full()
                            // the tabs row: centered, wrapping gracefully if needed
                            .child(
                                div()
                                    .relative()
                                    .flex_none()
                                    .w_full()
                                    .child(crate::big_picture::components::fx::probe_exact(
                                        "settings-page-tabs-row",
                                    ))
                                    .children(tabs_el),
                            )
                            .child(div().w_full().px(px(theme::spacing(6.))).child({
                                let preview = two_col.then(|| settings_preview_card(&shown));
                                div()
                                    .w(px(content_w))
                                    .opacity(panel_opacity)
                                    .text_color(theme::text_secondary())
                                    .line_height(gpui::relative(1.4))
                                    .flex()
                                    .items_start()
                                    .gap(px(32.))
                                    .child(div().flex_1().min_w_0().child(panel))
                                    .children(preview)
                            })),
                    )
                    .into_any_element()
            })
        });
        art::end_frame(window);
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
                    .opacity(self.page_fade.value(now))
                    .child(
                        div()
                            .id("scroll-area-page")
                            .relative()
                            .size_full()
                            .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
                            .child(
                                div()
                                    .id("settings-page")
                                    .size_full()
                                    .overflow_y_scroll()
                                    .track_scroll(&self.scroll)
                                    .child(content),
                            ),
                    ),
            )
            // Dev-OS fork: the column stays put while the rows scroll
            .when(side && !alone, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(theme::spacing(24.) - theme::HEADER_HEIGHT))
                        .left(px((page_w - content_w) / 2.))
                        .opacity(self.page_fade.value(now))
                        .child(side::column(&tabs, &self.tab, &self.this)),
                )
            })
            .into_any_element()
    }

    /// Stable content width sized to the viewport (padded cleanly inside
    /// 48px outer + 24px inner horizontal gutters, capped at 1280px).
    fn content_width(&self, window: &Window) -> f32 {
        let viewport = f32::from(window.viewport_size().width)
            - 2. * theme::spacing(12.)
            - 2. * theme::spacing(6.);
        viewport.clamp(320., 1280.)
    }
}

impl SettingsPage {
    /// The initial focus target: none for an emulation deep link (the detail
    /// view focuses its executable button).
    fn initial_focus(&self) -> Option<String> {
        if self.tab == "emulation" && self.emulation_link.is_some() {
            return None;
        }
        initial_focus(&self.tab)
    }
}

/// A tab's initial focus target (an item).
fn initial_focus(tab: &str) -> Option<String> {
    match tab {
        "general" => Some(general::DOWNLOAD_DIRECTORIES_DEFAULT_SELECT_ID.into()),
        "downloads" => Some(downloads::SEED_AFTER_DOWNLOAD_COMPLETE.into()),
        "notifications" => Some(notifications::DOWNLOAD_NOTIFICATIONS.into()),
        "content" => Some(content::AUTOPLAY_GAME_TRAILERS.into()),
        "screenshots" => Some(screenshots::ENABLED.into()),
        "big-picture" => Some(bigpicture::LAUNCH_IN_BIG_PICTURE.into()),
        "emulation" => Some(emulation::card_focus_id("ps1")),
        "integrations" => integrations::first_checkbox().map(Into::into),
        "compatibility" => Some(compatibility::COMMON_REDIST_BUTTON_ID.into()),
        "account-privacy" => crate::app::user_details()
            .is_some()
            .then(|| account_privacy::PRIVACY_SELECT_ID.into()),
        _ => None,
    }
}

fn reload_general_with(this: WeakEntity<BigPicture>, _cx: &mut App) {
    crate::ui_thread::spawn("bp-settings-general", general::load, move |state, cx| {
        let _ = this.update(cx, |root, cx| {
            root.pages.settings.general = state;
            cx.notify();
        });
    });
}

/// The General tab's folders again (after a preference change).
pub fn reload_general(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        reload_general_with(root.downgrade(), cx);
    }
}

/// Dev-OS fork: RecompLauncher-style right-hand preview card describing the
/// focused setting row or current settings tab.
fn settings_preview_card(tab: &str) -> AnyElement {
    let fr = crate::app::i18n().language().starts_with("fr");
    let focused = nav::current_focus_id().unwrap_or_default();
    let (title, body): (String, String) = match focused.as_str() {
        id if id == bigpicture::LAUNCH_IN_BIG_PICTURE => (
            if fr { "Lancer en Big Picture" } else { "Launch in Big Picture" }.into(),
            if fr {
                "Démarre directement Marelle en interface plein écran adaptée à la manette."
            } else {
                "Start Marelle directly in controller-first fullscreen Big Picture mode."
            }
            .into(),
        ),
        id if id == bigpicture::ENABLE_VIRTUAL_KEYBOARD => (
            if fr { "Clavier virtuel" } else { "Virtual Keyboard" }.into(),
            if fr {
                "Affiche automatiquement un clavier à l'écran lors de la saisie à la manette."
            } else {
                "Automatically opens the on-screen keyboard when editing text fields with a controller."
            }
            .into(),
        ),
        "big-picture-ally-xbox-button" => (
            if fr { "Bouton Xbox sur ROG Ally" } else { "ROG Ally Xbox Button" }.into(),
            if fr {
                "Ouvre et ramène Marelle Big Picture au premier plan à la place de la barre Xbox."
            } else {
                "Opens and focuses Marelle Big Picture instead of Xbox Game Bar when pressing the Guide/Xbox button."
            }
            .into(),
        ),
        "big-picture-oled-theme" => (
            if fr { "Thème OLED noir pur" } else { "OLED Pure Black Theme" }.into(),
            if fr {
                "Remplace le dégradé océan par un noir pur (#000000) pour économiser la batterie sur écran OLED."
            } else {
                "Replaces the ambient ocean gradient with true black (#000000) for OLED displays."
            }
            .into(),
        ),
        "settings-bp-offline-cache-btn" => (
            if fr {
                "Cache hors-ligne de la bibliothèque"
            } else {
                "Offline Library Cache"
            }
            .into(),
            if fr {
                "Précharge localement toutes les jaquettes, bannières et fiches complètes de vos jeux pour une utilisation hors connexion."
            } else {
                "Preloads all library covers, hero banners, and full game details for offline browsing."
            }
            .into(),
        ),
        "language-section-button" => (
            if fr { "Langue de l'interface" } else { "Interface Language" }.into(),
            if fr {
                "Modifie la langue d'affichage des menus, descriptions et paramètres de Marelle."
            } else {
                "Changes the display language for Marelle menus, labels, and settings."
            }
            .into(),
        ),
        _ => {
            let tab_label = match tab {
                "general" => if fr { "Général" } else { "General" },
                "downloads" => if fr { "Téléchargements" } else { "Downloads" },
                "notifications" => "Notifications",
                "content" => if fr { "Contenu" } else { "Content" },
                "screenshots" => if fr { "Captures d'écran" } else { "Screenshots" },
                "big-picture" => "Big Picture",
                "emulation" => if fr { "Émulation" } else { "Emulation" },
                "integrations" => if fr { "Intégrations" } else { "Integrations" },
                "compatibility" => if fr { "Compatibilité" } else { "Compatibility" },
                "account-privacy" => if fr { "Compte & Confidentialité" } else { "Account & Privacy" },
                _ => if fr { "Paramètres" } else { "Settings" },
            };
            (
                tab_label.into(),
                if fr {
                    "Utilisez le joystick ou les touches directionnelles pour naviguer et A pour modifier un paramètre."
                } else {
                    "Use the D-pad or stick to highlight an option and press A to toggle or configure it."
                }
                .into(),
            )
        }
    };

    div()
        .w(px(320.))
        .flex_none()
        .p(px(22.))
        .rounded(px(18.))
        .bg(theme::glass())
        .border_1()
        .border_color(crate::theme::white(0.09))
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .text_size(px(11.))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(theme::accent_teal())
                .child(if fr { "PARAMÈTRE" } else { "SETTING" }),
        )
        .child(
            div()
                .text_size(px(22.))
                .font_family(crate::marelle::title_font())
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(theme::text())
                .child(title),
        )
        .child(
            div()
                .text_size(px(14.))
                .line_height(gpui::relative(1.45))
                .text_color(theme::text_secondary())
                .child(body),
        )
        .into_any_element()
}
