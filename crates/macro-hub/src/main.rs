mod daemon;
mod device;
mod theme;

use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke, Vec2};
use macro_hubd::config::{self, Config, Macro, Mode, Step};
use macro_hubd::keys::parse_combo;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::Receiver,
    Arc,
};
use theme::*;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1120.0, 720.0])
            .with_app_id("macro-hub")
            .with_title("Macro Hub"),
        ..Default::default()
    };
    eframe::run_native(
        "Macro Hub",
        options,
        Box::new(|cc| {
            let app = App::new();
            theme::install_fonts(&cc.egui_ctx);
            theme::apply(&cc.egui_ctx, app.ui_cfg.color(), app.ui_cfg.scale);
            Ok(Box::new(app))
        }),
    )
}

#[derive(PartialEq, Clone, Copy)]
enum View {
    Macros,
    Appearance,
    Devices,
    Device,
    Daemon,
    About,
}

struct Learn {
    alias: String,
    rx: Receiver<Result<Option<String>, String>>,
    cancel: Arc<AtomicBool>,
}

impl Drop for Learn {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

struct App {
    cfg: Config,
    ui_cfg: UiConfig,
    view: View,
    selected: Option<String>,
    /// Kurzname des Geräts, dessen Tasten gerade angezeigt werden
    device: String,
    dev_edit: std::collections::HashMap<String, String>,
    new_alias: String,
    new_match: String,
    input_names: Vec<String>,
    /// laufende Tastenerkennung
    learn: Option<Learn>,
    rename_buf: String,
    rename_for: Option<String>,
    status: String,
    dirty: bool,
    /// Id der Zeile, deren Tastenkombination gerade aufgenommen wird
    recording: Option<egui::Id>,
    hex_input: String,
    dev_rx: Option<Receiver<Result<device::DeviceInfo, String>>>,
    dev: Option<Result<device::DeviceInfo, String>>,
    daemon_rx: Option<Receiver<daemon::Status>>,
    daemon: Option<daemon::Status>,
}

impl App {
    fn new() -> Self {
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
            .and_then(|k| cfg.bindings.get("g915").and_then(|b| b.get(&format!("G{k}"))).cloned())
            .or_else(|| cfg.macros.keys().next().cloned());
        let device = if cfg.devices.contains_key("g915") {
            "g915".to_string()
        } else {
            cfg.devices.keys().next().cloned().unwrap_or_default()
        };
        let mut app = Self {
            cfg,
            hex_input: ui_cfg.accent.clone(),
            ui_cfg,
            view,
            selected,
            device,
            dev_edit: Default::default(),
            new_alias: String::new(),
            new_match: String::new(),
            input_names: macro_hubd::runner::list_input_names(),
            learn: None,
            rename_buf: String::new(),
            rename_for: None,
            status,
            dirty: false,
            recording: None,
            dev_rx: None,
            dev: None,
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

    fn device_buttons(&self) -> Vec<String> {
        self.cfg
            .devices
            .get(&self.device)
            .map(|d| d.button_names())
            .unwrap_or_default()
    }

    fn owner(&self, button: &str) -> Option<String> {
        self.cfg.bindings.get(&self.device).and_then(|b| b.get(button)).cloned()
    }

    fn device_title(&self, alias: &str) -> String {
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

    fn accent(&self) -> Color32 {
        self.ui_cfg.color()
    }

    fn set_accent(&mut self, ctx: &egui::Context, hex: &str) {
        if parse_hex(hex).is_some() {
            self.ui_cfg.accent = hex.to_lowercase();
            self.hex_input = self.ui_cfg.accent.clone();
            theme::apply(ctx, self.ui_cfg.color(), self.ui_cfg.scale);
            if let Err(e) = self.ui_cfg.save() {
                self.status = format!("Farbe nicht gespeichert: {e}");
            }
        }
    }

    fn refresh_device(&mut self) {
        self.dev = None;
        let needle = self
            .cfg
            .devices
            .values()
            .find(|d| d.backend == config::Backend::Hidpp)
            .map(|d| d.match_name.clone())
            .unwrap_or_else(|| "G915".into());
        self.dev_rx = Some(device::spawn(needle));
    }
}

fn label_caps(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).monospace().size(12.0).color(MUTED));
}

fn hairline(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, color);
}

fn primary_button(ui: &mut egui::Ui, text: &str, accent: Color32) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).font(semibold(14.5)).color(on_accent(accent)))
            .fill(accent)
            .stroke(Stroke::NONE)
            .min_size(Vec2::new(0.0, 28.0)),
    )
}

