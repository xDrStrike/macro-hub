//! Seite "Makros": Name, Zuweisung, Modus und Schritte.
use crate::app::App;
use crate::steps_editor::*;
use crate::theme::*;
use crate::widgets::*;
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke, Vec2};
use macro_hub_core::config::{self, Macro, Mode, Step};

impl App {
    pub(crate) fn new_macro(&mut self) {
        let name = config::unique_name(&self.cfg.macros, "Neues Makro");
        self.cfg.macros.insert(
            name.clone(),
            Macro {
                mode: Mode::Once,
                steps: vec![Step {
                    key: Some(String::new()),
                    ..Default::default()
                }],
            },
        );
        self.selected = Some(name);
        self.recording = None;
    }

    pub(crate) fn macros_view(
        &mut self,
        ui: &mut egui::Ui,
        accent: Color32,
        captured: &mut Option<String>,
        changed: &mut bool,
    ) {
        let Some(mut name) = self.selected.clone().filter(|n| self.cfg.macros.contains_key(n)) else {
            label_caps(ui, "Makros");
            ui.add_space(4.0);
            ui.label(RichText::new("Kein Makro gewählt").font(semibold(28.0)));
            ui.add_space(12.0);
            ui.label(
                RichText::new(
                    "Wähle links ein Makro oder lege ein neues an. Makros müssen keiner Taste zugewiesen sein.",
                )
                .color(MUTED),
            );
            ui.add_space(10.0);
            if primary_button(ui, "+ Neues Makro", accent).clicked() {
                self.new_macro();
                *changed = true;
            }
            return;
        };
        if self.rename_for.as_deref() != Some(name.as_str()) {
            self.rename_buf = name.clone();
            self.rename_for = Some(name.clone());
        }
        label_caps(ui, "Makro");
        ui.add_space(4.0);
        let (mut delete, mut duplicate) = (false, false);
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.rename_buf)
                    .font(semibold(28.0))
                    .desired_width(420.0)
                    .hint_text("Name des Makros"),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(egui::Button::new(RichText::new("Löschen").color(MUTED)))
                    .clicked()
                {
                    delete = true;
                }
                if ui
                    .add(egui::Button::new(RichText::new("Duplizieren").color(MUTED)))
                    .clicked()
                {
                    duplicate = true;
                }
            });
        });
        // Umbenennen: sofort übernehmen, sobald der Name gültig und frei ist
        let wanted = self.rename_buf.trim().to_string();
        let mut name_err: Option<&str> = None;
        if wanted != name {
            if wanted.is_empty() {
                name_err = Some("Der Name darf nicht leer sein.");
            } else if self.cfg.macros.contains_key(&wanted) {
                name_err = Some("Dieser Name ist schon vergeben.");
            } else {
                if let Some(m) = self.cfg.macros.remove(&name) {
                    self.cfg.macros.insert(wanted.clone(), m);
                }
                for b in self.cfg.bindings.values_mut() {
                    for v in b.values_mut() {
                        if *v == name {
                            *v = wanted.clone();
                        }
                    }
                }
                self.selected = Some(wanted.clone());
                self.rename_for = Some(wanted.clone());
                name = wanted;
                *changed = true;
            }
        }
        if let Some(e) = name_err {
            ui.label(RichText::new(e).color(WARN));
        }
        // Zuweisung an G-Tasten
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            label_caps(ui, "Zuweisung");
            ui.add_space(8.0);
            for key in self.device_buttons() {
                let owner = self.owner(&key);
                let mine = owner.as_deref() == Some(name.as_str());
                let label = short_name(&key).to_string();
                let w = (label.chars().count() as f32 * 9.0 + 20.0).max(46.0);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
                let (fg, tip) = if mine {
                    ui.painter().rect_filled(rect, 3.0, accent);
                    (on_accent(accent), "Klick hebt die Zuweisung auf".to_string())
                } else {
                    ui.painter().rect_stroke(
                        rect,
                        3.0,
                        Stroke::new(1.0, if resp.hovered() { MUTED } else { FIELD_LINE }),
                        egui::StrokeKind::Inside,
                    );
                    match &owner {
                        Some(o) => (MUTED, format!("Belegt mit „{o}“ – Klick übernimmt die Taste")),
                        None => (TEXT, "Frei – Klick weist diese Taste zu".to_string()),
                    }
                };
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    &label,
                    FontId::monospace(13.0),
                    fg,
                );
                if resp.on_hover_text(tip).clicked() {
                    let dev = self.device.clone();
                    if mine {
                        if let Some(b) = self.cfg.bindings.get_mut(&dev) {
                            b.remove(&key);
                        }
                        self.cfg.bindings.retain(|_, b| !b.is_empty());
                    } else {
                        self.cfg
                            .bindings
                            .entry(dev)
                            .or_default()
                            .insert(key.clone(), name.clone());
                    }
                    *changed = true;
                }
            }
            ui.add_space(8.0);
            let mut used: Vec<String> = Vec::new();
            for (alias, b) in &self.cfg.bindings {
                for (btn, n) in b {
                    if n == &name {
                        used.push(if self.cfg.devices.len() > 1 {
                            format!("{alias}: {}", short_name(btn))
                        } else {
                            short_name(btn).to_string()
                        });
                    }
                }
            }
            let hint = if used.is_empty() {
                "Keiner Taste zugewiesen, nur gespeichert".to_string()
            } else {
                format!("Läuft auf {}", used.join(", "))
            };
            ui.label(RichText::new(hint).color(MUTED));
        });
        ui.add_space(14.0);
        if let Some(m) = self.cfg.macros.get_mut(&name) {
            // Modus als Reiter mit Unterstrich
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 28.0;
                for (mode, label) in [
                    (Mode::Once, "EINMAL"),
                    (Mode::WhileHeld, "GEHALTEN"),
                    (Mode::Toggle, "UMSCHALTER"),
                ] {
                    let sel = m.mode == mode;
                    let text = RichText::new(label)
                        .monospace()
                        .size(13.0)
                        .color(if sel { TEXT } else { MUTED });
                    let text = if sel { text.strong() } else { text };
                    let r = ui.add(egui::Label::new(text).sense(Sense::click()));
                    if sel {
                        let y = r.rect.bottom() + 6.0;
                        ui.painter().line_segment(
                            [egui::pos2(r.rect.left(), y), egui::pos2(r.rect.right(), y)],
                            Stroke::new(2.0, accent),
                        );
                    }
                    if r.clicked() && !sel {
                        m.mode = mode;
                        *changed = true;
                    }
                }
                ui.add_space(8.0);
                let hint = match m.mode {
                    Mode::Once => "Ein Durchlauf pro Tastendruck",
                    Mode::WhileHeld => "Schleife, solange die Taste gedrückt ist",
                    Mode::Toggle => "Erster Druck startet, zweiter stoppt",
                };
                ui.label(RichText::new(hint).color(MUTED));
            });
            ui.add_space(10.0);
            hairline(ui, LINE);
            ui.add_space(14.0);
            egui::ScrollArea::vertical().show(ui, |ui| {
                steps_editor(ui, &mut m.steps, &mut self.recording, captured, changed, accent);
            });
        }
        if duplicate {
            if let Some(m) = self.cfg.macros.get(&name).cloned() {
                let copy = config::unique_name(&self.cfg.macros, &format!("{name} Kopie"));
                self.cfg.macros.insert(copy.clone(), m);
                self.selected = Some(copy);
                self.recording = None;
                *changed = true;
            }
        }
        if delete {
            self.cfg.macros.remove(&name);
            for b in self.cfg.bindings.values_mut() {
                b.retain(|_, v| *v != name);
            }
            self.cfg.bindings.retain(|_, b| !b.is_empty());
            self.selected = self.cfg.macros.keys().next().cloned();
            self.recording = None;
            *changed = true;
        }
    }
}
