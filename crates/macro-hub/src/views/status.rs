//! Seite "Status".
use crate::app::App;
use crate::device::{Battery, DeviceInfo};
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
        let title = match self.keyboard_battery().and_then(|b| b.percent) {
            Some(p) => format!("Tastatur · Akku {p} %"),
            None => "Tastatur".to_string(),
        };
        section(ui, "keyboard", &title, true, |ui| self.keyboard_status(ui, accent));
        self.other_status(ui, accent);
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
                device_rows(ui, accent, &d.name, Some(d), self.keyboard_battery());
                if d.battery.is_some_and(|(mv, _)| mv < 3600) {
                    ui.add_space(14.0);
                    ui.label(RichText::new("Akku fast leer. Bei sehr niedriger Spannung trennt die Tastatur den Funk und arbeitet nur noch am Kabel.").color(WARN));
                }
            }
        }
    }

    /// Akku der Tastatur laut Kernel; er rechnet ihre Spannung in Prozent um.
    fn keyboard_battery(&self) -> Option<&Battery> {
        let name = &self.dev.as_ref()?.as_ref().ok()?.name;
        let found = self.batteries.iter().find(|(b, _)| b.name.eq_ignore_ascii_case(name));
        found.map(|(b, _)| b)
    }

    /// Weitere eingerichtete Geräte und die Akkus der übrigen Funkgeräte.
    fn other_status(&self, ui: &mut egui::Ui, accent: Color32) {
        for (alias, nodes) in &self.evdev_status {
            let state = if nodes.is_empty() {
                "nicht gefunden"
            } else {
                "verbunden"
            };
            let title = format!("{} · {state}", self.device_title(alias));
            section(ui, ("evdev", alias), &title, false, |ui| {
                kv(ui, "Verbindung", |ui| {
                    let color = if nodes.is_empty() { WARN } else { TEXT };
                    ui.label(RichText::new(state).color(color));
                });
                for name in nodes {
                    kv(ui, "Eingang", |ui| {
                        ui.label(RichText::new(name).monospace());
                    });
                }
            });
        }
        // Die Tastatur steht schon oben.
        let keyboard = self.keyboard_battery().map(|b| b.id.as_str());
        for (b, info) in &self.batteries {
            if keyboard == Some(b.id.as_str()) {
                continue;
            }
            let title = match b.percent {
                Some(p) => format!("{} · Akku {p} %", b.name),
                None => b.name.clone(),
            };
            section(ui, ("battery", &b.id), &title, false, |ui| {
                device_rows(ui, accent, &b.name, info.as_ref(), Some(b));
            });
        }
    }
}

/// Dieselben Zeilen für jedes Funkgerät; was es nicht gibt oder nicht meldet, steht als solches da.
fn device_rows(ui: &mut egui::Ui, accent: Color32, name: &str, info: Option<&DeviceInfo>, kernel: Option<&Battery>) {
    let unknown = |ui: &mut egui::Ui| {
        ui.label(RichText::new("keine Angabe").color(MUTED));
    };
    kv(ui, "Name", |ui| {
        ui.label(name);
    });
    kv(ui, "Verbindung", |ui| match info {
        Some(d) => {
            ui.label(if d.wired { "USB-Kabel" } else { "Funk (Empfänger)" });
        }
        None => unknown(ui),
    });
    kv(ui, "Akku", |ui| {
        let reported = info.and_then(|d| d.percent);
        let voltage = info.and_then(|d| d.battery);
        let percent = kernel.and_then(|b| b.percent).or(reported.map(|(p, _)| p));
        let charging = kernel.is_some_and(|b| b.status.as_deref() == Some("Charging"))
            || voltage.is_some_and(|(_, flags)| flags & 0x80 != 0);
        let Some(p) = percent else {
            unknown(ui);
            return;
        };
        let low = p < 20 || voltage.is_some_and(|(mv, _)| mv < 3600);
        battery_bar(ui, f32::from(p) / 100.0, if low { WARN } else { accent });
        let mut text = format!("{p} %");
        if let Some((mv, _)) = voltage {
            text += &format!(" ({:.2} V)", f32::from(mv) / 1000.0).replace('.', ",");
        }
        if charging {
            text += " · lädt";
        }
        ui.label(RichText::new(text).monospace());
    });
    kv(ui, "Protokoll", |ui| match info {
        Some(d) => {
            ui.label(RichText::new(&d.protocol).monospace());
        }
        None => unknown(ui),
    });
    kv(ui, "G-Tasten", |ui| match info {
        Some(d) => match d.gkeys {
            Some(n) => {
                ui.label(format!("{n} erkannt"));
            }
            None => {
                ui.label(RichText::new("keine, das Gerät hat diese Funktion nicht").color(MUTED));
            }
        },
        None => unknown(ui),
    });
    kv(ui, "Schnittstelle", |ui| match info {
        Some(d) => {
            ui.label(RichText::new(format!("{} · Index 0x{:02x}", d.path, d.index)).monospace());
        }
        None => unknown(ui),
    });
    hairline(ui, LINE_SOFT);
}

/// Ausklappbarer Abschnitt eines Geräts. `salt` hält den Zustand, auch wenn sich der Titel ändert.
fn section(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    title: &str,
    open: bool,
    body: impl FnOnce(&mut egui::Ui),
) {
    ui.add_space(8.0);
    egui::CollapsingHeader::new(RichText::new(title).font(semibold(16.0)))
        .id_salt(salt)
        .default_open(open)
        .show(ui, body);
}

fn battery_bar(ui: &mut egui::Ui, fraction: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(120.0, 8.0), Sense::hover());
    ui.painter()
        .rect_stroke(rect, 2.0, Stroke::new(1.0, FIELD_LINE), egui::StrokeKind::Inside);
    let fill = egui::Rect::from_min_size(rect.min, Vec2::new(rect.width() * fraction, rect.height()));
    ui.painter().rect_filled(fill, 2.0, color);
}