/// Zeile in der G-Tasten-Liste.
fn key_row(ui: &mut egui::Ui, key: &str, title: &str, sub: &str, selected: bool, accent: Color32, height: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, 0.0, RAISED);
    } else if resp.hovered() {
        p.rect_filled(rect, 0.0, SURFACE);
    }
    p.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, LINE_SOFT));
    let kb = egui::Rect::from_center_size(rect.left_center() + Vec2::new(20.0 + 15.0, 0.0), Vec2::splat(34.0));
    let empty = sub.is_empty();
    if selected {
        p.rect_filled(kb, 3.0, accent);
    } else {
        p.rect_stroke(kb, 3.0, Stroke::new(1.0, FIELD_LINE), egui::StrokeKind::Inside);
    }
    let kc = if selected {
        on_accent(accent)
    } else if empty {
        MUTED
    } else {
        TEXT
    };
    p.text(kb.center(), Align2::CENTER_CENTER, key, FontId::monospace(13.0), kc);
    let x = kb.right() + 12.0;
    if empty {
        p.text(
            egui::pos2(x, rect.center().y),
            Align2::LEFT_CENTER,
            "unbelegt",
            FontId::proportional(15.5),
            MUTED,
        );
    } else {
        p.text(
            egui::pos2(x, rect.center().y - 10.0),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(15.5),
            TEXT,
        );
        let subc = if selected { accent } else { MUTED };
        p.text(
            egui::pos2(x, rect.center().y + 11.0),
            Align2::LEFT_CENTER,
            sub,
            FontId::monospace(13.0),
            subc,
        );
    }
    resp.clicked()
}

/// "KEY_F13" -> "F13", "BTN_SIDE" -> "SIDE", "G1" bleibt "G1".
fn short_name(b: &str) -> &str {
    b.strip_prefix("KEY_").or_else(|| b.strip_prefix("BTN_")).unwrap_or(b)
}

fn steps_label(n: usize) -> String {
    if n == 1 {
        "1 Schritt".into()
    } else {
        format!("{n} Schritte")
    }
}

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Once => "einmal",
        Mode::WhileHeld => "gehalten",
        Mode::Toggle => "umschalter",
    }
}

/// Zeile in der Makro-Bibliothek; rechts stehen die zugewiesenen G-Tasten.
fn library_row(ui: &mut egui::Ui, title: &str, sub: &str, keys: &str, selected: bool, accent: Color32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::click());
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, 0.0, RAISED);
    } else if resp.hovered() {
        p.rect_filled(rect, 0.0, SURFACE);
    }
    p.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, LINE_SOFT));
    let right = if keys.is_empty() {
        rect.right() - 20.0
    } else {
        rect.right() - 36.0 - keys.chars().count() as f32 * 8.0
    };
    let clip = egui::Rect::from_min_max(rect.min, egui::pos2(right, rect.max.y));
    let p = ui.painter().with_clip_rect(clip);
    p.text(
        egui::pos2(rect.left() + 20.0, rect.center().y - 10.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(15.5),
        TEXT,
    );
    p.text(
        egui::pos2(rect.left() + 20.0, rect.center().y + 11.0),
        Align2::LEFT_CENTER,
        sub,
        FontId::monospace(13.0),
        if selected { accent } else { MUTED },
    );
    if !keys.is_empty() {
        ui.painter().text(
            egui::pos2(rect.right() - 20.0, rect.center().y),
            Align2::RIGHT_CENTER,
            keys,
            FontId::monospace(13.0),
            accent,
        );
    }
    resp.clicked()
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
        Kind::Key => Step {
            key: Some(String::new()),
            ..Default::default()
        },
        Kind::Click => Step {
            click: Some("left".into()),
            ..Default::default()
        },
        Kind::Delay => Step {
            delay_ms: Some(100),
            ..Default::default()
        },
        Kind::Repeat => Step {
            repeat: Some(2),
            steps: Some(vec![]),
            ..Default::default()
        },
    };
}

