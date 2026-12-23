//! Zustand der Oberfläche und Ablauf eines Frames.
use crate::steps_editor::*;
use crate::theme::{self, *};
use crate::{daemon, device};
use eframe::egui::{self, Color32};
use macro_hub_core::config::{self, Config, Step};
use macro_hub_core::input::{list_input_names, record_keys};
use macro_hub_core::record::{is_complete, to_steps, Stroke};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::Receiver,
    Arc,
};
use std::time::{Duration, Instant};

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

/// Laufende Aufnahme einer Tastenfolge. Die Schritte werden an das Makro angehängt.
pub(crate) struct Sequence {
    rx: Receiver<Result<Stroke, String>>,
    cancel: Arc<AtomicBool>,
    strokes: Vec<Stroke>,
    macro_name: String,
    /// Schritte, die vor der Aufnahme schon da waren
    base: Vec<Step>,
    started: Instant,
    /// Offenes "+"-Menü: Ebene, an die die nächste Eingabe angehängt wird
    pub(crate) quick: Option<Vec<usize>>,
}

/// Das gerade offene "+"-Menü: Ebene und die Flächen von Knopf und Menü.
pub(crate) struct PlusMenu {
    pub(crate) path: Vec<usize>,
    pub(crate) rects: [egui::Rect; 2],
}

impl Drop for Sequence {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Obergrenzen, falls die Aufnahme vergessen wird
const SEQUENCE_MAX: Duration = Duration::from_secs(300);
const SEQUENCE_MAX_STROKES: usize = 1000;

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
    pub(crate) sequence: Option<Sequence>,
    /// Nur hier wirken Klicks während einer Aufnahme (Stopp-Knopf bzw. Menü).
    pub(crate) capture_controls: Vec<egui::Rect>,
    /// Das "+"-Menü im nächsten Durchlauf schließen
    pub(crate) close_menu: bool,
    /// Aufnahme übernimmt auch Pausen und Haltezeiten
    pub(crate) record_times: bool,
    /// Deutsches Tastaturlayout: Kacheln zeigen z. B. Z für die Taste "y"
    pub(crate) german_layout: bool,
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
            sequence: None,
            capture_controls: Vec::new(),
            close_menu: false,
            record_times: true,
            german_layout: german_layout(),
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

    pub(crate) fn start_sequence(&mut self, ctx: &egui::Context) {
        let Some(name) = self.selected.clone() else { return };
        let Some(m) = self.cfg.macros.get(&name) else { return };
        // Der leere Platzhalter eines neuen Makros würde das Speichern verhindern.
        let base = m
            .steps
            .iter()
            .filter(|s| s.key.as_deref() != Some(""))
            .cloned()
            .collect();
        let cancel = Arc::new(AtomicBool::new(false));
        self.sequence = Some(Sequence {
            rx: record_keys(cancel.clone()),
            cancel,
            strokes: Vec::new(),
            macro_name: name,
            base,
            started: Instant::now(),
            quick: None,
        });
        self.capture_controls.clear();
        self.recording = None;
        self.graph_sel = None;
        if let Some(focused) = ctx.memory(|m| m.focused()) {
            ctx.memory_mut(|m| m.surrender_focus(focused));
        }
        self.status = "Aufnahme läuft – Tasten oder Maustasten drücken, dann auf Stopp.".into();
    }

    /// Solange das "+"-Menü offen ist, wird die nächste Taste oder Maustaste direkt angehängt.
    pub(crate) fn follow_plus_menu(&mut self, ctx: &egui::Context, menu: Option<PlusMenu>) {
        let full = self.sequence.as_ref().is_some_and(|s| s.quick.is_none());
        let Some(menu) = menu else {
            if !full {
                self.sequence = None;
            }
            return;
        };
        if full {
            return;
        }
        // Ohne Fokus nie mitlesen, sonst landen fremde Eingaben im Makro.
        if !ctx.input(|i| i.focused) {
            self.sequence = None;
            self.close_menu = true;
            ctx.request_repaint();
            return;
        }
        self.capture_controls = menu.rects.to_vec();
        if self.sequence.as_ref().and_then(|s| s.quick.as_ref()) == Some(&menu.path) {
            return;
        }
        let Some(name) = self.selected.clone() else { return };
        let cancel = Arc::new(AtomicBool::new(false));
        self.sequence = Some(Sequence {
            rx: record_keys(cancel.clone()),
            cancel,
            strokes: Vec::new(),
            macro_name: name,
            base: Vec::new(),
            started: Instant::now(),
            quick: Some(menu.path),
        });
    }

