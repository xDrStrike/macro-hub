//! Seite "Über".
use crate::app::App;
use crate::theme::*;
use crate::widgets::*;
use eframe::egui::{self, Color32, RichText};

impl App {
    pub(crate) fn about_view(&mut self, ui: &mut egui::Ui, accent: Color32) {
        label_caps(ui, "Einstellungen");
        ui.add_space(4.0);
        ui.label(RichText::new("Über").font(semibold(28.0)));
        ui.add_space(18.0);
        ui.set_max_width(700.0);
        let cfg = macro_hub_core::config::config_path();
        kv(ui, "Version", |ui| {
            ui.label(RichText::new(env!("CARGO_PKG_VERSION")).monospace());
        });
        kv(ui, "Konfiguration", |ui| {
            ui.label(RichText::new(cfg.display().to_string()).monospace());
        });
        kv(ui, "Darstellung", |ui| {
            ui.label(RichText::new(cfg.with_file_name("ui.toml").display().to_string()).monospace());
        });
        kv(ui, "Quellcode", |ui| {
            ui.add(egui::Hyperlink::from_label_and_url(
                RichText::new("github.com/xDrStrike/G915-macro-hub")
                    .monospace()
                    .color(accent),
                "https://github.com/xDrStrike/G915-macro-hub",
            ));
        });
        hairline(ui, LINE_SOFT);
        ui.add_space(14.0);
        ui.label(
            RichText::new("Makros für Tastaturen und Mäuse. Inoffizielles Werkzeug, nicht mit Logitech verbunden.")
                .color(MUTED),
        );
        ui.add_space(14.0);
        if ui
            .button(RichText::new("Konfigurationsordner öffnen").monospace().size(12.0))
            .clicked()
        {
            if let Some(dir) = cfg.parent() {
                let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
            }
        }
    }
}