/// Aus den Eingabe-Events dieses Frames eine Tastenkombination bauen ("ctrl+shift+t").
fn captured_combo(ctx: &egui::Context) -> Option<String> {
    ctx.input(|i| {
        for ev in &i.events {
            if let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                repeat: false,
                ..
            } = ev
            {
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

fn small_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(text).monospace().color(MUTED)).min_size(Vec2::splat(26.0)))
}

fn steps_editor(
    ui: &mut egui::Ui,
    steps: &mut Vec<Step>,
    recording: &mut Option<egui::Id>,
    captured: &mut Option<String>,
    changed: &mut bool,
    accent: Color32,
) {
    let mut remove: Option<usize> = None;
    let mut swap: Option<(usize, usize)> = None;
    let len = steps.len();
    for (i, step) in steps.iter_mut().enumerate() {
        hairline(ui, LINE_SOFT);
        ui.push_id(i, |ui| {
            let row_id = ui.scope_id();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{:02}", i + 1)).monospace().color(MUTED));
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
                            .add(
                                egui::TextEdit::singleline(key)
                                    .font(FontId::monospace(13.0))
                                    .desired_width(180.0)
                                    .hint_text("z. B. ctrl+shift+t"),
                            )
                            .changed();
                        let label = if rec { "● DRÜCKE TASTE…" } else { "AUFNEHMEN" };
                        let btn = egui::Button::new(RichText::new(label).monospace().size(12.0).color(accent))
                            .stroke(Stroke::new(1.0, accent_line(accent)));
                        if ui.add(btn).clicked() {
                            *recording = if rec { None } else { Some(row_id) };
                        }
                        if let Err(e) = parse_combo(key) {
                            ui.colored_label(Color32::LIGHT_RED, e);
                        }
                    }
                    Kind::Click => {
                        let b = step.click.get_or_insert_with(|| "left".into());
                        egui::ComboBox::from_id_salt("btn")
                            .selected_text(b.clone())
                            .show_ui(ui, |ui| {
                                for name in ["left", "right", "middle", "side", "extra"] {
                                    *changed |= ui.selectable_value(b, name.to_string(), name).changed();
                                }
                            });
                        let mut n = step.count.unwrap_or(1);
                        ui.label(RichText::new("×").monospace().color(MUTED));
                        if ui.add(egui::DragValue::new(&mut n).range(1..=1000)).changed() {
                            step.count = Some(n);
                            *changed = true;
                        }
                    }
                    Kind::Delay => {
                        let ms = step.delay_ms.get_or_insert(100);
                        *changed |= ui
                            .add(egui::DragValue::new(ms).range(0..=600_000).suffix(" ms"))
                            .changed();
                    }
                    Kind::Repeat => {
                        let n = step.repeat.get_or_insert(2);
                        ui.label(RichText::new("×").monospace().color(MUTED));
                        *changed |= ui.add(egui::DragValue::new(n).range(1..=100_000)).changed();
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if small_button(ui, "×").clicked() {
                        remove = Some(i);
                    }
                    if ui
                        .add_enabled(
                            i + 1 < len,
                            egui::Button::new(RichText::new("↓").monospace().color(MUTED)).min_size(Vec2::splat(26.0)),
                        )
                        .clicked()
                    {
                        swap = Some((i, i + 1));
                    }
                    if ui
                        .add_enabled(
                            i > 0,
                            egui::Button::new(RichText::new("↑").monospace().color(MUTED)).min_size(Vec2::splat(26.0)),
                        )
                        .clicked()
                    {
                        swap = Some((i, i - 1));
                    }
                });
            });
            if kind_of(step) == Kind::Repeat {
                ui.add_space(4.0);
                egui::Frame::new()
                    .stroke(Stroke::new(1.0, FIELD_LINE))
                    .fill(SURFACE)
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .outer_margin(egui::Margin {
                        left: 28,
                        ..Default::default()
                    })
                    .show(ui, |ui| {
                        let inner = step.steps.get_or_insert_with(Vec::new);
                        steps_editor(ui, inner, recording, captured, changed, accent);
                    });
            }
            ui.add_space(6.0);
        });
    }
    if let Some(i) = remove {
        steps.remove(i);
        *changed = true;
    }
    if let Some((a, b)) = swap {
        steps.swap(a, b);
        *changed = true;
    }
    hairline(ui, LINE_SOFT);
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 18.0;
        for (label, kind) in [
            ("+ TASTE", Kind::Key),
            ("+ PAUSE", Kind::Delay),
            ("+ WIEDERHOLEN", Kind::Repeat),
            ("+ MAUSKLICK", Kind::Click),
        ] {
            let b = egui::Button::new(RichText::new(label).monospace().size(12.0).color(accent))
                .stroke(Stroke::NONE)
                .fill(Color32::TRANSPARENT);
            if ui.add(b).clicked() {
                let mut step = Step::default();
                set_kind(&mut step, kind);
                steps.push(step);
                *changed = true;
            }
        }
    });
}