    /// Neue Tasten ins Makro übernehmen und die Aufnahme bei Bedarf beenden.
    fn poll_sequence(&mut self, ctx: &egui::Context, changed: &mut bool) {
        let Some(seq) = &mut self.sequence else { return };
        // Ohne Fokus weiterzulesen hieße, fremde Eingaben (Passwörter) mitzuschneiden.
        let mut stop = None;
        if !ctx.input(|i| i.focused) {
            stop = Some("Aufnahme beendet: Fenster hat den Fokus verloren.".to_string());
        } else if self.view != View::Macros || self.selected.as_ref() != Some(&seq.macro_name) {
            stop = Some("Aufnahme beendet.".to_string());
        } else if seq.started.elapsed() > SEQUENCE_MAX || seq.strokes.len() > SEQUENCE_MAX_STROKES {
            stop = Some("Aufnahme beendet: Obergrenze erreicht.".to_string());
        }
        let before = seq.strokes.len();
        while stop.is_none() {
            match seq.rx.try_recv() {
                Ok(Ok(stroke)) => {
                    // Linksklicks auf die Bedienelemente und außerhalb des Fensters zählen nicht.
                    let ignored = stroke.is_left_press()
                        && ctx
                            .input(|i| i.pointer.latest_pos())
                            .is_none_or(|p| self.capture_controls.iter().any(|r| r.contains(p)));
                    if !ignored {
                        seq.strokes.push(stroke);
                    }
                }
                Ok(Err(e)) => stop = Some(format!("Aufnahme fehlgeschlagen: {e}")),
                Err(_) => break,
            }
        }
        if let Some(path) = &seq.quick {
            if stop.is_none() && is_complete(&seq.strokes) {
                let added = to_steps(&seq.strokes, false);
                if let Some(level) = self
                    .cfg
                    .macros
                    .get_mut(&seq.macro_name)
                    .and_then(|m| level_mut(&mut m.steps, path))
                {
                    // Der leere Platzhalter eines neuen Makros würde das Speichern verhindern.
                    level.retain(|s| s.key.as_deref() != Some(""));
                    level.extend(added);
                    self.recording = None;
                    *changed = true;
                }
                self.graph_sel = (!path.is_empty()).then(|| path.clone());
                self.close_menu = true;
                self.sequence = None;
                ctx.request_repaint();
                return;
            }
        } else if seq.strokes.len() > before {
            let recorded = to_steps(&seq.strokes, self.record_times);
            if let Some(m) = self.cfg.macros.get_mut(&seq.macro_name) {
                if !recorded.is_empty() {
                    m.steps = seq.base.iter().cloned().chain(recorded).collect();
                    *changed = true;
                }
            }
        }
        match stop {
            Some(message) => {
                self.status = message;
                self.sequence = None;
            }
            None => ctx.request_repaint_after(Duration::from_millis(50)),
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

/// Während des Erfassens wirken keine Tasten, und Klicks nur auf den Bedienelementen.
/// Loslassen geht immer durch, sonst bliebe die Maustaste in egui scheinbar gedrückt.
fn passes_during_capture(event: &egui::Event, controls: &[egui::Rect]) -> bool {
    match event {
        egui::Event::PointerButton { pos, pressed, .. } => !pressed || controls.iter().any(|r| r.contains(*pos)),
        egui::Event::Key { .. }
        | egui::Event::Text(_)
        | egui::Event::Copy
        | egui::Event::Cut
        | egui::Event::Paste(_) => false,
        _ => true,
    }
}

/// Die Schrittliste, zu der `path` (Indizes von Wiederholungen) führt.
fn level_mut<'a>(mut steps: &'a mut Vec<Step>, path: &[usize]) -> Option<&'a mut Vec<Step>> {
    for &i in path {
        steps = steps.get_mut(i)?.steps.get_or_insert_with(Vec::new);
    }
    Some(steps)
}

/// Layout laut Hyprland; ohne Antwort bleiben die Tastennamen unübersetzt.
fn german_layout() -> bool {
    std::process::Command::new("hyprctl")
        .args(["getoption", "input:kb_layout"])
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("str: de"))
}

impl eframe::App for App {
    /// Während einer Aufnahme dürfen die Tasten in der Oberfläche nichts auslösen.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if self.sequence.is_some() {
            raw_input
                .events
                .retain(|e| passes_during_capture(e, &self.capture_controls));
        }
    }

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

        self.poll_sequence(&ctx, &mut changed);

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

#[cfg(test)]
mod capture_tests {
    use super::*;

    #[test]
    fn only_controls_take_clicks_while_capturing() {
        let controls = [egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(10.0, 10.0))];
        let click = |x, pressed| egui::Event::PointerButton {
            pos: egui::pos2(x, 5.0),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        assert!(passes_during_capture(&click(5.0, true), &controls));
        assert!(!passes_during_capture(&click(50.0, true), &controls));
        assert!(passes_during_capture(&click(50.0, false), &controls));
        assert!(!passes_during_capture(&egui::Event::Text("a".into()), &controls));
    }
}
