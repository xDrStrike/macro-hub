//! Linke Spalte: Tasten und Makros bzw. Einstellungs-Navigation.
use crate::app::{App, View};
use crate::daemon;
use crate::theme::*;
use crate::widgets::*;
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke, Vec2};
use macro_hub_core::config;
use macro_hub_core::i18n::t;
use macro_hub_core::input::list_input_names;

impl App {
    pub(crate) fn sidebar(&mut self, ui: &mut egui::Ui, accent: Color32, changed: &mut bool) {
        egui::Panel::left("side")
            .frame(egui::Frame::new().fill(BG))
            .resizable(false)
            .exact_size(270.0)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                if self.view == View::Macros {
                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        if self.cfg.devices.len() > 1 {
                            let titles: Vec<(String, String)> = self
                                .cfg
                                .devices
                                .keys()
                                .map(|a| (a.clone(), self.device_title(a)))
                                .collect();
                            let cur = self.device_title(&self.device);
                            egui::ComboBox::from_id_salt("device")
                                .width(200.0)
                                .selected_text(cur)
                                .show_ui(ui, |ui| {
                                    for (alias, title) in titles {
                                        if ui.selectable_label(self.device == alias, title).clicked() {
                                            self.device = alias;
                                        }
                                    }
                                });
                        } else {
                            label_caps(ui, &self.device_title(&self.device));
                        }
                    });
                    ui.add_space(10.0);
                    hairline(ui, LINE_SOFT);
                    let evdev = self
                        .cfg
                        .devices
                        .get(&self.device)
                        .map(|d| d.backend == config::Backend::Evdev)
                        .unwrap_or(false);
                    for key in self.device_buttons() {
                        let assigned = self.owner(&key);
                        let mode = self
                            .cfg
                            .bound_macro(&self.device, &key)
                            .map(|m| mode_name(m.mode).to_string())
                            .unwrap_or_default();
                        let (title, sub) = match &assigned {
                            Some(n) => (
                                n.clone(),
                                if evdev {
                                    format!("{} · {mode}", short_name(&key))
                                } else {
                                    mode
                                },
                            ),
                            None => (String::new(), String::new()),
                        };
                        let sel = assigned.is_some() && assigned == self.selected;
                        let label: String = short_name(&key).chars().take(3).collect();
                        let title = if assigned.is_none() && evdev {
                            String::new()
                        } else {
                            title
                        };
                        if key_row(ui, &label, &title, &sub, sel, accent, 52.0) {
                            if let Some(n) = assigned {
                                self.selected = Some(n);
                                self.recording = None;
                            }
                        }
                    }
                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        label_caps(ui, t("side.macros"));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_space(14.0);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(t("side.new")).monospace().size(12.0).color(accent),
                                    )
                                    .frame_when_inactive(false),
                                )
                                .clicked()
                            {
                                self.new_macro();
                                *changed = true;
                            }
                        });
                    });
                    ui.add_space(10.0);
                    hairline(ui, LINE_SOFT);
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        if self.cfg.macros.is_empty() {
                            ui.add_space(14.0);
                            ui.horizontal(|ui| {
                                ui.add_space(20.0);
                                ui.label(RichText::new(t("side.no_macros")).color(MUTED));
                            });
                        }
                        let names: Vec<String> = self.cfg.macros.keys().cloned().collect();
                        for name in names {
                            let m = &self.cfg.macros[&name];
                            let sub = format!("{} · {}", mode_name(m.mode), steps_label(m.steps.len()));
                            let keys: Vec<String> = self
                                .device_buttons()
                                .into_iter()
                                .filter(|k| self.owner(k).as_ref() == Some(&name))
                                .map(|k| short_name(&k).to_string())
                                .collect();
                            let sel = self.selected.as_deref() == Some(name.as_str());
                            if library_row(ui, &name, &sub, &keys.join(" "), sel, accent) {
                                self.selected = Some(name.clone());
                                self.recording = None;
                            }
                        }
                    });
                } else {
                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        label_caps(ui, t("common.settings"));
                    });
                    ui.add_space(10.0);
                    hairline(ui, LINE_SOFT);
                    for (v, name) in [
                        (View::Appearance, t("nav.appearance")),
                        (View::Devices, t("nav.devices")),
                        (View::Device, t("nav.status")),
                        (View::Daemon, t("nav.daemon")),
                        (View::About, t("nav.about")),
                    ] {
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::click());
                        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        let sel = self.view == v;
                        if sel {
                            ui.painter().rect_filled(rect, 0.0, RAISED);
                        } else if resp.hovered() {
                            ui.painter().rect_filled(rect, 0.0, HOVER);
                        }
                        ui.painter()
                            .line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, LINE_SOFT));
                        let font = FontId::proportional(14.0);
                        ui.painter().text(
                            rect.left_center() + Vec2::new(20.0, 0.0),
                            Align2::LEFT_CENTER,
                            name,
                            font,
                            if sel { TEXT } else { MUTED },
                        );
                        if resp.clicked() {
                            self.view = v;
                            if v == View::Device && self.dev.is_none() && self.dev_rx.is_none() {
                                self.refresh_device();
                            }
                            if v == View::Devices {
                                self.input_names = list_input_names();
                            }
                            if v == View::Daemon && self.daemon_rx.is_none() {
                                self.daemon_rx = Some(daemon::spawn_query());
                            }
                        }
                    }
                }
            });
    }
}