fn kv(ui: &mut egui::Ui, key: &str, add: impl FnOnce(&mut egui::Ui)) {
    hairline(ui, LINE_SOFT);
    ui.horizontal(|ui| {
        ui.add_space(0.0);
        ui.allocate_ui_with_layout(
            Vec2::new(150.0, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_size(Vec2::new(150.0, 24.0));
                ui.label(RichText::new(key).color(MUTED));
            },
        );
        add(ui);
    });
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
                            if let Some(d) = self.cfg.devices.get_mut(&alias) {
                                if !d.buttons.contains(&key) {
                                    d.buttons.push(key.clone());
                                }
                                self.dev_edit.insert(alias, d.buttons.join(", "));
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
                self.dev = Some(r);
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

        egui::Panel::top("top")
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(20, 10)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("MACRO HUB").font(mono_medium(14.0)));
                    if self.view != View::Macros {
                        ui.add_space(14.0);
                        label_caps(ui, "Einstellungen");
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.view == View::Macros {
                            if primary_button(ui, "Speichern", accent).clicked() && self.dirty {
                                match config::save(&self.cfg) {
                                    Ok(()) => {
                                        self.dirty = false;
                                        self.status =
                                            "Gespeichert – ein laufender Daemon übernimmt die Änderung automatisch."
                                                .into();
                                    }
                                    Err(e) => self.status = format!("Nicht gespeichert: {e}"),
                                }
                            }
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("Neu laden").color(MUTED))
                                        .stroke(Stroke::NONE)
                                        .fill(Color32::TRANSPARENT),
                                )
                                .clicked()
                            {
                                let (view, ui_cfg) = (self.view, self.ui_cfg.clone());
                                *self = App::new();
                                self.view = view;
                                self.ui_cfg = ui_cfg;
                            }
                            if self.dirty {
                                label_caps(ui, "Ungespeichert");
                            }
                            if ui
                                .add(egui::Button::new(RichText::new("Einstellungen").color(MUTED)))
                                .clicked()
                            {
                                self.view = View::Appearance;
                                self.recording = None;
                            }
                        } else if ui
                            .add(
                                egui::Button::new(RichText::new("← Zurück zu den Makros").color(MUTED))
                                    .stroke(Stroke::NONE)
                                    .fill(Color32::TRANSPARENT),
                            )
                            .clicked()
                        {
                            self.view = View::Macros;
                        }
                    });
                });
            });
        egui::Panel::bottom("bottom")
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::symmetric(20, 6)))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(self.status.to_uppercase())
                        .monospace()
                        .size(12.0)
                        .color(MUTED),
                );
            });

        egui::Panel::left("side")
            .frame(egui::Frame::new().fill(BG))
            .resizable(false)
            .exact_size(270.0)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                if self.view == View::Macros {
                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        if self.cfg.devices.len() > 1 {
                            let titles: Vec<(String, String)> = self
                                .cfg
                                .devices
                                .keys()
                                .map(|a| (a.clone(), self.device_title(a)))
                                .collect();
                            let cur = self.device_title(&self.device);
                            egui::ComboBox::from_id_salt("device")
                                .width(200.0)
                                .selected_text(cur)
                                .show_ui(ui, |ui| {
                                    for (alias, title) in titles {
                                        if ui.selectable_label(self.device == alias, title).clicked() {
                                            self.device = alias;
                                        }
                                    }
                                });
                        } else {
                            label_caps(ui, &self.device_title(&self.device));
                        }
                    });
                    ui.add_space(10.0);
                    hairline(ui, LINE_SOFT);
                    let evdev = self
                        .cfg
                        .devices
                        .get(&self.device)
                        .map(|d| d.backend == config::Backend::Evdev)
                        .unwrap_or(false);
                    for key in self.device_buttons() {
                        let assigned = self.owner(&key);
                        let mode = assigned
                            .as_ref()
                            .and_then(|n| self.cfg.macros.get(n))
                            .map(|m| mode_name(m.mode).to_string())
                            .unwrap_or_default();
                        let (title, sub) = match &assigned {
                            Some(n) => (
                                n.clone(),
                                if evdev {
                                    format!("{} · {mode}", short_name(&key))
                                } else {
                                    mode
                                },
                            ),
                            None => (String::new(), String::new()),
                        };
                        let sel = assigned.is_some() && assigned == self.selected;
                        let label: String = short_name(&key).chars().take(3).collect();
                        let title = if assigned.is_none() && evdev {
                            String::new()
                        } else {
                            title
                        };
                        if key_row(ui, &label, &title, &sub, sel, accent, 52.0) {
                            if let Some(n) = assigned {
                                self.selected = Some(n);
                                self.recording = None;
                            }
                        }
                    }
                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        label_caps(ui, "Makros");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_space(14.0);
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("+ NEU").monospace().size(12.0).color(accent))
                                        .stroke(Stroke::NONE)
                                        .fill(Color32::TRANSPARENT),
                                )
                                .clicked()
                            {
                                self.new_macro();
                                changed = true;
                            }
                        });
                    });
                    ui.add_space(10.0);
                    hairline(ui, LINE_SOFT);
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        if self.cfg.macros.is_empty() {
                            ui.add_space(14.0);
                            ui.horizontal(|ui| {
                                ui.add_space(20.0);
                                ui.label(RichText::new("Noch keine Makros.").color(MUTED));
                            });
                        }
                        let names: Vec<String> = self.cfg.macros.keys().cloned().collect();
                        for name in names {
                            let m = &self.cfg.macros[&name];
                            let sub = format!("{} · {}", mode_name(m.mode), steps_label(m.steps.len()));
                            let keys: Vec<String> = self
                                .device_buttons()
                                .into_iter()
                                .filter(|k| self.owner(k).as_ref() == Some(&name))
                                .map(|k| short_name(&k).to_string())
                                .collect();
                            let sel = self.selected.as_deref() == Some(name.as_str());
                            if library_row(ui, &name, &sub, &keys.join(" "), sel, accent) {
                                self.selected = Some(name.clone());
                                self.recording = None;
                            }
                        }
                    });
                } else {
                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        label_caps(ui, "Einstellungen");
                    });
                    ui.add_space(10.0);
                    hairline(ui, LINE_SOFT);
                    for (v, name) in [
                        (View::Appearance, "Darstellung"),
                        (View::Devices, "Geräte"),
                        (View::Device, "Status"),
                        (View::Daemon, "Daemon"),
                        (View::About, "Über"),
                    ] {
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::click());
                        let sel = self.view == v;
                        if sel {
                            ui.painter().rect_filled(rect, 0.0, RAISED);
                        } else if resp.hovered() {
                            ui.painter().rect_filled(rect, 0.0, SURFACE);
                        }
                        ui.painter()
                            .line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, LINE_SOFT));
                        let font = if sel {
                            FontId::proportional(14.0)
                        } else {
                            FontId::proportional(14.0)
                        };
                        ui.painter().text(
                            rect.left_center() + Vec2::new(20.0, 0.0),
                            Align2::LEFT_CENTER,
                            name,
                            font,
                            if sel { TEXT } else { MUTED },
                        );
                        if resp.clicked() {
                            self.view = v;
                            if v == View::Device && self.dev.is_none() && self.dev_rx.is_none() {
                                self.refresh_device();
                            }
                            if v == View::Devices {
                                self.input_names = macro_hubd::runner::list_input_names();
                            }
                            if v == View::Daemon && self.daemon_rx.is_none() {
                                self.daemon_rx = Some(daemon::spawn_query());
                            }
                        }
                    }
                }
            });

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

