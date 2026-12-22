//! Kopf- und Statuszeile.
use crate::app::{App, View};
use crate::theme::*;
use crate::widgets::*;
use eframe::egui::{self, Color32, RichText, Stroke};
use macro_hub_core::config;

impl App {
    pub(crate) fn top_bar(&mut self, ui: &mut egui::Ui, accent: Color32) {
        egui::Panel::top("top")
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(20, 10)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("MACRO HUB").font(mono_medium(14.0)));
                    if self.view != View::Macros {
                        ui.add_space(14.0);
                        label_caps(ui, "Einstellungen");
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.view == View::Macros {
                            if primary_button(ui, "Speichern", accent).clicked() && self.dirty {
                                match config::save(&self.cfg) {
                                    Ok(()) => {
                                        self.dirty = false;
                                        self.status =
                                            "Gespeichert – ein laufender Daemon übernimmt die Änderung automatisch."
                                                .into();
                                    }
                                    Err(e) => self.status = format!("Nicht gespeichert: {e}"),
                                }
                            }
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("Neu laden").color(MUTED))
                                        .stroke(Stroke::NONE)
                                        .fill(Color32::TRANSPARENT),
                                )
                                .clicked()
                            {
                                let (view, ui_cfg) = (self.view, self.ui_cfg.clone());
                                *self = App::new();
                                self.view = view;
                                self.ui_cfg = ui_cfg;
                            }
                            if self.dirty {
                                label_caps(ui, "Ungespeichert");
                            }
                            if ui
                                .add(egui::Button::new(RichText::new("Einstellungen").color(MUTED)))
                                .clicked()
                            {
                                self.view = View::Appearance;
                                self.recording = None;
                            }
                        } else if ui
                            .add(
                                egui::Button::new(RichText::new("← Zurück zu den Makros").color(MUTED))
                                    .stroke(Stroke::NONE)
                                    .fill(Color32::TRANSPARENT),
                            )
                            .clicked()
                        {
                            self.view = View::Macros;
                        }
                    });
                });
            });
    }

    pub(crate) fn status_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("bottom")
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::symmetric(20, 6)))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(self.status.to_uppercase())
                        .monospace()
                        .size(12.0)
                        .color(MUTED),
                );
            });
    }
}
