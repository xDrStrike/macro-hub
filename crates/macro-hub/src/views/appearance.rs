//! Seite "Darstellung".
use crate::app::App;
use crate::theme::{self, *};
use crate::widgets::*;
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke, Vec2};

impl App {
    pub(crate) fn appearance_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, accent: Color32) {
        label_caps(ui, "Einstellungen");
        ui.add_space(4.0);
        ui.label(RichText::new("Darstellung").font(semibold(28.0)));
        ui.add_space(22.0);
        ui.label(RichText::new("Akzentfarbe").font(semibold(16.0)));
        ui.label(RichText::new("Gilt für die gewählte Taste, aktive Reiter, Buttons und Aktions-Links.").color(MUTED));
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for (name, hex) in PRESETS {
                let c = parse_hex(hex).unwrap();
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.painter().rect_filled(rect, 3.0, c);
                ui.painter()
                    .rect_stroke(rect, 3.0, Stroke::new(1.0, FIELD_LINE), egui::StrokeKind::Inside);
                if self.ui_cfg.accent.eq_ignore_ascii_case(hex) {
                    ui.painter()
                        .rect_stroke(rect.expand(3.0), 3.0, Stroke::new(2.0, TEXT), egui::StrokeKind::Outside);
                }
                hover_ring(ui, &resp);
                if resp.on_hover_text(name).clicked() {
                    self.set_accent(ctx, hex);
                }
            }
        });
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            label_caps(ui, "Eigener Wert");
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.hex_input)
                    .font(FontId::monospace(14.0))
                    .desired_width(90.0)
                    .char_limit(7),
            );
            if r.changed() {
                let v = self.hex_input.clone();
                if parse_hex(&v).is_some() {
                    self.set_accent(ctx, &v);
                    self.hex_input = v;
                }
            }
            if ui
                .button(RichText::new("Zurücksetzen auf Cyan").monospace().size(12.0))
                .clicked()
            {
                self.set_accent(ctx, DEFAULT_ACCENT);
            }
        });
        ui.add_space(22.0);
        hairline(ui, LINE);
        ui.add_space(16.0);
        ui.label(RichText::new("Größe").font(semibold(16.0)));
        ui.label(RichText::new("Skaliert die gesamte Oberfläche.").color(MUTED));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            for (name, s) in SCALES {
                let sel = (self.ui_cfg.scale - s).abs() < 0.01;
                let text = RichText::new(name)
                    .monospace()
                    .color(if sel { on_accent(accent) } else { TEXT });
                let mut b = egui::Button::new(text);
                if sel {
                    b = b.fill(accent).stroke(Stroke::NONE);
                }
                let resp = ui.add(b);
                hover_ring(ui, &resp);
                if resp.clicked() && !sel {
                    self.ui_cfg.scale = s;
                    theme::apply(ctx, self.ui_cfg.color(), s);
                    if let Err(e) = self.ui_cfg.save() {
                        self.status = format!("Größe nicht gespeichert: {e}");
                    }
                }
            }
        });
        ui.add_space(22.0);
        hairline(ui, LINE);
        ui.add_space(16.0);
        ui.label(RichText::new("Makro-Editor").font(semibold(16.0)));
        ui.label(RichText::new("Wie die Schritte eines Makros dargestellt und bearbeitet werden.").color(MUTED));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            for (name, kind) in [("Liste", EditorKind::List), ("Grafisch", EditorKind::Graphic)] {
                let sel = self.ui_cfg.editor == kind;
                let text = RichText::new(name)
                    .monospace()
                    .color(if sel { on_accent(accent) } else { TEXT });
                let mut b = egui::Button::new(text);
                if sel {
                    b = b.fill(accent).stroke(Stroke::NONE);
                }
                let resp = ui.add(b);
                hover_ring(ui, &resp);
                if resp.clicked() && !sel {
                    self.ui_cfg.editor = kind;
                    self.recording = None;
                    self.graph_sel = None;
                    if let Err(e) = self.ui_cfg.save() {
                        self.status = format!("Ansicht nicht gespeichert: {e}");
                    }
                }
            }
        });
        ui.add_space(22.0);
        hairline(ui, LINE);
        ui.add_space(16.0);
        label_caps(ui, "Vorschau");
        ui.add_space(10.0);
        egui::Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0, LINE))
            .corner_radius(4.0)
            .inner_margin(18.0)
            .show(ui, |ui| {
                ui.set_max_width(620.0);
                ui.horizontal(|ui| {
                    let (kb, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                    ui.painter().rect_filled(kb, 3.0, accent);
                    ui.painter().text(
                        kb.center(),
                        Align2::CENTER_CENTER,
                        "G2",
                        FontId::monospace(12.0),
                        on_accent(accent),
                    );
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Autoklicker").font(semibold(15.0)));
                        ui.label(
                            RichText::new("gehalten · 3 Schritte")
                                .monospace()
                                .size(12.0)
                                .color(accent),
                        );
                    });
                });
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    primary_button(ui, "Speichern", accent);
                    ui.add(
                        egui::Button::new(RichText::new("AUFNEHMEN").monospace().size(12.0).color(accent))
                            .stroke(Stroke::new(1.0, accent_line(accent))),
                    );
                    ui.label(RichText::new("+ TASTE").monospace().size(12.0).color(accent));
                });
            });
    }
}
