//! Zustand der Oberfläche und Ablauf eines Frames.
use crate::steps_editor::*;
use crate::theme::{self, *};
use crate::{daemon, device};
use eframe::egui::{self, Color32};
use macro_hub_core::config::{self, Config};
use macro_hub_core::input::list_input_names;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::Receiver,
    Arc,
};

#[derive(PartialEq, Clone, Copy)]
pub(crate) enum View {
    Macros,
    Appearance,
    Devices,
    Device,
    Daemon,
    About,
}

pub(crate) struct Learn {
    pub(crate) alias: String,
    pub(crate) rx: Receiver<Result<Option<String>, String>>,
    pub(crate) cancel: Arc<AtomicBool>,
}

impl Drop for Learn {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

pub(crate) struct App {
    pub(crate) cfg: Config,
    pub(crate) ui_cfg: UiConfig,
    pub(crate) view: View,
    pub(crate) selected: Option<String>,
    /// Kurzname des Geräts, dessen Tasten gerade angezeigt werden
    pub(crate) device: String,
    pub(crate) dev_edit: std::collections::HashMap<String, String>,
    pub(crate) new_alias: String,
    pub(crate) new_match: String,
    pub(crate) input_names: Vec<String>,
    /// laufende Tastenerkennung
    pub(crate) learn: Option<Learn>,
    pub(crate) rename_buf: String,
    pub(crate) rename_for: Option<String>,
    pub(crate) status: String,
    pub(crate) dirty: bool,
    /// Id der Zeile, deren Tastenkombination gerade aufgenommen wird
    pub(crate) recording: Option<egui::Id>,
    /// Grafische Ansicht: Pfad zum gewählten Schritt (Index je Verschachtelung)
    pub(crate) graph_sel: Option<Vec<usize>>,
    /// Stand der Datei beim Laden bzw. Speichern, für "Zurücksetzen"
    pub(crate) saved: Config,
    pub(crate) hex_input: String,
    pub(crate) dev_rx: Option<Receiver<device::Report>>,
    pub(crate) dev: Option<Result<device::DeviceInfo, String>>,
    /// Akkus aller Funkgeräte für die Status-Seite, mit HID++-Angaben wo möglich
    pub(crate) batteries: Vec<(device::Battery, Option<device::DeviceInfo>)>,
    /// Eingerichtete evdev-Geräte: (Kurzname, Namen der gefundenen Eingänge)
    pub(crate) evdev_status: Vec<(String, Vec<String>)>,
    pub(crate) daemon_rx: Option<Receiver<daemon::Status>>,
    pub(crate) daemon: Option<daemon::Status>,
}

impl App {
    pub(crate) fn new() -> Self {
        let (cfg, status) = match config::load() {
            Ok(c) => (c, format!("Geladen: {}", config::config_path().display())),
            Err(e) => (Config::default(), format!("Fehler beim Laden: {e}")),
        };
        let ui_cfg = UiConfig::load();
        // Nur zum Testen: Startansicht und Taste per Umgebungsvariable wählen.
        let view = match std::env::var("MACROHUB_VIEW").as_deref() {
            Ok("appearance") => View::Appearance,
            Ok("device") => View::Device,
            Ok("devices") => View::Devices,
            Ok("daemon") => View::Daemon,
            Ok("about") => View::About,
            _ => View::Macros,
        };
        let selected = std::env::var("MACROHUB_KEY")
            .ok()
            .and_then(|k| cfg.owner("g915", &format!("G{k}")).map(str::to_string))
            .or_else(|| cfg.macros.keys().next().cloned());
        let device = if cfg.devices.contains_key("g915") {
            "g915".to_string()
        } else {
            cfg.devices.keys().next().cloned().unwrap_or_default()
        };
        let mut app = Self {
            saved: cfg.clone(),
            cfg,
            hex_input: ui_cfg.accent.clone(),
            ui_cfg,
            view,
            selected,
            device,
            dev_edit: Default::default(),
            new_alias: String::new(),
            new_match: String::new(),
            input_names: list_input_names(),
            learn: None,
            rename_buf: String::new(),
            rename_for: None,
            status,
            dirty: false,
            recording: None,
            graph_sel: None,
            dev_rx: None,
            dev: None,
            batteries: Vec::new(),
            evdev_status: Vec::new(),
            daemon_rx: None,
            daemon: None,
        };
        if view == View::Device {
            app.refresh_device();
        }
        if view == View::Daemon {
            app.daemon_rx = Some(daemon::spawn_query());
        }
        app
    }

    pub(crate) fn device_buttons(&self) -> Vec<String> {
        self.cfg
            .devices
            .get(&self.device)
            .map(|d| d.button_names())
            .unwrap_or_default()
    }