impl App {
    fn new_macro(&mut self) {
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

    fn macros_view(&mut self, ui: &mut egui::Ui, accent: Color32, captured: &mut Option<String>, changed: &mut bool) {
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

    fn appearance_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, accent: Color32) {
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
                ui.painter().rect_filled(rect, 3.0, c);
                ui.painter()
                    .rect_stroke(rect, 3.0, Stroke::new(1.0, FIELD_LINE), egui::StrokeKind::Inside);
                if self.ui_cfg.accent.eq_ignore_ascii_case(hex) {
                    ui.painter()
                        .rect_stroke(rect.expand(3.0), 3.0, Stroke::new(2.0, TEXT), egui::StrokeKind::Outside);
                }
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
                if ui.add(b).clicked() && !sel {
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

    fn devices_view(&mut self, ui: &mut egui::Ui, accent: Color32, changed: &mut bool) {
        label_caps(ui, "Einstellungen");
        ui.add_space(4.0);
        ui.label(RichText::new("Geräte").font(semibold(28.0)));
        ui.add_space(6.0);
        ui.label(RichText::new("Tastaturen und Mäuse, deren Tasten Makros auslösen können.").color(MUTED));
        ui.add_space(18.0);
        ui.set_max_width(720.0);
        let aliases: Vec<String> = self.cfg.devices.keys().cloned().collect();
        let only_one = aliases.len() <= 1;
        let mut remove: Option<String> = None;
        for alias in aliases {
            hairline(ui, LINE_SOFT);
            ui.add_space(10.0);
            let Some(d) = self.cfg.devices.get_mut(&alias) else {
                continue;
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(&alias).font(semibold(16.0)));
                let kind = if d.backend == config::Backend::Hidpp {
                    "HID++ · Logitech G-Tasten"
                } else {
                    "evdev · beliebiges Gerät"
                };
                ui.label(RichText::new(kind).monospace().size(12.0).color(MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(!only_one, egui::Button::new(RichText::new("Entfernen").color(MUTED)))
                        .clicked()
                    {
                        remove = Some(alias.clone());
                    }
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(150.0, 26.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_size(Vec2::new(150.0, 26.0));
                        ui.label(RichText::new("Name enthält").color(MUTED));
                    },
                );
                *changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut d.match_name)
                            .desired_width(300.0)
                            .font(FontId::monospace(13.0)),
                    )
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(150.0, 26.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_size(Vec2::new(150.0, 26.0));
                        ui.label(
                            RichText::new(if d.backend == config::Backend::Hidpp {
                                "G-Tasten"
                            } else {
                                "Tasten"
                            })
                            .color(MUTED),
                        );
                    },
                );
                if d.backend == config::Backend::Hidpp {
                    let mut n = d.gkeys.unwrap_or(5);
                    if ui.add(egui::DragValue::new(&mut n).range(1..=32)).changed() {
                        d.gkeys = Some(n);
                        *changed = true;
                    }
                } else {
                    let buf = self
                        .dev_edit
                        .entry(alias.clone())
                        .or_insert_with(|| d.buttons.join(", "));
                    let r = ui.add(
                        egui::TextEdit::singleline(buf)
                            .desired_width(420.0)
                            .font(FontId::monospace(13.0))
                            .hint_text("z. B. KEY_F13, BTN_SIDE"),
                    );
                    if r.changed() {
                        d.buttons = buf
                            .split(',')
                            .map(|b| b.trim().to_uppercase())
                            .filter(|b| !b.is_empty())
                            .collect();
                        *changed = true;
                    }
                }
            });
            if d.backend == config::Backend::Evdev {
                ui.horizontal(|ui| {
                    ui.add_space(150.0 + ui.spacing().item_spacing.x);
                    if self.learn.as_ref().is_some_and(|l| l.alias == alias) {
                        ui.label(RichText::new("Jetzt die Taste am Gerät drücken … (Esc bricht ab)").color(accent));
                        if ui.button("Abbrechen").clicked() {
                            self.learn = None;
                        }
                    } else if ui
                        .button(RichText::new("+ TASTE ERKENNEN").monospace().size(12.0).color(accent))
                        .clicked()
                    {
                        // Fokus abgeben, damit die gedrückte Taste nicht im Textfeld oder auf dem Knopf landet
                        if let Some(id) = ui.memory(|m| m.focused()) {
                            ui.memory_mut(|m| m.surrender_focus(id));
                        }
                        let cancel = Arc::new(AtomicBool::new(false));
                        let rx = macro_hubd::runner::capture_button(
                            d.match_name.clone(),
                            std::time::Duration::from_secs(10),
                            cancel.clone(),
                        );
                        self.learn = Some(Learn {
                            alias: alias.clone(),
                            rx,
                            cancel,
                        });
                    }
                });
            }
            ui.add_space(10.0);
        }
        hairline(ui, LINE_SOFT);
        if let Some(a) = remove {
            self.cfg.devices.remove(&a);
            self.cfg.bindings.remove(&a);
            self.dev_edit.remove(&a);
            if self.device == a {
                self.device = self.cfg.devices.keys().next().cloned().unwrap_or_default();
            }
            *changed = true;
        }

