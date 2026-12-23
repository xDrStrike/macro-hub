//! Seite "Makros": Name, Zuweisung, Modus und Schritte.
use crate::app::App;
use crate::graph_editor::*;
use crate::steps_editor::*;
use crate::theme::*;
use crate::widgets::*;
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke, Vec2};
use macro_hub_core::config::{Mode, RenameError};

impl App {
    pub(crate) fn new_macro(&mut self) {
        let name = self.cfg.add_macro();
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
            self.graph_sel = None;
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
            match self.cfg.rename_macro(&name, &wanted) {
                Ok(()) => {
                    self.selected = Some(wanted.clone());
                    self.rename_for = Some(wanted.clone());
                    name = wanted;
                    *changed = true;
                }
                Err(RenameError::Empty) => name_err = Some("Der Name darf nicht leer sein."),
                Err(RenameError::Taken) => name_err = Some("Dieser Name ist schon vergeben."),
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
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                let (fg, tip) = if mine {
                    ui.painter().rect_filled(rect, 3.0, accent);
                    hover_ring(ui, &resp);
                    (on_accent(accent), "Klick hebt die Zuweisung auf".to_string())
                } else {
                    if resp.hovered() {
                        ui.painter().rect_filled(rect, 3.0, HOVER);
                    }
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
                    if mine {
                        self.cfg.unassign(&self.device, &key);
                    } else {
                        self.cfg.assign(&self.device, &key, &name);
                    }
                    *changed = true;
                }
            }
            ui.add_space(8.0);
            let used: Vec<String> = self
                .cfg
                .usages(&name)
                .into_iter()
                .map(|(alias, btn)| {
                    if self.cfg.devices.len() > 1 {
                        format!("{alias}: {}", short_name(btn))
                    } else {
                        short_name(btn).to_string()
                    }
                })
                .collect();
            let hint = if used.is_empty() {
                "Keiner Taste zugewiesen, nur gespeichert".to_string()
            } else {
                format!("Läuft auf {}", used.join(", "))
            };
            ui.label(RichText::new(hint).color(MUTED));
        });
        ui.add_space(14.0);
        self.sequence_bar(ui, accent);
        ui.add_space(12.0);
        if self.ui_cfg.editor == EditorKind::Graphic {
            self.graphic_editor(ui, &name, accent, captured, changed);
        } else if let Some(m) = self.cfg.macros.get_mut(&name) {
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
                    let r = ui
                        .add(egui::Label::new(text).sense(Sense::click()))
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if r.hovered() && !sel {
                        let y = r.rect.bottom() + 6.0;
                        ui.painter().line_segment(
                            [egui::pos2(r.rect.left(), y), egui::pos2(r.rect.right(), y)],
                            Stroke::new(2.0, MUTED),
                        );
                    }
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
                let hint = mode_hint(m.mode);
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
            if let Some(copy) = self.cfg.duplicate_macro(&name) {
                self.selected = Some(copy);
                self.recording = None;
                *changed = true;
            }
        }
        if delete {
            self.cfg.delete_macro(&name);
            self.selected = self.cfg.macros.keys().next().cloned();
            self.recording = None;
            *changed = true;
        }
    }

    /// Knopf zum Aufnehmen einer ganzen Tastenfolge, für beide Ansichten.
    fn sequence_bar(&mut self, ui: &mut egui::Ui, accent: Color32) {
        ui.horizontal(|ui| {
            let running = self.sequence.as_ref().is_some_and(|s| s.quick.is_none());
            let label = if running { "■ STOPP" } else { "● FOLGE AUFNEHMEN" };
            let color = if running { WARN } else { accent };
            let button = egui::Button::new(RichText::new(label).monospace().size(12.0).color(color))
                .stroke(Stroke::new(1.0, if running { WARN } else { accent_line(accent) }));
            let response = ui.add(button);
            if running {
                self.capture_controls = vec![response.rect];
            }
            if response.clicked() {
                if running {
                    self.sequence = None;
                    self.status = "Aufnahme beendet.".into();
                } else {
                    self.start_sequence(ui.ctx());
                }
            }
            ui.add_enabled(
                !running,
                egui::Checkbox::new(&mut self.record_times, "Zeiten mit aufnehmen"),
            );
            if running {
                ui.label(RichText::new("Tasten und Maustasten werden hinten angehängt.").color(WARN));
            }
        });
    }

    /// Makro-Typ als Symbole, Kacheln der Schritte, unten Zurücksetzen und Speichern.
    fn graphic_editor(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        accent: Color32,
        captured: &mut Option<String>,
        changed: &mut bool,
    ) {
        let show = self.ui_cfg.show_press_release;
        let mut toggle_show = show;
        let original = self.saved.macros.get(name).cloned();
        let (mut reset, mut save) = (false, false);
        let Some(m) = self.cfg.macros.get_mut(name) else {
            return;
        };
        ui.horizontal(|ui| {
            label_caps(ui, "Makro-Typ");
            for mode in [Mode::Once, Mode::WhileHeld, Mode::Toggle] {
                if mode_tile(ui, mode, m.mode == mode, accent).clicked() && m.mode != mode {
                    m.mode = mode;
                    *changed = true;
                }
            }
            ui.add_space(8.0);
            ui.label(RichText::new(mode_hint(m.mode)).color(MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.checkbox(&mut toggle_show, "Drücken/Loslassen anzeigen");
            });
        });
        ui.add_space(10.0);
        hairline(ui, LINE);
        ui.add_space(14.0);
        let height = (ui.available_height() - 52.0).max(120.0);
        let locked = self.sequence.as_ref().is_some_and(|s| s.quick.is_none());
        let close_menu = std::mem::take(&mut self.close_menu);
        let mut menu = None;
        egui::ScrollArea::vertical()
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut graph = Graph {
                    selection: &mut self.graph_sel,
                    recording: &mut self.recording,
                    captured,
                    changed,
                    accent,
                    show_press_release: show,
                    german: self.german_layout,
                    locked,
                    menu: &mut menu,
                    close_menu,
                };
                graph.level(ui, &mut m.steps, &mut Vec::new());
            });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let reset_button = egui::Button::new(RichText::new("Zurücksetzen").color(MUTED));
            reset = ui
                .add_enabled(original.is_some() && self.dirty, reset_button)
                .on_hover_text("Stellt Typ und Schritte des zuletzt gespeicherten Stands wieder her")
                .clicked();
            save = primary_button(ui, "Speichern", accent).clicked() && (self.dirty || *changed);
        });
        if reset {
            if let Some(original) = original {
                *m = original;
                self.graph_sel = None;
                self.recording = None;
                self.sequence = None;
                *changed = true;
            }
        }
        self.follow_plus_menu(ui.ctx(), menu);
        if toggle_show != show {
            self.ui_cfg.show_press_release = toggle_show;
            if let Err(e) = self.ui_cfg.save() {
                self.status = format!("Ansicht nicht gespeichert: {e}");
            }
        }
        if save {
            self.save();
            // Sonst setzt der Rest des Frames wieder "Ungespeichert".
            *changed = false;
        }
    }
}

fn mode_hint(mode: Mode) -> &'static str {
    match mode {
        Mode::Once => "Ein Durchlauf pro Tastendruck",
        Mode::WhileHeld => "Schleife, solange die Taste gedrückt ist",
        Mode::Toggle => "Erster Druck startet, zweiter stoppt",
    }
}
