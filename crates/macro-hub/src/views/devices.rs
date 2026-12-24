//! Seite „Geräte“.
use crate::app::{App, Learn};
use crate::theme::*;
use crate::widgets::*;
use eframe::egui::{self, Color32, FontId, RichText, Vec2};
use macro_hub_core::config::{self, is_valid_alias, parse_button_list};
use macro_hub_core::i18n::{t, tf};
use macro_hub_core::input::{capture_button, list_input_names};
use std::sync::{atomic::AtomicBool, Arc};

impl App {
    pub(crate) fn devices_view(&mut self, ui: &mut egui::Ui, accent: Color32, changed: &mut bool) {
        label_caps(ui, t("common.settings"));
        ui.add_space(4.0);
        ui.label(RichText::new(t("nav.devices")).font(semibold(28.0)));
        ui.add_space(6.0);
        ui.label(RichText::new(t("devices.subtitle")).color(MUTED));
        ui.add_space(18.0);
        ui.set_max_width(720.0);
        let aliases: Vec<String> = self.cfg.devices.keys().cloned().collect();
        let only_one = aliases.len() <= 1;
        let mut remove: Option<String> = None;
        for alias in aliases {
            hairline(ui, LINE_SOFT);
            ui.add_space(10.0);
            let Some(d) = self.cfg.devices.get_mut(&alias) else {
                continue;
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(&alias).font(semibold(16.0)));
                let kind = if d.backend == config::Backend::Hidpp {
                    t("devices.kind_hidpp")
                } else {
                    t("devices.kind_evdev")
                };
                ui.label(RichText::new(kind).monospace().size(12.0).color(MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            !only_one,
                            egui::Button::new(RichText::new(t("common.remove")).color(MUTED)),
                        )
                        .clicked()
                    {
                        remove = Some(alias.clone());
                    }
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(150.0, 26.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_size(Vec2::new(150.0, 26.0));
                        ui.label(RichText::new(t("devices.name_contains")).color(MUTED));
                    },
                );
                *changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut d.match_name)
                            .desired_width(300.0)
                            .font(FontId::monospace(13.0)),
                    )
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(150.0, 26.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_size(Vec2::new(150.0, 26.0));
                        ui.label(
                            RichText::new(if d.backend == config::Backend::Hidpp {
                                t("devices.gkeys")
                            } else {
                                t("devices.keys")
                            })
                            .color(MUTED),
                        );
                    },
                );
                if d.backend == config::Backend::Hidpp {
                    let mut n = d.gkeys.unwrap_or(5);
                    if ui.add(egui::DragValue::new(&mut n).range(1..=32)).changed() {
                        d.gkeys = Some(n);
                        *changed = true;
                    }
                } else {
                    let buf = self
                        .dev_edit
                        .entry(alias.clone())
                        .or_insert_with(|| d.buttons.join(", "));
                    let r = ui.add(
                        egui::TextEdit::singleline(buf)
                            .desired_width(420.0)
                            .font(FontId::monospace(13.0))
                            .hint_text(t("devices.buttons_hint")),
                    );
                    if r.changed() {
                        d.buttons = parse_button_list(buf);
                        *changed = true;
                    }
                }
            });
            if d.backend == config::Backend::Evdev {
                ui.horizontal(|ui| {
                    ui.add_space(150.0 + ui.spacing().item_spacing.x);
                    if self.learn.as_ref().is_some_and(|l| l.alias == alias) {
                        ui.label(RichText::new(t("devices.press_now")).color(accent));
                        if ui.button(t("common.cancel")).clicked() {
                            self.learn = None;
                        }
                    } else if ui
                        .button(RichText::new(t("devices.detect")).monospace().size(12.0).color(accent))
                        .clicked()
                    {
                        // Fokus abgeben, damit die gedrückte Taste nicht im Textfeld oder auf dem Knopf landet
                        if let Some(id) = ui.memory(|m| m.focused()) {
                            ui.memory_mut(|m| m.surrender_focus(id));
                        }
                        let cancel = Arc::new(AtomicBool::new(false));
                        let rx =
                            capture_button(d.match_name.clone(), std::time::Duration::from_secs(10), cancel.clone());
                        self.learn = Some(Learn {
                            alias: alias.clone(),
                            rx,
                            cancel,
                        });
                    }
                });
            }
            ui.add_space(10.0);
        }
        hairline(ui, LINE_SOFT);
        if let Some(a) = remove {
            self.cfg.remove_device(&a);
            self.dev_edit.remove(&a);
            if self.device == a {
                self.device = self.cfg.devices.keys().next().cloned().unwrap_or_default();
            }
            *changed = true;
        }

        ui.add_space(22.0);
        ui.label(RichText::new(t("devices.add_title")).font(semibold(16.0)));
        ui.label(RichText::new(t("devices.add_hint")).color(MUTED));
        ui.add_space(10.0);
        let mut alias_field = None;
        ui.horizontal(|ui| {
            label_caps(ui, t("devices.alias"));
            alias_field = Some(
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_alias)
                        .desired_width(130.0)
                        .font(FontId::monospace(13.0))
                        .hint_text(t("devices.alias_example")),
                ),
            );
            label_caps(ui, t("devices.name_contains"));
            ui.add(
                egui::TextEdit::singleline(&mut self.new_match)
                    .desired_width(260.0)
                    .font(FontId::monospace(13.0))
                    .hint_text(t("devices.match_hint")),
            );
        });
        let alias = self.new_alias.trim().to_string();
        let alias_ok = is_valid_alias(&alias);
        let free = !self.cfg.devices.contains_key(&alias);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let ok = alias_ok && free && !self.new_match.trim().is_empty();
            if ui
                .add_enabled(
                    ok,
                    egui::Button::new(RichText::new(t("devices.add")).monospace().size(12.0).color(if ok {
                        accent
                    } else {
                        MUTED
                    })),
                )
                .clicked()
            {
                self.cfg.add_evdev_device(&alias, self.new_match.trim());
                self.device = alias.clone();
                self.new_alias.clear();
                self.new_match.clear();
                self.status = t("status.device_added").into();
                *changed = true;
            }
            if !alias.is_empty() && !alias_ok {
                ui.label(RichText::new(t("devices.alias_invalid")).color(WARN));
            } else if !alias.is_empty() && !free {
                ui.label(RichText::new(t("devices.alias_taken")).color(WARN));
            }
        });
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            label_caps(ui, t("devices.detected"));
            if ui
                .add(
                    egui::Button::new(RichText::new(t("devices.refresh")).monospace().size(12.0).color(MUTED))
                        .frame_when_inactive(false),
                )
                .clicked()
            {
                self.input_names = list_input_names();
            }
        });
        ui.add_space(6.0);
        // Zeilen ohne Abstand wie links bei den Einstellungen und G-Tasten
        ui.spacing_mut().item_spacing.y = 0.0;
        hairline(ui, LINE_SOFT);
        let names = self.input_names.clone();
        for n in names {
            let lower = n.to_lowercase();
            let used = self
                .cfg
                .devices
                .iter()
                .find(|(_, d)| lower.contains(&d.match_name.to_lowercase()))
                .map(|(alias, _)| alias.clone());
            let selected = self.new_match == n;
            let sub = match (&used, selected) {
                (_, true) => t("devices.row_selected").to_string(),
                (Some(alias), false) => tf("devices.row_configured", &[("alias", alias)]),
                (None, false) => t("devices.row_add").to_string(),
            };
            if library_row(ui, &n, &sub, "", selected, accent) {
                self.new_match = n;
                // Zum Formular springen, damit man sieht, was passiert ist.
                if let Some(field) = &alias_field {
                    field.request_focus();
                    field.scroll_to_me(Some(egui::Align::Center));
                }
            }
        }
    }
}
