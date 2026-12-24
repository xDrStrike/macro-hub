//! Grafische Ansicht der Schritte: Kacheln in Ablaufrichtung. Sie zeigt dieselben `steps` wie die
//! Liste; "ctrl+tab" erscheint als Strg drücken, Tab drücken, Tab loslassen, Strg loslassen.
use crate::app::PlusMenu;
use crate::steps_editor::*;
use crate::theme::*;
use crate::widgets::*;
use eframe::egui::{self, Color32, FontId, RichText, Sense, Stroke, Vec2};
use macro_hub_core::blocks::{block_count, hold_state, move_block, move_step, remove_step};
use macro_hub_core::config::{Action, Mode, Step, DEFAULT_HOLD_MS};
use macro_hub_core::i18n::{t, tf};
use macro_hub_core::keys::parse_combo;

/// Beschriftung der physischen Taste `name` auf einem deutschen Layout, wo sie abweicht.
fn german_key(name: &str) -> Option<&'static str> {
    Some(match name {
        "y" => "Z",
        "z" => "Y",
        "minus" => "ß",
        "equal" => "´",
        "leftbrace" => "Ü",
        "rightbrace" => "+",
        "semicolon" => "Ö",
        "apostrophe" => "Ä",
        "grave" => "^",
        "backslash" => "#",
        "102nd" => "<",
        "slash" => "-",
        _ => return None,
    })
}

/// Beschriftung einer Taste, wie sie auf deutschen Tastaturen steht.
fn key_label(name: &str, german: bool) -> String {
    let name = name.trim().to_lowercase();
    if let Some(label) = german_key(&name).filter(|_| german) {
        return label.into();
    }
    match name.as_str() {
        "ctrl" | "control" | "leftctrl" | "rightctrl" => t("key.ctrl").into(),
        "shift" | "leftshift" | "rightshift" => t("key.shift").into(),
        "alt" | "leftalt" => t("key.alt").into(),
        "altgr" | "rightalt" => t("key.altgr").into(),
        "super" | "meta" | "win" => t("key.super").into(),
        "tab" => t("key.tab").into(),
        "enter" | "return" => t("key.enter").into(),
        "esc" | "escape" => t("key.esc").into(),
        "space" => t("key.space").into(),
        "backspace" => t("key.backspace").into(),
        "delete" | "del" => t("key.delete").into(),
        "insert" => t("key.insert").into(),
        "home" => t("key.home").into(),
        "end" => t("key.end").into(),
        "pageup" | "pgup" => t("key.pageup").into(),
        "pagedown" | "pgdn" => t("key.pagedown").into(),
        "up" => t("key.up").into(),
        "down" => t("key.down").into(),
        "left" => t("key.left").into(),
        "right" => t("key.right").into(),
        other => other.to_uppercase(),
    }
}

fn click_label(button: &str) -> &'static str {
    match button {
        "left" => t("click.left"),
        "right" => t("click.right"),
        "middle" => t("click.middle"),
        "side" => t("click.side"),
        "extra" => t("click.extra"),
        _ => t("click.other"),
    }
}

#[derive(Debug, PartialEq)]
enum Chip {
    /// Gedrückt (Pfeil darunter)
    Press(String),
    /// Losgelassen (Pfeil darüber)
    Release(String),
    /// Ganze Aktion ohne Pfeil
    Plain(String),
    /// Pause oder Anzahl, umrandet
    Note(String),
    /// Haltezeit, steht ohne Rahmen zwischen Drücken und Loslassen
    Hold(String),
    /// Unfertig oder ungültig
    Invalid(String),
}

