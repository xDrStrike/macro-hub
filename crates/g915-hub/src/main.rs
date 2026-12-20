use eframe::egui;
use g915d::config::{self, Config, Macro, Mode, Step};
use g915d::keys::{parse_button, parse_combo};

const GKEYS: [&str; 5] = ["G1", "G2", "G3", "G4", "G5"];

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([860.0, 600.0])
            .with_app_id("g915-hub")
            .with_title("G915 micro hub"),
        ..Default::default()
    };
    eframe::run_native(
        "G915 micro hub",
        options,
        Box::new(|_cc| Ok(Box::new(App::new()))),
    )
}

struct App {
    cfg: Config,
    selected: usize,
    status: String,
    dirty: bool,
    /// Id der Zeile, deren Tastenkombination gerade aufgenommen wird
    recording: Option<egui::Id>,
}

impl App {
    fn new() -> Self {
        let (cfg, status) = match config::load() {
            Ok(c) => (c, format!("Geladen: {}", config::config_path().display())),
            Err(e) => (Config::default(), format!("Fehler beim Laden: {e}")),
        };
        Self { cfg, selected: 0, status, dirty: false, recording: None }
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Kind {
    Key,
    Click,
    Delay,
    Repeat,
}

fn kind_of(s: &Step) -> Kind {
    if s.click.is_some() {
        Kind::Click
    } else if s.delay_ms.is_some() {
        Kind::Delay
    } else if s.repeat.is_some() {
        Kind::Repeat
    } else {
        Kind::Key
    }
}

fn set_kind(s: &mut Step, k: Kind) {
    *s = match k {
        Kind::Key => Step { key: Some(String::new()), ..Default::default() },
        Kind::Click => Step { click: Some("left".into()), ..Default::default() },
        Kind::Delay => Step { delay_ms: Some(100), ..Default::default() },
        Kind::Repeat => Step { repeat: Some(2), steps: Some(vec![]), ..Default::default() },
    };
}

/// Aus den Eingabe-Events dieses Frames eine Tastenkombination bauen ("ctrl+shift+t").
fn captured_combo(ctx: &egui::Context) -> Option<String> {
    ctx.input(|i| {
        for ev in &i.events {
            if let egui::Event::Key { key, pressed: true, modifiers, repeat: false, .. } = ev {
                let mut parts: Vec<String> = vec![];
                if modifiers.ctrl {
                    parts.push("ctrl".into());
                }
                if modifiers.shift {
                    parts.push("shift".into());
                }
                if modifiers.alt {
                    parts.push("alt".into());
                }
                parts.push(key.name().to_lowercase().replace("arrow", ""));
                return Some(parts.join("+"));
            }
        }
        None
    })
}

fn steps_editor(
    ui: &mut egui::Ui,
    steps: &mut Vec<Step>,
    recording: &mut Option<egui::Id>,
    captured: &mut Option<String>,
    changed: &mut bool,
) {
    let mut remove: Option<usize> = None;
    let mut swap: Option<(usize, usize)> = None;
    let len = steps.len();
    for (i, step) in steps.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            let row_id = ui.scope_id();
            ui.horizontal(|ui| {
                let mut kind = kind_of(step);
                let before = kind;
                egui::ComboBox::from_id_salt("kind")
                    .width(110.0)
                    .selected_text(match kind {
                        Kind::Key => "Taste",
                        Kind::Click => "Mausklick",
                        Kind::Delay => "Pause",
                        Kind::Repeat => "Wiederholen",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut kind, Kind::Key, "Taste");
                        ui.selectable_value(&mut kind, Kind::Click, "Mausklick");
                        ui.selectable_value(&mut kind, Kind::Delay, "Pause");
                        ui.selectable_value(&mut kind, Kind::Repeat, "Wiederholen");
                    });
                if kind != before {
                    set_kind(step, kind);
                    *changed = true;
                }
                match kind {
                    Kind::Key => {
                        let key = step.key.get_or_insert_with(String::new);
                        if *recording == Some(row_id) {
                            if let Some(c) = captured.take() {
                                *key = c;
                                *recording = None;
                                *changed = true;
                            }
                        }
                        let rec = *recording == Some(row_id);
                        *changed |= ui
                            .add(egui::TextEdit::singleline(key).desired_width(180.0).hint_text("z. B. ctrl+shift+t"))
                            .changed();
                        if ui.selectable_label(rec, if rec { "● drücke Taste…" } else { "Aufnehmen" }).clicked() {
                            *recording = if rec { None } else { Some(row_id) };
                        }
                        if let Err(e) = parse_combo(key) {
                            ui.colored_label(egui::Color32::LIGHT_RED, e);
                        }
                    }
                    Kind::Click => {
                        let b = step.click.get_or_insert_with(|| "left".into());
                        egui::ComboBox::from_id_salt("btn").selected_text(b.clone()).show_ui(ui, |ui| {
                            for name in ["left", "right", "middle", "side", "extra"] {
                                *changed |= ui.selectable_value(b, name.to_string(), name).changed();
                            }
                        });
                        let _ = parse_button(b);
                        let mut n = step.count.unwrap_or(1);
                        ui.label("Anzahl");
                        if ui.add(egui::DragValue::new(&mut n).range(1..=1000)).changed() {
                            step.count = Some(n);
                            *changed = true;
                        }
                    }
                    Kind::Delay => {
                        let ms = step.delay_ms.get_or_insert(100);
                        *changed |= ui.add(egui::DragValue::new(ms).range(0..=600_000).suffix(" ms")).changed();
                    }
                    Kind::Repeat => {
                        let n = step.repeat.get_or_insert(2);
                        ui.label("×");
                        *changed |= ui.add(egui::DragValue::new(n).range(1..=100_000)).changed();
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("✕").clicked() {
                        remove = Some(i);
                    }
                    if ui.add_enabled(i + 1 < len, egui::Button::new("▼")).clicked() {
                        swap = Some((i, i + 1));
                    }
                    if ui.add_enabled(i > 0, egui::Button::new("▲")).clicked() {
                        swap = Some((i, i - 1));
                    }
                });
            });
            if kind_of(step) == Kind::Repeat {
                ui.indent("inner", |ui| {
                    let inner = step.steps.get_or_insert_with(Vec::new);
                    steps_editor(ui, inner, recording, captured, changed);
                });
            }
        });
        ui.add_space(2.0);
    }
    if let Some(i) = remove {
        steps.remove(i);
        *changed = true;
    }
    if let Some((a, b)) = swap {
        steps.swap(a, b);
        *changed = true;
    }
    ui.horizontal(|ui| {
        if ui.button("＋ Schritt").clicked() {
            steps.push(Step { key: Some(String::new()), ..Default::default() });
            *changed = true;
        }
    });
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let mut captured = if self.recording.is_some() { captured_combo(&ctx) } else { None };
        let mut changed = false;

        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("G915 micro hub");
                ui.separator();
                if ui.add_enabled(self.dirty, egui::Button::new("💾 Speichern")).clicked() {
                    match config::save(&self.cfg) {
                        Ok(()) => {
                            self.dirty = false;
                            self.status = "Gespeichert – ein laufender Daemon übernimmt die Änderung automatisch.".into();
                        }
                        Err(e) => self.status = format!("Nicht gespeichert: {e}"),
                    }
                }
                if ui.button("↻ Neu laden").clicked() {
                    *self = App::new();
                }
                if self.dirty {
                    ui.colored_label(egui::Color32::YELLOW, "● ungespeicherte Änderungen");
                }
            });
        });
        egui::Panel::bottom("bottom").show(ui, |ui| {
            ui.label(&self.status);
        });
        egui::Panel::left("keys").resizable(false).show(ui, |ui| {
            ui.add_space(6.0);
            for (i, name) in GKEYS.iter().enumerate() {
                let has = self.cfg.keys.contains_key(*name);
                let label = if has { format!("{name}  ●") } else { name.to_string() };
                if ui.selectable_label(self.selected == i, label).clicked() {
                    self.selected = i;
                    self.recording = None;
                }
            }
        });
        egui::CentralPanel::default().show(ui, |ui| {
            let name = GKEYS[self.selected];
            ui.heading(name);
            ui.separator();
            if !self.cfg.keys.contains_key(name) {
                ui.label("Auf dieser Taste liegt noch kein Makro.");
                if ui.button("Makro anlegen").clicked() {
                    self.cfg.keys.insert(
                        name.to_string(),
                        Macro { mode: Mode::Once, steps: vec![Step { key: Some(String::new()), ..Default::default() }] },
                    );
                    changed = true;
                }
                return;
            }
            let mut delete = false;
            if let Some(m) = self.cfg.keys.get_mut(name) {
                ui.horizontal(|ui| {
                    ui.label("Modus:");
                    let before = m.mode;
                    egui::ComboBox::from_id_salt("mode")
                        .selected_text(match m.mode {
                            Mode::Once => "einmal pro Druck",
                            Mode::WhileHeld => "wiederholen, solange gehalten",
                            Mode::Toggle => "Umschalter (an/aus)",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut m.mode, Mode::Once, "einmal pro Druck");
                            ui.selectable_value(&mut m.mode, Mode::WhileHeld, "wiederholen, solange gehalten");
                            ui.selectable_value(&mut m.mode, Mode::Toggle, "Umschalter (an/aus)");
                        });
                    changed |= m.mode != before;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Makro löschen").clicked() {
                            delete = true;
                        }
                    });
                });
                ui.add_space(8.0);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    steps_editor(ui, &mut m.steps, &mut self.recording, &mut captured, &mut changed);
                });
            }
            if delete {
                self.cfg.keys.remove(name);
                self.recording = None;
                changed = true;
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
