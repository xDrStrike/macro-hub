//! Editor für die Schritte eines Makros samt Aufnahme von Tastenkombinationen.
use crate::theme::*;
use crate::widgets::*;
use eframe::egui::{self, Color32, FontId, RichText, Stroke, Vec2};
use macro_hub_core::config::{Step, DEFAULT_HOLD_MS};
use macro_hub_core::keys::parse_combo;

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

/// Haltezeit von Taste oder Mausklick; der Standardwert wird nicht gespeichert.
fn hold_field(ui: &mut egui::Ui, hold_ms: &mut Option<u64>, changed: &mut bool) {
    let mut ms = hold_ms.unwrap_or(DEFAULT_HOLD_MS);
    ui.label(RichText::new("halten").color(MUTED));
    let field = egui::DragValue::new(&mut ms).range(12..=600_000).suffix(" ms");
    if ui.add(field).changed() {
        *hold_ms = (ms != DEFAULT_HOLD_MS).then_some(ms);
        *changed = true;
    }
}

/// Kombination aus Modifiern und dem egui-Namen der Taste.
fn combo_from(ctrl: bool, shift: bool, alt: bool, key_name: &str) -> String {
    let mut parts: Vec<String> = vec![];
    if ctrl {
        parts.push("ctrl".into());
    }
    if shift {
        parts.push("shift".into());
    }
    if alt {
        parts.push("alt".into());
    }
    parts.push(key_name.to_lowercase().replace("arrow", ""));
    parts.join("+")
}

/// Aus den Eingabe-Events dieses Frames eine Tastenkombination bauen ("ctrl+shift+t").
pub(crate) fn captured_combo(ctx: &egui::Context) -> Option<String> {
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
                return Some(combo_from(modifiers.ctrl, modifiers.shift, modifiers.alt, key.name()));
            }
        }
        None
    })
}

pub(crate) fn steps_editor(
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
                        hold_field(ui, &mut step.hold_ms, changed);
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
                        hold_field(ui, &mut step.hold_ms, changed);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combo_is_built_in_fixed_order() {
        assert_eq!(combo_from(true, true, false, "T"), "ctrl+shift+t");
        assert_eq!(combo_from(false, false, true, "F4"), "alt+f4");
        assert_eq!(combo_from(false, false, false, "ArrowUp"), "up");
    }
}