/// Kacheln, die einen Schritt darstellen.
fn chips(step: &Step, show_press_release: bool, german: bool) -> Vec<Chip> {
    if let Some(ms) = step.delay_ms {
        return vec![Chip::Note(tf("chip.pause", &[("ms", &ms.to_string())]))];
    }
    if let Some(n) = step.repeat {
        let len = step.steps.as_ref().map_or(0, Vec::len);
        return vec![Chip::Plain(format!("×{n}  {}", steps_label(len).to_uppercase()))];
    }
    let names: Vec<String> = match (&step.key, &step.click) {
        (_, Some(button)) => vec![click_label(button).to_string()],
        (Some(key), None) if parse_combo(key).is_ok() => key.split('+').map(|k| key_label(k, german)).collect(),
        (Some(key), None) if key.trim().is_empty() => return vec![Chip::Invalid(t("chip.key_missing").into())],
        (key, None) => return vec![Chip::Invalid(key.clone().unwrap_or_default())],
    };
    if let Some(action) = step.action {
        let chip = match action {
            Action::Press => Chip::Press,
            Action::Release => Chip::Release,
        };
        // Ohne Pfeile muss die Richtung im Text stehen.
        return match (show_press_release, action) {
            (true, _) => names.into_iter().map(chip).collect(),
            (false, Action::Press) => vec![Chip::Plain(format!("{} ▼", names.join(" + ")))],
            (false, Action::Release) => vec![Chip::Plain(format!("{} ▲", names.join(" + ")))],
        };
    }
    let hold = Chip::Hold(format!("{} ms", step.hold_ms.unwrap_or(DEFAULT_HOLD_MS)));
    let mut out = Vec::new();
    if show_press_release {
        out.extend(names.iter().cloned().map(Chip::Press));
        out.push(hold);
        out.extend(names.iter().rev().cloned().map(Chip::Release));
    } else {
        out.push(Chip::Plain(names.join(" + ")));
        out.push(hold);
    }
    if let Some(n) = step.count.filter(|n| *n > 1) {
        out.push(Chip::Note(format!("×{n}")));
    }
    out
}

/// Eine Kachel mit Platz für den Pfeil darüber bzw. darunter.
fn chip(ui: &mut egui::Ui, chip: &Chip, selected: bool, orphan: bool, accent: Color32) -> egui::Response {
    let (text, fg) = match chip {
        Chip::Press(t) | Chip::Release(t) | Chip::Plain(t) => (t, TEXT),
        Chip::Note(t) | Chip::Hold(t) => (t, MUTED),
        Chip::Invalid(t) => (t, WARN),
    };
    let galley = ui.painter().layout_no_wrap(text.clone(), FontId::monospace(13.0), fg);
    let size = match chip {
        Chip::Hold(_) => Vec2::new(galley.size().x + 8.0, 58.0),
        _ => Vec2::new((galley.size().x + 24.0).max(46.0), 58.0),
    };
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let resp = resp.on_hover_cursor(egui::CursorIcon::Grab);
    let body = egui::Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 36.0));
    let fill = match chip {
        Chip::Note(_) | Chip::Invalid(_) => SURFACE,
        Chip::Hold(_) => Color32::TRANSPARENT,
        _ => accent_line(accent),
    };
    let border = if selected && !matches!(chip, Chip::Hold(_)) {
        Stroke::new(2.0, accent)
    } else if orphan {
        Stroke::new(1.0, WARN)
    } else if resp.hovered() {
        Stroke::new(1.0, MUTED)
    } else if matches!(chip, Chip::Hold(_)) {
        Stroke::NONE
    } else if fill == SURFACE {
        Stroke::new(1.0, FIELD_LINE)
    } else {
        Stroke::NONE
    };
    let painter = ui.painter();
    painter.rect_filled(body, 4.0, fill);
    painter.rect_stroke(body, 4.0, border, egui::StrokeKind::Inside);
    painter.galley(body.center() - galley.size() / 2.0, galley, fg);
    let x = rect.center().x;
    let triangle =
        |a: egui::Pos2, b: egui::Pos2, c: egui::Pos2| egui::Shape::convex_polygon(vec![a, b, c], TEXT, Stroke::NONE);
    match chip {
        Chip::Press(_) => {
            let y = body.bottom() + 4.0;
            painter.add(triangle(
                egui::pos2(x - 6.0, y),
                egui::pos2(x + 6.0, y),
                egui::pos2(x, y + 6.0),
            ));
        }
        Chip::Release(_) => {
            let y = body.top() - 4.0;
            painter.add(triangle(
                egui::pos2(x - 6.0, y),
                egui::pos2(x, y - 6.0),
                egui::pos2(x + 6.0, y),
            ));
        }
        _ => {}
    }
    resp
}