    pub(crate) fn owner(&self, button: &str) -> Option<String> {
        self.cfg.owner(&self.device, button).map(str::to_string)
    }

    pub(crate) fn device_title(&self, alias: &str) -> String {
        match self.cfg.devices.get(alias) {
            Some(d) => d.title.clone().unwrap_or_else(|| {
                if d.backend == config::Backend::Hidpp {
                    format!("{} G-Tasten", alias.to_uppercase())
                } else {
                    alias.to_string()
                }
            }),
            None => alias.to_string(),
        }
    }

    pub(crate) fn accent(&self) -> Color32 {
        self.ui_cfg.color()
    }

    pub(crate) fn set_accent(&mut self, ctx: &egui::Context, hex: &str) {
        if parse_hex(hex).is_some() {
            self.ui_cfg.accent = hex.to_lowercase();
            self.hex_input = self.ui_cfg.accent.clone();
            theme::apply(ctx, self.ui_cfg.color(), self.ui_cfg.scale);
            if let Err(e) = self.ui_cfg.save() {
                self.status = format!("Farbe nicht gespeichert: {e}");
            }
        }
    }

    pub(crate) fn save(&mut self) {
        match config::save(&self.cfg) {
            Ok(()) => {
                self.dirty = false;
                self.saved = self.cfg.clone();
                self.status = "Gespeichert – ein laufender Daemon übernimmt die Änderung automatisch.".into();
            }
            Err(e) => self.status = format!("Nicht gespeichert: {e}"),
        }
    }

    pub(crate) fn refresh_device(&mut self) {
        self.dev = None;
        let needle = self
            .cfg
            .devices
            .values()
            .find(|d| d.backend == config::Backend::Hidpp)
            .map(|d| d.match_name.clone())
            .unwrap_or_else(|| "G915".into());
        self.dev_rx = Some(device::spawn(needle));
        self.evdev_status = self
            .cfg
            .devices
            .iter()
            .filter(|(_, d)| d.backend == config::Backend::Evdev)
            .map(|(alias, d)| {
                let nodes = macro_hub_core::input::find_input_nodes(&d.match_name);
                (alias.clone(), nodes.into_iter().map(|(_, name)| name).collect())
            })
            .collect();
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let accent = self.accent();
        let mut captured = if self.recording.is_some() {
            captured_combo(&ctx)
        } else {
            None
        };
        let mut changed = false;

        // Tastenerkennung: Ergebnis übernehmen; beim Verlassen der Seite abbrechen.
        if self.view != View::Devices {
            self.learn = None;
        }
        if let Some(l) = &self.learn {
            match l.rx.try_recv() {
                Ok(result) => {
                    let alias = l.alias.clone();
                    self.learn = None;
                    match result {
                        Ok(Some(key)) => {
                            if let Some(buttons) = self.cfg.add_button(&alias, &key) {
                                let list = buttons.join(", ");
                                self.dev_edit.insert(alias, list);
                                self.status = format!("{key} erkannt – zum Übernehmen speichern.");
                                changed = true;
                            }
                        }
                        Ok(None) => {
                            self.status =
                                "Keine Taste erkannt. Manche Tasten (z. B. DPI) senden kein Signal an Linux.".into()
                        }
                        Err(e) => self.status = format!("Erkennung fehlgeschlagen: {e}"),
                    }
                }
                Err(_) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            }
        }

        // Ergebnis der Geräteabfrage einsammeln
        if let Some(rx) = &self.dev_rx {
            if let Ok(r) = rx.try_recv() {
                self.dev = Some(r.keyboard);
                self.batteries = r.others;
                self.dev_rx = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }

        if let Some(rx) = &self.daemon_rx {
            if let Ok(r) = rx.try_recv() {
                self.daemon = Some(r);
                self.daemon_rx = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }

        self.top_bar(ui, accent);
        self.status_bar(ui);
        self.sidebar(ui, accent, &mut changed);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(36, 26)),
            )
            .show(ui, |ui| match self.view {
                View::Macros => self.macros_view(ui, accent, &mut captured, &mut changed),
                View::Appearance => {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.appearance_view(ui, &ctx, accent));
                }
                View::Devices => {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.devices_view(ui, accent, &mut changed));
                }
                View::Device => {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.device_view(ui, accent));
                }
                View::Daemon => {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.daemon_view(ui, accent));
                }
                View::About => {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.about_view(ui, accent));
                }
            });

        if self.recording.is_some() {
            ctx.request_repaint();
        }
        if changed {
            self.dirty = true;
        }
    }
}
