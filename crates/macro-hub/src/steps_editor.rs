//! Editor für die Schritte eines Makros samt Aufnahme von Tastenkombinationen.
use crate::theme::*;
use crate::widgets::*;
use eframe::egui::{self, Color32, FontId, RichText, Stroke, Vec2};
use macro_hub_core::config::{Action, Step, DEFAULT_HOLD_MS};
use macro_hub_core::i18n::t;
use macro_hub_core::keys::parse_combo;

#[derive(PartialEq, Clone, Copy)]
pub(crate) enum Kind {
    Key,
    Click,
    Delay,
    Repeat,
}

pub(crate) fn kind_of(s: &Step) -> Kind {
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

pub(crate) fn set_kind(s: &mut Step, k: Kind) {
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
    ui.label(RichText::new(t("step.hold")).color(MUTED));
    let field = egui::DragValue::new(&mut ms).range(12..=600_000).suffix(" ms");
    if ui.add(field).changed() {
        *hold_ms = (ms != DEFAULT_HOLD_MS).then_some(ms);
        *changed = true;
    }
}

/// Anzeigename einer Maustaste; unbekannte Werte bleiben, wie sie sind.
fn button_text(name: &str) -> String {
    match name {
        "left" => t("button.left"),
        "right" => t("button.right"),
        "middle" => t("button.middle"),
        "side" => t("button.side"),
        "extra" => t("button.extra"),
        other => other,
    }
    .to_string()
}

/// Antippen, nur drücken oder nur loslassen.
fn action_field(ui: &mut egui::Ui, step: &mut Step, changed: &mut bool) {
    let name = |a| match a {
        None => t("step.tap"),
        Some(Action::Press) => t("step.press"),
        Some(Action::Release) => t("step.release"),
    };
    let before = step.action;
    egui::ComboBox::from_id_salt("action")
        .width(90.0)
        .selected_text(name(step.action))
        .show_ui(ui, |ui| {
            for a in [None, Some(Action::Press), Some(Action::Release)] {
                ui.selectable_value(&mut step.action, a, name(a));
            }
        });
    if step.action != before {
        step.hold_ms = None;
        step.count = None;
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
    ctx.input(|i| combo_from_events(&i.events))
}

fn modifier_name(key: egui::Key) -> Option<&'static str> {
    use egui::Key::*;
    match key {
        ControlLeft | ControlRight => Some("ctrl"),
        ShiftLeft | ShiftRight => Some("shift"),
        AltLeft => Some("alt"),
        AltRight => Some("altgr"),
        SuperLeft | SuperRight => Some("super"),
        _ => None,
    }
}

/// Modifier zählen erst beim Loslassen, sonst wäre "ctrl+tab" schon mit Strg zu Ende.
/// Strg+C/X/V kommen beim Drücken nur als Zwischenablage-Ereignis an.
fn combo_from_events(events: &[egui::Event]) -> Option<String> {
    for ev in events {
        match ev {
            egui::Event::Copy => return Some("ctrl+c".into()),
            egui::Event::Cut => return Some("ctrl+x".into()),
            egui::Event::Paste(_) | egui::Event::PasteImage(_) => return Some("ctrl+v".into()),
            egui::Event::Key {
                key,
                pressed,
                modifiers: m,
                repeat: false,
                ..
            } => match modifier_name(*key) {
                None if *pressed => return Some(combo_from(m.ctrl, m.shift, m.alt, key.name())),
                // Modifier allein: beim Loslassen, zusammen mit noch gehaltenen anderen
                Some(name) if !*pressed => {
                    let ctrl = m.ctrl && name != "ctrl";
                    let shift = m.shift && name != "shift";
                    let alt = m.alt && !name.starts_with("alt");
                    return Some(combo_from(ctrl, shift, alt, name));
                }
                _ => {}
            },
            _ => {}
        }
    }
    None
}

/// Art und Werte eines Schritts, gemeinsam für Liste und grafische Ansicht.
/// `id` kennzeichnet den Schritt während einer Aufnahme.
pub(crate) fn step_fields(
    ui: &mut egui::Ui,
    step: &mut Step,
    id: egui::Id,
    recording: &mut Option<egui::Id>,
    captured: &mut Option<String>,
    changed: &mut bool,
    accent: Color32,
) {
    let mut kind = kind_of(step);
    let before = kind;
    egui::ComboBox::from_id_salt("kind")
        .width(110.0)
        .selected_text(match kind {
            Kind::Key => t("kind.key"),
            Kind::Click => t("kind.click"),
            Kind::Delay => t("kind.delay"),
            Kind::Repeat => t("kind.repeat"),
        })
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut kind, Kind::Key, t("kind.key"));
            ui.selectable_value(&mut kind, Kind::Click, t("kind.click"));
            ui.selectable_value(&mut kind, Kind::Delay, t("kind.delay"));
            ui.selectable_value(&mut kind, Kind::Repeat, t("kind.repeat"));
        });
    if kind != before {
        set_kind(step, kind);
        *changed = true;
    }
    match kind {
        Kind::Key => {
            let key = step.key.get_or_insert_with(String::new);
            if *recording == Some(id) {
                if let Some(c) = captured.take() {
                    *key = c;
                    *recording = None;
                    *changed = true;
                }
            }
            let rec = *recording == Some(id);
            *changed |= ui
                .add(
                    egui::TextEdit::singleline(key)
                        .font(FontId::monospace(13.0))
                        .desired_width(180.0)
                        .hint_text(t("step.combo_hint")),
                )
                .changed();
            let label = if rec { t("step.capturing") } else { t("step.capture") };
            let btn = egui::Button::new(RichText::new(label).monospace().size(12.0).color(accent))
                .stroke(Stroke::new(1.0, accent_line(accent)));
            if ui.add(btn).clicked() {
                *recording = if rec { None } else { Some(id) };
                // Sonst löst die aufgenommene Leertaste den Knopf erneut aus.
                if let Some(focused) = ui.memory(|m| m.focused()) {
                    ui.memory_mut(|m| m.surrender_focus(focused));
                }
            }
            let invalid = parse_combo(key).err();
            action_field(ui, step, changed);
            if step.action.is_none() {
                hold_field(ui, &mut step.hold_ms, changed);
            }
            if let Some(e) = invalid {
                ui.colored_label(Color32::LIGHT_RED, e);
            }
        }
        Kind::Click => {
            let b = step.click.get_or_insert_with(|| "left".into());
            egui::ComboBox::from_id_salt("btn")
                .selected_text(button_text(b))
                .show_ui(ui, |ui| {
                    for name in ["left", "right", "middle", "side", "extra"] {
                        *changed |= ui.selectable_value(b, name.to_string(), button_text(name)).changed();
                    }
                });
            action_field(ui, step, changed);
            if step.action.is_none() {
                let mut n = step.count.unwrap_or(1);
                ui.label(RichText::new("×").monospace().color(MUTED));
                if ui.add(egui::DragValue::new(&mut n).range(1..=1000)).changed() {
                    step.count = Some(n);
                    *changed = true;
                }
                hold_field(ui, &mut step.hold_ms, changed);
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
                step_fields(ui, step, row_id, recording, captured, changed, accent);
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
            (t("add.key"), Kind::Key),
            (t("add.delay"), Kind::Delay),
            (t("add.repeat"), Kind::Repeat),
            (t("add.click"), Kind::Click),
        ] {
            let b =
                egui::Button::new(RichText::new(label).monospace().size(12.0).color(accent)).frame_when_inactive(false);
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

    fn key(key: egui::Key, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn modifier_waits_for_the_other_key() {
        use egui::{Key, Modifiers};
        let ctrl = Modifiers::CTRL;
        assert_eq!(combo_from_events(&[key(Key::ControlLeft, true, ctrl)]), None);
        let tab = [key(Key::Tab, true, ctrl)];
        assert_eq!(combo_from_events(&tab).as_deref(), Some("ctrl+tab"));
        let alone = [key(Key::ShiftLeft, false, Modifiers::NONE)];
        assert_eq!(combo_from_events(&alone).as_deref(), Some("shift"));
        assert_eq!(combo_from_events(&[egui::Event::Copy]).as_deref(), Some("ctrl+c"));
        for name in ["ctrl+tab", "shift", "altgr", "super"] {
            assert!(parse_combo(name).is_ok(), "{name}");
        }
    }
}