/// Symbol eines Makro-Typs: Pfeil (einmal), Kreis (gehalten), Schalter (umschalten).
pub(crate) fn mode_tile(ui: &mut egui::Ui, mode: Mode, selected: bool, accent: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(44.0, 36.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter();
    let fill = match (selected, resp.hovered()) {
        (true, _) => accent_line(accent),
        (false, true) => HOVER,
        (false, false) => RAISED,
    };
    painter.rect_filled(rect, 4.0, fill);
    let border = if selected {
        accent
    } else if resp.hovered() {
        TEXT
    } else {
        FIELD_LINE
    };
    painter.rect_stroke(rect, 4.0, Stroke::new(1.0, border), egui::StrokeKind::Inside);
    let c = rect.center();
    let line = Stroke::new(2.0, if selected { TEXT } else { MUTED });
    let tip = match mode {
        Mode::Once => {
            painter.line_segment([c - Vec2::new(10.0, 0.0), c + Vec2::new(10.0, 0.0)], line);
            painter.line_segment([c + Vec2::new(10.0, 0.0), c + Vec2::new(4.0, -6.0)], line);
            painter.line_segment([c + Vec2::new(10.0, 0.0), c + Vec2::new(4.0, 6.0)], line);
            t("mode.once.tip")
        }
        Mode::WhileHeld => {
            let points = (0..=20)
                .map(|i| {
                    let a = -0.9 + i as f32 / 20.0 * 5.2;
                    c + Vec2::new(a.cos(), a.sin()) * 9.0
                })
                .collect::<Vec<_>>();
            let end = points[points.len() - 1];
            let dir = (end - points[points.len() - 2]).normalized();
            painter.add(egui::Shape::line(points, line));
            for side in [dir.rot90(), -dir.rot90()] {
                painter.line_segment([end + dir * 2.0, end - dir * 4.0 + side * 4.0], line);
            }
            t("mode.held.tip")
        }
        Mode::Toggle => {
            let body = egui::Rect::from_center_size(c, Vec2::new(24.0, 14.0));
            painter.rect_stroke(body, 7.0, line, egui::StrokeKind::Inside);
            painter.circle_filled(egui::pos2(body.right() - 7.0, c.y), 4.0, line.color);
            t("mode.toggle.tip")
        }
    };
    resp.on_hover_text(tip)
}

pub(crate) struct Graph<'a> {
    pub(crate) selection: &'a mut Option<Vec<usize>>,
    pub(crate) recording: &'a mut Option<egui::Id>,
    pub(crate) captured: &'a mut Option<String>,
    pub(crate) changed: &'a mut bool,
    pub(crate) accent: Color32,
    pub(crate) show_press_release: bool,
    pub(crate) german: bool,
    /// Kein Ziehen, solange eine Folge aufgenommen wird
    pub(crate) locked: bool,
    /// Wird gesetzt, wenn ein "+"-Menü offen ist
    pub(crate) menu: &'a mut Option<PlusMenu>,
    pub(crate) close_menu: bool,
}

/// Gezogene Kachel: Ebene, Schritt, Block und ob der ganze Schritt wandert.
#[derive(Clone)]
struct Dragged {
    path: Vec<usize>,
    step: usize,
    part: usize,
    whole: bool,
}

/// Lage einer Kachel und die Einfügestellen (Schritt, Block) links und rechts von ihr.
struct Place {
    rect: egui::Rect,
    before: (usize, usize),
    after: (usize, usize),
}

fn record_id(path: &[usize]) -> egui::Id {
    egui::Id::unique(("graph", path))
}

