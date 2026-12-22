//! Seite "Status".
use crate::app::App;
use crate::theme::*;
use crate::widgets::*;
use eframe::egui::{self, Color32, RichText, Sense, Stroke, Vec2};

impl App {
    pub(crate) fn device_view(&mut self, ui: &mut egui::Ui, accent: Color32) {
        label_caps(ui, "Einstellungen");
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Status").font(semibold(28.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        self.dev_rx.is_none(),
                        egui::Button::new(RichText::new("Aktualisieren").monospace().size(12.0)),
                    )
                    .clicked()
                {
                    self.refresh_device();
                }
            });
        });
        ui.add_space(18.0);
        ui.set_max_width(660.0);
        self.keyboard_status(ui, accent);
        self.other_status(ui);
    }

    fn keyboard_status(&mut self, ui: &mut egui::Ui, accent: Color32) {
        if self.dev_rx.is_some() {
            ui.label(RichText::new("Suche G915 …").color(MUTED));
            return;
        }
        match &self.dev {
            None => {
                ui.label(RichText::new("Noch nicht abgefragt.").color(MUTED));
            }
            Some(Err(e)) => {
                ui.label(RichText::new("Tastatur nicht gefunden").color(WARN).strong());
                ui.label(RichText::new(e).color(MUTED));
                ui.add_space(6.0);
                ui.label(RichText::new("Läuft sie im Funkbetrieb mit leerem Akku, hilft Laden am Kabel.").color(MUTED));
            }
            Some(Ok(d)) => {
                let d = d.clone();
                kv(ui, "Name", |ui| {
                    ui.label(&d.name);
                });
                kv(ui, "Verbindung", |ui| {
                    ui.label(if d.wired { "USB-Kabel" } else { "Funk (Empfänger)" });
                });
                if let Some((mv, flags)) = d.battery {
                    kv(ui, "Akku", |ui| {
                        let frac = ((mv as f32 - 3300.0) / 900.0).clamp(0.0, 1.0);
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(120.0, 8.0), Sense::hover());
                        ui.painter()
                            .rect_stroke(rect, 2.0, Stroke::new(1.0, FIELD_LINE), egui::StrokeKind::Inside);
                        let fill = egui::Rect::from_min_size(rect.min, Vec2::new(rect.width() * frac, rect.height()));
                        ui.painter()
                            .rect_filled(fill, 2.0, if mv < 3600 { WARN } else { accent });
                        let charging = if flags & 0x80 != 0 { " · lädt" } else { "" };
                        ui.label(
                            RichText::new(format!("{:.2} V{charging}", mv as f32 / 1000.0).replace('.', ","))
                                .monospace(),
                        );
                    });
                }
                kv(ui, "Protokoll", |ui| {
                    ui.label(RichText::new(&d.protocol).monospace());
                });
                if let Some(n) = d.gkeys {
                    kv(ui, "G-Tasten", |ui| {
                        ui.label(format!("{n} erkannt"));
                    });
                }
                kv(ui, "Schnittstelle", |ui| {
                    ui.label(RichText::new(format!("{} · Index 0x{:02x}", d.path, d.index)).monospace());
                });
                hairline(ui, LINE_SOFT);
                if let Some((mv, _)) = d.battery {
                    if mv < 3600 {
                        ui.add_space(14.0);
                        ui.label(RichText::new("Akku fast leer. Bei sehr niedriger Spannung trennt die Tastatur den Funk und arbeitet nur noch am Kabel.").color(WARN));
                    }
                }
            }
        }
    }

    /// Weitere eingerichtete Geräte und die Akkus der übrigen Funkgeräte.
    fn other_status(&self, ui: &mut egui::Ui) {
        for (alias, nodes) in &self.evdev_status {
            ui.add_space(22.0);
            ui.label(RichText::new(self.device_title(alias)).font(semibold(16.0)));
            ui.add_space(6.0);
            kv(ui, "Verbindung", |ui| {
                if nodes.is_empty() {
                    ui.label(RichText::new("nicht gefunden").color(WARN));
                } else {
                    ui.label("verbunden");
                }
            });
            for name in nodes {
                kv(ui, "Eingang", |ui| {
                    ui.label(RichText::new(name).monospace());
                });
            }
        }
        // Die Tastatur steht schon oben, mit Spannung statt geschätzter Prozentzahl.
        let shown = self.dev.as_ref().and_then(|d| d.as_ref().ok()).map(|d| d.name.as_str());
        let others: Vec<_> = self
            .batteries
            .iter()
            .filter(|b| !shown.is_some_and(|n| n.eq_ignore_ascii_case(&b.name)))
            .collect();
        if others.is_empty() {
            return;
        }
        ui.add_space(22.0);
        ui.label(RichText::new("Weitere Funkgeräte").font(semibold(16.0)));
        ui.add_space(6.0);
        for b in others {
            kv(ui, &b.name, |ui| {
                let percent = b.percent.map_or("unbekannt".to_string(), |p| format!("{p} %"));
                let charging = if b.charging { " · lädt" } else { "" };
                ui.label(RichText::new(format!("Akku {percent}{charging}")).monospace());
            });
        }
    }
}
