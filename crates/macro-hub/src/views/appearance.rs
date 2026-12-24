//! Seite „Darstellung“.
use crate::app::App;
use crate::theme::{self, *};
use crate::widgets::*;
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke, Vec2};
use egui::containers::menu::MenuButton;
use macro_hub_core::i18n::{set_language, t, tf, Language};

/// So viele Sprachen stehen direkt als Button da.
const LANGUAGE_BUTTONS: usize = 3;

impl App {
    pub(crate) fn appearance_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, accent: Color32) {
        label_caps(ui, t("common.settings"));
        ui.add_space(4.0);
        ui.label(RichText::new(t("nav.appearance")).font(semibold(28.0)));
        ui.add_space(22.0);
        ui.label(RichText::new(t("appearance.language")).font(semibold(16.0)));
        ui.label(RichText::new(t("appearance.language_hint")).color(MUTED));
        ui.add_space(8.0);
        self.language_buttons(ui, accent);
        ui.add_space(22.0);
        hairline(ui, LINE);
        ui.add_space(16.0);
        ui.label(RichText::new(t("appearance.accent")).font(semibold(16.0)));
        ui.label(RichText::new(t("appearance.accent_hint")).color(MUTED));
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
                if resp.on_hover_text(t(name)).clicked() {
                    self.set_accent(ctx, hex);
                }
            }
        });
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            label_caps(ui, t("appearance.custom"));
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
                .button(RichText::new(t("appearance.reset_color")).monospace().size(12.0))
                .clicked()
            {
                self.set_accent(ctx, DEFAULT_ACCENT);
            }
        });
        ui.add_space(22.0);
        hairline(ui, LINE);
        ui.add_space(16.0);
        ui.label(RichText::new(t("appearance.size")).font(semibold(16.0)));
        ui.label(RichText::new(t("appearance.size_hint")).color(MUTED));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            for s in SCALES {
                let name = tf("unit.percent", &[("n", &format!("{:.0}", s * 100.0))]);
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
                        self.status = tf("status.size_not_saved", &[("error", &e)]);
                    }
                }
            }
        });
        ui.add_space(22.0);
        hairline(ui, LINE);
        ui.add_space(16.0);
        ui.label(RichText::new(t("appearance.editor")).font(semibold(16.0)));
        ui.label(RichText::new(t("appearance.editor_hint")).color(MUTED));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            for (name, kind) in [
                (t("appearance.list"), EditorKind::List),
                (t("appearance.graphic"), EditorKind::Graphic),
            ] {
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
                        self.status = tf("status.view_not_saved", &[("error", &e)]);
                    }
                }
            }
        });
        ui.add_space(22.0);
        hairline(ui, LINE);
        ui.add_space(16.0);
        label_caps(ui, t("appearance.preview"));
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
                        ui.label(RichText::new(t("appearance.preview_name")).font(semibold(15.0)));
                        ui.label(
                            RichText::new(t("appearance.preview_sub"))
                                .monospace()
                                .size(12.0)
                                .color(accent),
                        );
                    });
                });
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    primary_button(ui, t("common.save"), accent);
                    ui.add(
                        egui::Button::new(RichText::new(t("step.capture")).monospace().size(12.0).color(accent))
                            .stroke(Stroke::new(1.0, accent_line(accent))),
                    );
                    ui.label(RichText::new(t("add.key")).monospace().size(12.0).color(accent));
                });
            });
    }

    /// Die ersten Sprachen als Buttons, alle weiteren im Menü daneben.
    fn language_buttons(&mut self, ui: &mut egui::Ui, accent: Color32) {
        let current = self.ui_cfg.language;
        let button = |label: &str, sel: bool| {
            let text = RichText::new(label)
                .monospace()
                .color(if sel { on_accent(accent) } else { TEXT });
            let b = egui::Button::new(text);
            if sel {
                b.fill(accent).stroke(Stroke::NONE)
            } else {
                b
            }
        };
        let mut chosen = None;
        ui.horizontal(|ui| {
            for language in Language::all().take(LANGUAGE_BUTTONS) {
                let resp = ui.add(button(language.name(), language == current));
                hover_ring(ui, &resp);
                if resp.clicked() {
                    chosen = Some(language);
                }
            }
            let more: Vec<_> = Language::all().skip(LANGUAGE_BUTTONS).collect();
            if more.is_empty() {
                return;
            }
            // Ist eine Sprache aus dem Menü gewählt, zeigt der Button ihren Namen.
            let sel = more.contains(&current);
            let label = if sel { current.name() } else { t("appearance.more") };
            let (resp, _) = MenuButton::from_button(button(&format!("{label} ▼"), sel)).ui(ui, |ui| {
                for language in more {
                    if ui.selectable_label(language == current, language.name()).clicked() {
                        chosen = Some(language);
                    }
                }
            });
            hover_ring(ui, &resp);
        });
        let Some(language) = chosen.filter(|l| *l != current) else {
            return;
        };
        self.ui_cfg.language = language;
        set_language(language);
        self.status = match self.ui_cfg.save() {
            Ok(()) => t("status.language_changed").into(),
            Err(e) => tf("status.language_not_saved", &[("error", &e)]),
        };
    }
}