impl Graph<'_> {
    /// Eine Kachelreihe samt Feldern des gewählten Schritts; `path` führt zu dieser Ebene.
    pub(crate) fn level(&mut self, ui: &mut egui::Ui, steps: &mut Vec<Step>, path: &mut Vec<usize>) {
        let depth = path.len();
        let selected = self
            .selection
            .as_ref()
            .filter(|s| s.len() > depth && s[..depth] == path[..])
            .map(|s| (s[depth], s.len() == depth + 1))
            .filter(|(i, _)| *i < steps.len());
        let mut clicked = None;
        let mut add = None;
        let states = hold_state(steps);
        let mut places = Vec::new();
        let dragged = egui::DragAndDrop::payload::<Dragged>(ui.ctx()).filter(|d| d.path == *path);
        let row = ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 10.0);
            for (i, step) in steps.iter().enumerate() {
                let sel = selected.is_some_and(|(s, _)| s == i);
                let (holding, orphan) = states[i];
                let mut tiles = chips(step, self.show_press_release, self.german);
                // Während etwas gedrückt ist, ist eine Pause dessen Haltezeit.
                if let Some(ms) = step.delay_ms.filter(|_| holding) {
                    tiles = vec![Chip::Hold(format!("{ms} ms"))];
                }
                let split = self.show_press_release && block_count(step) > 1;
                for (part, c) in tiles.iter().enumerate() {
                    let resp = chip(ui, c, sel, orphan, self.accent);
                    if resp.clicked() {
                        clicked = Some(i);
                    }
                    let is_hold = split && matches!(c, Chip::Hold(_));
                    if !self.locked && !is_hold {
                        resp.dnd_set_drag_payload(Dragged {
                            path: path.clone(),
                            step: i,
                            part: if split { part } else { 0 },
                            whole: !self.show_press_release,
                        });
                    }
                    places.push(Place {
                        rect: resp.rect,
                        before: if split { (i, part) } else { (i, 0) },
                        after: if split { (i, part + 1) } else { (i + 1, 0) },
                    });
                }
                ui.add_space(6.0);
            }
            let plus = egui::Button::new(RichText::new("+").size(22.0)).min_size(Vec2::splat(44.0));
            let close = self.close_menu;
            let (button, menu) = egui::containers::menu::MenuButton::from_button(plus).ui(ui, |ui| {
                if close {
                    ui.close();
                }
                ui.label(RichText::new(t("graph.auto_detect")).color(self.accent));
                ui.label(RichText::new(t("graph.or_choose")).color(MUTED));
                for (label, kind) in [
                    (t("kind.key"), Kind::Key),
                    (t("kind.delay"), Kind::Delay),
                    (t("kind.repeat"), Kind::Repeat),
                    (t("kind.click"), Kind::Click),
                ] {
                    if ui.button(label).clicked() {
                        add = Some(kind);
                        ui.close();
                    }
                }
            });
            if let Some(menu) = menu.filter(|_| !close && add.is_none()) {
                *self.menu = Some(PlusMenu {
                    path: path.clone(),
                    rects: [button.rect, menu.response.rect.expand(10.0)],
                });
            }
        });

        if let Some(d) = dragged {
            if let Some(moved) = self.drop_target(ui, row.response.rect, &places, steps, &d) {
                *steps = moved;
                // Die Auswahl der Wiederholung bleibt, sonst klappt ihre Reihe zu.
                *self.selection = (!path.is_empty()).then(|| path.clone());
                *self.recording = None;
                *self.changed = true;
                ui.ctx().request_repaint();
                return;
            }
        }

        if let Some(i) = clicked {
            path.push(i);
            *self.selection = Some(path.clone());
            path.pop();
            *self.recording = None;
        }
        if let Some(kind) = add {
            let mut step = Step::default();
            set_kind(&mut step, kind);
            steps.push(step);
            path.push(steps.len() - 1);
            *self.selection = Some(path.clone());
            // Eine neue Taste wird gleich aufgenommen.
            *self.recording = (kind == Kind::Key).then(|| record_id(path));
            path.pop();
            *self.changed = true;
            ui.ctx().request_repaint();
            return;
        }

        let Some((i, here)) = selected else {
            return;
        };
        path.push(i);
        if here {
            self.details(ui, steps, path);
        }
        // Wiederholen: die eigene Kachelreihe darunter
        if let Some(step) = steps.get_mut(path[depth]).filter(|s| s.repeat.is_some()) {
            ui.add_space(8.0);
            egui::Frame::new()
                .stroke(Stroke::new(1.0, FIELD_LINE))
                .fill(SURFACE)
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    label_caps(ui, t("graph.repeated"));
                    let inner = step.steps.get_or_insert_with(Vec::new);
                    self.level(ui, inner, path);
                });
        }
        path.pop();
    }

    /// Zeigt die Einfügestelle unter dem Zeiger und liefert beim Loslassen die neuen Schritte.
    fn drop_target(
        &self,
        ui: &egui::Ui,
        row: egui::Rect,
        places: &[Place],
        steps: &[Step],
        d: &Dragged,
    ) -> Option<Vec<Step>> {
        let pointer = ui.ctx().pointer_interact_pos()?;
        if !row.expand(12.0).contains(pointer) {
            return None;
        }
        // Zuerst die Zeile, dann die nächste Kachel darin.
        let near = places.iter().min_by(|a, b| {
            let key = |p: &Place| {
                (
                    (p.rect.center().y - pointer.y).abs().round() as i32,
                    (p.rect.center().x - pointer.x).abs().round() as i32,
                )
            };
            key(a).cmp(&key(b))
        })?;
        // Mehrere Kacheln eines unteilbaren Schritts zählen als eine Fläche.
        let whole = near.before.1 == 0 && near.after == (near.before.0 + 1, 0);
        let rect = places
            .iter()
            .filter(|p| whole && p.before == near.before && p.rect.y_range() == near.rect.y_range())
            .fold(near.rect, |all, p| all.union(p.rect));
        let left = pointer.x < rect.center().x;
        let (gap_step, gap_part) = if left { near.before } else { near.after };
        let moved = if d.whole {
            // Ganze Schritte landen nur zwischen Schritten.
            move_step(steps, d.step, if left { near.before.0 } else { near.before.0 + 1 })
        } else {
            move_block(steps, d.step, d.part, gap_step, gap_part)
        }?;
        let x = if left { rect.left() - 4.0 } else { rect.right() + 4.0 };
        ui.painter().vline(x, rect.y_range(), Stroke::new(3.0, self.accent));
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        ui.input(|i| i.pointer.any_released()).then_some(moved)
    }

    fn details(&mut self, ui: &mut egui::Ui, steps: &mut Vec<Step>, path: &[usize]) {
        let i = path[path.len() - 1];
        let parent = &path[..path.len() - 1];
        let row = (!parent.is_empty()).then(|| parent.to_vec());
        let back = i.checked_sub(1).and_then(|to| move_step(steps, i, to));
        let forward = move_step(steps, i, i + 2);
        let (mut remove, mut swap) = (false, None);
        ui.add_space(8.0);
        ui.push_id(("details", path), |ui| {
            egui::Frame::new()
                .stroke(Stroke::new(1.0, LINE))
                .corner_radius(4.0)
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        step_fields(
                            ui,
                            &mut steps[i],
                            record_id(path),
                            self.recording,
                            self.captured,
                            self.changed,
                            self.accent,
                        );
                        ui.add_space(16.0);
                        let small = |text: &str| {
                            egui::Button::new(RichText::new(text).color(MUTED)).min_size(Vec2::splat(26.0))
                        };
                        if ui
                            .add_enabled(back.is_some(), small("←"))
                            .on_hover_text(t("graph.move_back"))
                            .clicked()
                        {
                            swap = back.clone().map(|s| (s, i - 1));
                        }
                        if ui
                            .add_enabled(forward.is_some(), small("→"))
                            .on_hover_text(t("graph.move_forward"))
                            .clicked()
                        {
                            swap = forward.clone().map(|s| (s, i + 1));
                        }
                        if ui.add(small(t("common.remove"))).clicked() {
                            remove = true;
                        }
                    });
                });
        });
        if let Some((moved, to)) = swap {
            // Beim Zusammenfügen können Schritte verschmelzen, dann gilt die Auswahl nicht mehr.
            let mut selection = path.to_vec();
            selection[path.len() - 1] = to;
            *self.selection = if moved.len() == steps.len() {
                Some(selection)
            } else {
                row.clone()
            };
            *steps = moved;
            *self.recording = None;
            *self.changed = true;
        }
        if remove {
            remove_step(steps, i);
            *self.selection = row;
            *self.recording = None;
            *self.changed = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(k: &str) -> Step {
        Step {
            key: Some(k.into()),
            ..Default::default()
        }
    }

    fn hold(t: &str) -> Chip {
        Chip::Hold(t.into())
    }

    #[test]
    fn combo_becomes_press_and_release_chips() {
        let press = |t: &str| Chip::Press(t.into());
        let release = |t: &str| Chip::Release(t.into());
        let expected = vec![
            press("CTRL"),
            press("TAB"),
            hold("50 ms"),
            release("TAB"),
            release("CTRL"),
        ];
        assert_eq!(chips(&key("ctrl+tab"), true, false), expected);
        let plain = vec![Chip::Plain("CTRL + TAB".into()), hold("50 ms")];
        assert_eq!(chips(&key("ctrl+tab"), false, false), plain);
    }

    #[test]
    fn hold_count_and_invalid_are_shown() {
        let held = Step {
            hold_ms: Some(2000),
            ..key("f")
        };
        assert_eq!(chips(&held, true, false)[1], hold("2000 ms"));
        let click = Step {
            click: Some("left".into()),
            count: Some(3),
            ..Default::default()
        };
        assert_eq!(chips(&click, false, false)[2], Chip::Note("×3".into()));
        assert_eq!(chips(&key(""), true, false), vec![Chip::Invalid("KEY?".into())]);
        assert_eq!(chips(&key("nix"), true, false), vec![Chip::Invalid("nix".into())]);
    }

    #[test]
    fn german_layout_swaps_y_and_z() {
        assert_eq!(chips(&key("y"), false, true)[0], Chip::Plain("Z".into()));
        assert_eq!(chips(&key("y"), false, false)[0], Chip::Plain("Y".into()));
    }

    #[test]
    fn chips_match_the_movable_blocks() {
        let press = Step {
            action: Some(Action::Press),
            ..key("f")
        };
        assert_eq!(chips(&press, true, false), vec![Chip::Press("F".into())]);
        for step in [key("ctrl+tab"), key("f"), press] {
            assert_eq!(chips(&step, true, false).len(), block_count(&step));
        }
    }
}
