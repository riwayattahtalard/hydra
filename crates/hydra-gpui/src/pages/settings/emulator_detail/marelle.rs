//! Dev-OS fork: Marelle's page of an emulator: its banner, its figures, then
//! what can be set (the emulator's own files, the ROM folders) beside what
//! can be done. A CSS theme keeps upstream's page.

use gpui::{Div, relative};

use super::super::look::{self, label, panel, row};
use super::*;
use crate::emulator_face::{self, Status};
use crate::marelle::{self, say};
use crate::pages::home::marelle_view::chip;

pub(super) use super::super::look::on;

fn muted(size: f32) -> Div {
    div()
        .text_size(px(size))
        .line_height(relative(1.45))
        .text_color(hex(marelle::MUTE))
}

fn figure(name: &'static str, value: impl Into<SharedString>) -> Div {
    div()
        .flex_1()
        .min_w(px(130.))
        .px(px(20.))
        .py(px(14.))
        .rounded(px(18.))
        .bg(hex(marelle::PANEL))
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(muted(14.).truncate().child(name))
        .child(marelle::title(value, 26.).truncate())
}

impl SettingsPage {
    fn marelle_hero(&self, target: &str, version: Option<String>) -> AnyElement {
        let status = self
            .emulator_list()
            .into_iter()
            .find(|emulator| emulator.system == target)
            .map_or(Status::NotInstalled, |emulator| emulator.status);
        let (name, console) = emulator_face::names(target);
        let dark =
            |text: SharedString| marelle::tag(text, hex(marelle::SINK), hex(marelle::INK), 13.);
        div()
            .relative()
            .w_full()
            .h(px(200.))
            .flex_none()
            .child(emulator_face::banner(target, 200., 22.).rounded(px(22.)))
            .child(
                div()
                    .absolute()
                    .left(px(30.))
                    .right(px(30.))
                    .bottom(px(26.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(marelle::title(name, 44.))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.))
                            .child(marelle::tag(
                                status.words(),
                                status.color(),
                                hex(marelle::ON_ACCENT),
                                13.,
                            ))
                            .child(dark(console.into()))
                            .children(
                                version
                                    .filter(|v| !v.is_empty())
                                    .map(|v| dark(format!("Version {v}").into())),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// A file the emulator needs: where it is, or that it is missing.
    fn marelle_resource(&self, first: bool, res: Resource, cx: &mut Context<Self>) -> AnyElement {
        let id = res.id;
        let spin = self
            .emulation
            .detail
            .as_ref()
            .map_or(0., |d| d.started.elapsed().as_secs_f32() / 0.9)
            * std::f32::consts::TAU;
        let place = if res.path.is_empty() {
            res.placeholder.clone()
        } else {
            res.path.clone().into()
        };
        let words = div()
            .flex_1()
            .min_w(px(220.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(label(div()).child(res.title.clone()))
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if res.detected {
                                Status::Ready.color()
                            } else {
                                hex(marelle::PEACH)
                            })
                            .child(res.status.clone()),
                    ),
            )
            .child(
                muted(14.)
                    .id(SharedString::from(format!("res-path-{id}")))
                    .truncate()
                    .when(res.path_enabled, |d| {
                        d.cursor_pointer()
                            .hover(|s| s.text_color(hex(marelle::INK)))
                            .on_click(cx.listener(move |page, _, _, cx| {
                                page.resource_action(id, "path", cx)
                            }))
                    })
                    .child(place),
            )
            .when(id != "executable" && !res.detected, |d| {
                d.child(muted(13.).opacity(0.8).child(res.description.clone()))
            })
            .children(res.link.clone().map(|text| {
                div().flex().child(
                    div()
                        .id(SharedString::from(format!("res-link-{id}")))
                        .text_size(px(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(marelle::CITRON))
                        .when(res.link_enabled, |d| {
                            d.cursor_pointer()
                                .hover(|s| s.underline())
                                .on_click(cx.listener(move |page, _, _, cx| {
                                    page.resource_action(id, "link", cx)
                                }))
                        })
                        .child(text),
                )
            }));
        let buttons = div()
            .flex()
            .flex_none()
            .gap(px(8.))
            .when(res.redetect, |d| {
                d.child(
                    button(
                        SharedString::from(format!("res-redetect-{id}")),
                        ButtonTheme::Outline,
                    )
                    .when(res.spinning, |b| b.glyph_rotated("sync-13", 13., spin))
                    .label(t("re_detect"))
                    .disabled(!res.enabled || res.spinning)
                    .on_click(
                        cx.listener(move |page, _, _, cx| page.resource_action(id, "redetect", cx)),
                    ),
                )
            })
            .when(res.browse, |d| {
                d.child(
                    button(
                        SharedString::from(format!("res-browse-{id}")),
                        ButtonTheme::Outline,
                    )
                    .label(t("browse"))
                    .disabled(!res.enabled)
                    .on_click(
                        cx.listener(move |page, _, _, cx| page.resource_action(id, "browse", cx)),
                    ),
                )
            });
        row(
            first,
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(16.))
                .child(words)
                .child(buttons)
                .into_any_element(),
        )
    }

    fn marelle_files(&self, window: &mut gpui::Window, cx: &mut Context<Self>) -> AnyElement {
        let mut group = panel(say("Emulator", "Émulateur").into());
        let mut bios = false;
        for (index, res) in self.resources().into_iter().enumerate() {
            bios |= res.id == "bios";
            group = group.child(self.marelle_resource(index == 0, res, cx));
        }
        group
            .children(
                self.save_location_row(window, cx)
                    .map(|child| row(false, child)),
            )
            .when(bios, |d| {
                d.child(
                    muted(13.)
                        .pt(px(4.))
                        .child(tw("bios_note", &[("name", self.binary_name().into())])),
                )
            })
            .into_any_element()
    }

    fn marelle_folders(&self, retro: bool, enabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let folders = if retro {
            self.detail_retroarch().map(|c| c.rom_folders)
        } else {
            self.detail_config().map(|c| c.rom_folders)
        }
        .unwrap_or_default();
        let language = app::i18n().language().to_string();
        let empty = folders.is_empty();
        let rows: Vec<AnyElement> = folders
            .into_iter()
            .enumerate()
            .map(|(index, f)| {
                let files = tr_with(
                    if f.file_count == 1.0 {
                        "settings.file_count_one"
                    } else {
                        "settings.file_count_other"
                    },
                    &[("count", f.file_count.into())],
                );
                let scanned = match f.last_scan_at {
                    Some(ts) => {
                        let when = relative_short(ts as i64, config::now_ms() as i64, &language);
                        tw("last_scan_relative", &[("value", when.into())])
                    }
                    None => t("last_scan_never"),
                };
                let scanned = marelle::decapital(&scanned);
                let (toggle, change, remove) = (f.id.clone(), f.id.clone(), f.id.clone());
                row(
                    index == 0,
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(14.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(200.))
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(label(div()).truncate().child(f.path.clone()))
                                .child(muted(14.).truncate().child(format!("{files}, {scanned}"))),
                        )
                        .child(muted(14.).child(say("Subfolders", "Sous-dossiers")))
                        .child(
                            look::checkbox(
                                SharedString::from(format!("subfolders-{}", f.id)),
                                f.scan_subfolders,
                                "",
                                !enabled,
                            )
                            .when(enabled, |d| {
                                d.on_click(cx.listener(move |page, _, _, cx| {
                                    page.toggle_subfolders(toggle.clone(), cx)
                                }))
                            }),
                        )
                        .when(retro, |d| {
                            d.child(
                                button(
                                    SharedString::from(format!("folder-change-{}", f.id)),
                                    ButtonTheme::Outline,
                                )
                                .label(t("setup_rom_change"))
                                .disabled(!enabled)
                                .on_click(cx.listener(
                                    move |page, _, _, cx| page.change_folder(change.clone(), cx),
                                )),
                            )
                        })
                        .child(
                            button(
                                SharedString::from(format!("folder-remove-{}", f.id)),
                                ButtonTheme::Outline,
                            )
                            .label(say("Remove", "Retirer"))
                            .disabled(!enabled)
                            .on_click(cx.listener(
                                move |page, _, _, cx| {
                                    page.confirm_remove_folder(remove.clone(), cx)
                                },
                            )),
                        )
                        .into_any_element(),
                )
            })
            .collect();
        panel(say("ROM folders", "Dossiers de ROM").into())
            .when(empty, |d| {
                d.child(muted(14.).child(t("rom_folders_section_description")))
            })
            .children(rows)
            .child(
                div().pt(px(12.)).flex().child(
                    button("add-rom-folder", ButtonTheme::Outline)
                        .glyph("plus-14", 14.)
                        .label(t("add_folder"))
                        .disabled(!enabled)
                        .on_click(cx.listener(|page, _, _, cx| page.add_folder(cx))),
                ),
            )
            .into_any_element()
    }

    /// The whole page.
    pub(super) fn marelle_detail(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(d) = self.emulation.detail.as_ref() else {
            return div().into_any_element();
        };
        let (target, tab, busy) = (d.target.clone(), d.tab, d.busy);
        let retro = target == "retroarch";
        let working = d.redetecting
            || d.bios_checking
            || d.firmware_checking
            || d.trophy_key_checking
            || d.cores_installing;
        let spin = d.started.elapsed().as_secs_f32() / 0.9 * std::f32::consts::TAU;
        let scanning = crate::services::classics_scan::is_active_kind(retro, cx);
        if working || scanning {
            window.request_animation_frame();
        }
        let (configured, version, files, size, scanned) = if retro {
            let c = self.detail_retroarch().unwrap_or_default();
            (
                c.executable().is_some(),
                c.detected_version.clone(),
                c.total_files,
                c.total_size_bytes,
                c.last_scan_at,
            )
        } else {
            let c = self.detail_config().unwrap_or_default();
            (
                c.executable().is_some(),
                c.detected_version.clone(),
                c.total_files,
                c.total_size_bytes,
                c.last_scan_at,
            )
        };
        let language = app::i18n().language().to_string();
        let when = scanned.map_or_else(
            || say("Never", "Jamais").to_string(),
            |ts| relative_short(ts as i64, config::now_ms() as i64, &language),
        );

        let memory_cards = target == "ps1" || target == "ps2";
        let saves = crate::emulation_saves::supports_emulator_saves(&target);
        let mut tabs: Vec<(&'static str, SharedString)> =
            vec![("emulator", say("Settings", "Réglages").into())];
        if memory_cards {
            tabs.push(("memory-cards", t("tab_memory_card_backups")));
        }
        if saves {
            tabs.push(("saves", t("tab_saves")));
        }
        tabs.push(("library", say("Games", "Jeux").into()));
        // the ROM folders stand under the emulator's files
        let tab = if tabs.iter().any(|(id, _)| *id == tab) {
            tab
        } else {
            "emulator"
        };
        let chips = div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .children(tabs.into_iter().map(|(id, name)| {
                let target = target.clone();
                chip(
                    SharedString::from(format!("detail-tab-{id}")),
                    name,
                    tab == id,
                )
                .on_click(cx.listener(move |page, _, _, cx| {
                    let mut changed = false;
                    if let Some(d) = page.emulation.detail.as_mut() {
                        changed = d.tab != id;
                        d.tab = id;
                    }
                    page.emulation.tabs.0.insert(target.clone(), id);
                    if id == "memory-cards" || id == "saves" {
                        crate::emulation_saves::detail_shown(&target, cx);
                    }
                    if changed && id == "emulator" {
                        page.probe_emulator_tab(cx);
                    }
                    cx.notify();
                }))
            }));

        let body = match tab {
            "memory-cards" => {
                crate::emulation_saves::detail_view::memory_cards_tab(&target, window, cx)
            }
            "saves" => crate::emulation_saves::detail_view::saves_tab(&target, window, cx),
            "library" => self.render_library_tab(cx),
            _ => {
                let enabled = !busy && !scanning;
                let manage = panel(say("Manage", "Gérer").into())
                    .gap(px(8.))
                    .child(
                        button("detail-rescan", ButtonTheme::Outline)
                            .w_full()
                            .glyph_rotated("sync-16", 16., if scanning { spin } else { 0. })
                            .label(t("rescan_library"))
                            .disabled(!enabled)
                            .on_click(cx.listener(|page, _, _, cx| page.rescan(cx))),
                    )
                    .when(configured, |d| {
                        d.child(
                            button("remove-emulator", ButtonTheme::Danger)
                                .w_full()
                                .glyph("trash-14", 14.)
                                .label(t("remove_emulator"))
                                .disabled(busy || (retro && scanning))
                                .on_click(
                                    cx.listener(|page, _, _, cx| page.confirm_remove_emulator(cx)),
                                ),
                        )
                    });
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap(px(20.))
                    .child(
                        div()
                            .flex_grow(4.)
                            .flex_basis(px(480.))
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(20.))
                            .child(self.marelle_files(window, cx))
                            .child(self.marelle_folders(retro, enabled, cx)),
                    )
                    .child(div().flex_grow(1.).flex_basis(px(250.)).child(manage))
                    .into_any_element()
            }
        };

        let back = div()
            .id("emulation-back")
            .flex()
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .text_size(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(hex(marelle::MUTE))
            .hover(|s| s.text_color(hex(marelle::INK)))
            .on_click(cx.listener(|page, _, _, cx| page.close_detail(cx)))
            .child(
                svg()
                    .path(icon("chevron-left-12"))
                    .size(px(12.))
                    .text_color(hex(marelle::MUTE)),
            )
            .child(say("Emulators", "Émulateurs"));
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(div().flex().child(back))
            .child(self.marelle_hero(&target, version))
            .children(crate::services::classics_scan::indicator(retro, window, cx))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(14.))
                    .child(figure(
                        say("Games", "Jeux"),
                        app::i18n().format_number(files),
                    ))
                    .child(figure(
                        say("Storage", "Stockage"),
                        crate::pages::recomp_words::size(&crate::data::format_bytes(size)),
                    ))
                    .child(figure(say("Last scan", "Dernière analyse"), when)),
            )
            .child(chips)
            .child(body)
            .into_any_element()
    }
}