        ui.add_space(22.0);
        ui.label(RichText::new("Gerät hinzufügen").font(semibold(16.0)));
        ui.label(RichText::new("Beliebige Tastatur oder Maus über evdev. Die Taste wirkt zusätzlich weiter im Programm, das Gerät wird nicht gesperrt.").color(MUTED));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            label_caps(ui, "Kurzname");
            ui.add(
                egui::TextEdit::singleline(&mut self.new_alias)
                    .desired_width(130.0)
                    .font(FontId::monospace(13.0))
                    .hint_text("numpad"),
            );
            label_caps(ui, "Name enthält");
            ui.add(
                egui::TextEdit::singleline(&mut self.new_match)
                    .desired_width(260.0)
                    .font(FontId::monospace(13.0))
                    .hint_text("Teil des Gerätenamens"),
            );
        });
        let alias = self.new_alias.trim().to_string();
        let alias_ok = !alias.is_empty() && alias.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        let free = !self.cfg.devices.contains_key(&alias);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let ok = alias_ok && free && !self.new_match.trim().is_empty();
            if ui
                .add_enabled(
                    ok,
                    egui::Button::new(RichText::new("+ HINZUFÜGEN").monospace().size(12.0).color(if ok {
                        accent
                    } else {
                        MUTED
                    })),
                )
                .clicked()
            {
                self.cfg.devices.insert(
                    alias.clone(),
                    config::DeviceCfg {
                        backend: config::Backend::Evdev,
                        match_name: self.new_match.trim().to_string(),
                        title: None,
                        gkeys: None,
                        buttons: vec![],
                    },
                );
                self.device = alias.clone();
                self.new_alias.clear();
                self.new_match.clear();
                self.status = "Gerät hinzugefügt – jetzt über „Taste erkennen“ seine Tasten aufnehmen.".into();
                *changed = true;
            }
            if !alias.is_empty() && !alias_ok {
                ui.label(RichText::new("Kurzname: nur Buchstaben, Ziffern, - und _").color(WARN));
            } else if !alias.is_empty() && !free {
                ui.label(RichText::new("Dieser Kurzname ist schon vergeben.").color(WARN));
            }
        });
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            label_caps(ui, "Erkannte Eingabegeräte");
            if ui
                .add(
                    egui::Button::new(RichText::new("AKTUALISIEREN").monospace().size(12.0).color(MUTED))
                        .stroke(Stroke::NONE)
                        .fill(Color32::TRANSPARENT),
                )
                .clicked()
            {
                self.input_names = macro_hubd::runner::list_input_names();
            }
        });
        ui.add_space(6.0);
        let names = self.input_names.clone();
        for n in names {
            if ui
                .add(
                    egui::Button::new(RichText::new(&n).monospace().size(12.5))
                        .stroke(Stroke::NONE)
                        .fill(Color32::TRANSPARENT),
                )
                .on_hover_text("Klick übernimmt den Namen")
                .clicked()
            {
                self.new_match = n;
            }
        }
    }

    fn device_view(&mut self, ui: &mut egui::Ui, accent: Color32) {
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
                ui.set_max_width(660.0);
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

    fn daemon_view(&mut self, ui: &mut egui::Ui, accent: Color32) {
        label_caps(ui, "Einstellungen");
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Daemon").font(semibold(28.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        self.daemon_rx.is_none(),
                        egui::Button::new(RichText::new("Aktualisieren").monospace().size(12.0)),
                    )
                    .clicked()
                {
                    self.daemon_rx = Some(daemon::spawn_query());
                }
            });
        });
        ui.add_space(18.0);
        ui.set_max_width(700.0);
        let Some(st) = self.daemon.clone() else {
            ui.label(RichText::new("Frage Status ab …").color(MUTED));
            return;
        };
        let busy = self.daemon_rx.is_some();
        let running = st.active == "active";
        let (title, sub) = if running {
            (
                "macro-hubd läuft".to_string(),
                format!(
                    "{}{}",
                    st.since.as_deref().map(|s| format!("seit {s}")).unwrap_or_default(),
                    st.pid.map(|p| format!(" · PID {p}")).unwrap_or_default()
                ),
            )
        } else if let Some(pid) = st.manual_pid {
            (
                "macro-hubd läuft (nicht als Dienst)".to_string(),
                format!("PID {pid} · wurde von Hand gestartet"),
            )
        } else if st.installed {
            ("macro-hubd gestoppt".to_string(), "Dienst ist installiert".to_string())
        } else {
            (
                "Dienst nicht installiert".to_string(),
                "systemd-Benutzerdienst macro-hubd nicht gefunden".to_string(),
            )
        };
        egui::Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0, LINE))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&title).font(semibold(16.0)));
                        ui.label(RichText::new(&sub).monospace().size(12.5).color(MUTED));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled_ui(st.installed && !busy, |ui| {
                            if running {
                                if ui.button(RichText::new("Neu starten").monospace().size(12.0)).clicked() {
                                    self.daemon_rx = Some(daemon::spawn_act("restart"));
                                }
                                if ui.button(RichText::new("Stopp").monospace().size(12.0)).clicked() {
                                    self.daemon_rx = Some(daemon::spawn_act("stop"));
                                }
                            } else if ui.button(RichText::new("Start").monospace().size(12.0)).clicked() {
                                self.daemon_rx = Some(daemon::spawn_act("start"));
                            }
                        });
                    });
                });
            });
        if let Some(e) = &st.error {
            ui.add_space(8.0);
            ui.label(RichText::new(e).color(WARN));
        }
        ui.add_space(22.0);
        if !st.installed {
            ui.label(RichText::new("Installation").font(semibold(16.0)));
            ui.label(RichText::new("Einmalig im Projektordner ausführen:").color(MUTED));
            ui.add_space(8.0);
            egui::Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, LINE)).corner_radius(4.0).inner_margin(14.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(
                    "cargo install --path crates/macro-hubd --root ~/.local\nmkdir -p ~/.config/systemd/user\ncp contrib/macro-hubd.service ~/.config/systemd/user/\nsystemctl --user enable --now macro-hubd",
                ).monospace().size(13.0).color(Color32::from_rgb(0xc9, 0xc9, 0xcf)));
            });
            return;
        }
        ui.label(RichText::new("Verhalten").font(semibold(16.0)));
        ui.add_space(6.0);
        hairline(ui, LINE_SOFT);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.add_space(8.0);
                ui.label("Beim Anmelden starten");
                ui.label(
                    RichText::new("Als systemd-Benutzerdienst, ohne Terminal")
                        .color(MUTED)
                        .size(13.0),
                );
                ui.add_space(8.0);
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if toggle(ui, st.enabled, accent).clicked() && !busy {
                    self.daemon_rx = Some(daemon::spawn_act(if st.enabled { "disable" } else { "enable" }));
                }
            });
        });
        hairline(ui, LINE_SOFT);
        ui.add_space(6.0);
        ui.label(RichText::new("Änderungen an der Konfiguration übernimmt der Daemon automatisch. Beim Beenden gibt er die G-Tasten wieder frei.").color(MUTED).size(13.0));
        ui.add_space(22.0);
        ui.label(RichText::new("Protokoll").font(semibold(16.0)));
        ui.add_space(8.0);
        egui::Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0, LINE))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if st.log.is_empty() {
                    ui.label(RichText::new("Noch keine Einträge.").color(MUTED));
                }
                for line in &st.log {
                    ui.label(
                        RichText::new(line)
                            .monospace()
                            .size(12.0)
                            .color(Color32::from_rgb(0xc9, 0xc9, 0xcf)),
                    );
                }
            });
    }

    fn about_view(&mut self, ui: &mut egui::Ui, accent: Color32) {
        label_caps(ui, "Einstellungen");
        ui.add_space(4.0);
        ui.label(RichText::new("Über").font(semibold(28.0)));
        ui.add_space(18.0);
        ui.set_max_width(700.0);
        let cfg = macro_hubd::config::config_path();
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

/// Eckiger Ein/Aus-Schalter.
fn toggle(ui: &mut egui::Ui, on: bool, accent: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(40.0, 22.0), Sense::click());
    let p = ui.painter();
    if on {
        p.rect_filled(rect, 3.0, accent);
        p.rect_stroke(rect, 3.0, Stroke::new(1.0, accent), egui::StrokeKind::Inside);
    } else {
        p.rect_stroke(rect, 3.0, Stroke::new(1.0, FIELD_LINE), egui::StrokeKind::Inside);
    }
    let x = if on {
        rect.right() - 11.0 - 3.0
    } else {
        rect.left() + 3.0 + 8.0
    };
    let knob = egui::Rect::from_center_size(egui::pos2(x - 0.0, rect.center().y), Vec2::splat(16.0));
    p.rect_filled(knob, 2.0, if on { on_accent(accent) } else { MUTED });
    resp
}
