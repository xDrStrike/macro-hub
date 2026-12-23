//! Schritte in einzeln verschiebbare Blöcke (Drücken, Haltezeit, Loslassen) zerlegen und wieder
//! zusammensetzen.
use crate::config::{Action, Step, DEFAULT_HOLD_MS};
use crate::keys::parse_combo;

/// (Maustaste?, Name)
type Key = (bool, String);

#[derive(Clone)]
enum Atom {
    Down(Key),
    Up(Key),
    Hold(u64),
    /// Pause, Wiederholung, Mehrfachklick oder Unfertiges bleibt ein Stück
    Whole(Step),
}

fn keys(step: &Step) -> Option<Vec<Key>> {
    match (&step.key, &step.click) {
        (Some(k), None) if parse_combo(k).is_ok() => {
            Some(k.split('+').map(|n| (false, n.trim().to_lowercase())).collect())
        }
        (None, Some(b)) => Some(vec![(true, b.clone())]),
        _ => None,
    }
}

fn split(step: &Step) -> Vec<Atom> {
    let plain = step.delay_ms.is_none() && step.repeat.is_none() && step.count.is_none_or(|n| n == 1);
    match (keys(step), step.action) {
        (Some(keys), Some(Action::Press)) => keys.into_iter().map(Atom::Down).collect(),
        (Some(keys), Some(Action::Release)) => keys.into_iter().map(Atom::Up).collect(),
        (Some(keys), None) if plain => {
            let hold = Atom::Hold(step.hold_ms.unwrap_or(DEFAULT_HOLD_MS));
            let ups: Vec<Atom> = keys.iter().rev().cloned().map(Atom::Up).collect();
            let mut out: Vec<Atom> = keys.into_iter().map(Atom::Down).collect();
            out.push(hold);
            out.extend(ups);
            out
        }
        _ => vec![Atom::Whole(step.clone())],
    }
}

/// In wie viele Blöcke der Schritt zerfällt; 1 heißt: nur als Ganzes verschiebbar.
pub fn block_count(step: &Step) -> usize {
    split(step).len()
}

/// Alle Blöcke einer Ebene, jeweils mit dem Index ihres Schritts.
fn atoms(steps: &[Step]) -> Vec<(usize, Atom)> {
    steps
        .iter()
        .enumerate()
        .flat_map(|(i, s)| split(s).into_iter().map(move |a| (i, a)))
        .collect()
}

/// Je Taste die Abfolge von Drücken (true) und Loslassen; sie darf sich nie ändern.
fn order(atoms: &[(usize, Atom)]) -> std::collections::BTreeMap<Key, Vec<bool>> {
    let mut out = std::collections::BTreeMap::<Key, Vec<bool>>::new();
    for (_, atom) in atoms {
        match atom {
            Atom::Down(k) => out.entry(k.clone()).or_default().push(true),
            Atom::Up(k) => out.entry(k.clone()).or_default().push(false),
            _ => {}
        }
    }
    out
}

fn single(key: &Key, action: Action) -> Step {
    let (mouse, name) = key.clone();
    Step {
        key: (!mouse).then(|| name.clone()),
        click: mouse.then_some(name),
        action: Some(action),
        ..Default::default()
    }
}

/// Block `part` von Schritt `step` vor Block `gap_part` von Schritt `gap_step` setzen
/// (`gap_step == steps.len()` heißt ans Ende). `None`, wenn sich nichts ändert oder ein
/// Loslassen vor sein Drücken käme. Die Haltezeit selbst ist nicht verschiebbar.
pub fn move_block(steps: &[Step], step: usize, part: usize, gap_step: usize, gap_part: usize) -> Option<Vec<Step>> {
    let mut list = atoms(steps);
    let offset = |s: usize| list.iter().take_while(|(i, _)| *i < s).count();
    let (from, to) = (offset(step) + part, offset(gap_step) + gap_part);
    if from >= list.len() || to > list.len() || to == from || to == from + 1 {
        return None;
    }
    if matches!(list[from].1, Atom::Hold(_)) {
        return None;
    }
    let before = order(&list);
    // Aufgeteilt werden der Herkunftsschritt und ein Schritt, in dessen Mitte eingefügt wird.
    let target = (to > 0 && to < list.len() && list[to - 1].0 == list[to].0).then(|| list[to].0);
    let (origin, atom) = list.remove(from);
    list.insert(if to > from { to - 1 } else { to }, (usize::MAX, atom));
    if order(&list) != before {
        return None;
    }
    // Ohne eine Taste mit beiden Hälften ergibt die Haltezeit keinen Sinn mehr.
    let paired = list.iter().any(|(i, a)| {
        matches!(a, Atom::Down(k) if *i == origin
            && list.iter().any(|(j, b)| *j == origin && matches!(b, Atom::Up(u) if u == k)))
    });
    if !paired {
        list.retain(|(i, a)| !(*i == origin && matches!(a, Atom::Hold(_))));
    }

    let mut out = Vec::new();
    let mut last_whole = None;
    for (i, atom) in list {
        if i != usize::MAX && i != origin && Some(i) != target {
            if last_whole != Some(i) {
                out.push(steps[i].clone());
                last_whole = Some(i);
            }
            continue;
        }
        out.push(match atom {
            Atom::Down(k) => single(&k, Action::Press),
            Atom::Up(k) => single(&k, Action::Release),
            Atom::Hold(ms) => Step {
                delay_ms: Some(ms),
                ..Default::default()
            },
            Atom::Whole(s) => s,
        });
    }
    Some(join(out))
}

/// Den ganzen Schritt `from` vor Schritt `gap` setzen (`steps.len()` = ans Ende).
pub fn move_step(steps: &[Step], from: usize, gap: usize) -> Option<Vec<Step>> {
    if from >= steps.len() || gap > steps.len() || gap == from || gap == from + 1 {
        return None;
    }
    let mut out = steps.to_vec();
    let step = out.remove(from);
    out.insert(if gap > from { gap - 1 } else { gap }, step);
    (order(&atoms(&out)) == order(&atoms(steps))).then(|| join(out))
}

/// Ein einzelnes Ereignis: (Tasten, Drücken?)
fn event(step: &Step) -> Option<(Vec<Key>, bool)> {
    Some((keys(step)?, step.action? == Action::Press))
}

/// "X drücken, (Pause), X loslassen" direkt hintereinander wird wieder ein Antippen.
fn join(steps: Vec<Step>) -> Vec<Step> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < steps.len() {
        match tap_at(&steps[i..]) {
            Some((tap, used)) => {
                out.push(tap);
                i += used;
            }
            None => {
                out.push(steps[i].clone());
                i += 1;
            }
        }
    }
    out
}

fn tap_at(steps: &[Step]) -> Option<(Step, usize)> {
    let mut pressed: Vec<Key> = Vec::new();
    let mut i = 0;
    while let Some((keys, true)) = steps.get(i).and_then(event) {
        pressed.extend(keys);
        i += 1;
    }
    if pressed.is_empty() || (pressed.len() > 1 && pressed.iter().any(|k| k.0)) {
        return None;
    }
    let delay = steps.get(i).and_then(|s| s.delay_ms);
    i += usize::from(delay.is_some());
    for key in pressed.iter().rev() {
        match steps.get(i).and_then(event) {
            Some((keys, false)) if keys.len() == 1 && keys[0] == *key => i += 1,
            _ => return None,
        }
    }
    let names: Vec<&str> = pressed.iter().map(|k| k.1.as_str()).collect();
    let mouse = pressed[0].0;
    let tap = Step {
        key: (!mouse).then(|| names.join("+")),
        click: mouse.then(|| names[0].to_string()),
        hold_ms: delay.filter(|ms| *ms != DEFAULT_HOLD_MS).map(|ms| ms.max(12)),
        ..Default::default()
    };
    Some((tap, i))
}

/// Entfernt den Schritt; bei einem einzelnen Drücken oder Loslassen auch sein Gegenstück.
pub fn remove_step(steps: &mut Vec<Step>, i: usize) {
    let Some((keys, down)) = event(&steps[i]) else {
        steps.remove(i);
        return;
    };
    let matches = |s: &Step| event(s).is_some_and(|(k, d)| k == keys && d != down);
    let partner = if down {
        steps[i + 1..].iter().position(matches).map(|p| i + 1 + p)
    } else {
        steps[..i].iter().rposition(matches)
    };
    steps.remove(i);
    if let Some(p) = partner {
        steps.remove(if p > i { p - 1 } else { p });
    }
}

/// Je Schritt: (ist davor etwas gedrückt, fehlt ihm das Gegenstück).
pub fn hold_state(steps: &[Step]) -> Vec<(bool, bool)> {
    let mut down: Vec<(Key, usize)> = Vec::new();
    let mut out = vec![(false, false); steps.len()];
    for (i, step) in steps.iter().enumerate() {
        out[i].0 = !down.is_empty();
        let Some((keys, press)) = event(step) else {
            continue;
        };
        for key in keys {
            if press {
                down.push((key, i));
            } else if let Some(p) = down.iter().rposition(|(k, _)| *k == key) {
                down.remove(p);
            } else {
                out[i].1 = true;
            }
        }
    }
    for (_, i) in down {
        out[i].1 = true;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tap(k: &str) -> Step {
        Step {
            key: Some(k.into()),
            ..Default::default()
        }
    }

    /// "f", "f@900", "+f" (drücken), "-f" (loslassen), "~50" (Pause)
    fn short(steps: &[Step]) -> Vec<String> {
        steps
            .iter()
            .map(|s| {
                let name = s.key.clone().or_else(|| s.click.clone());
                match (name, s.action, s.delay_ms, s.hold_ms) {
                    (Some(n), Some(Action::Press), ..) => format!("+{n}"),
                    (Some(n), Some(Action::Release), ..) => format!("-{n}"),
                    (Some(n), None, _, Some(h)) => format!("{n}@{h}"),
                    (Some(n), None, ..) => n,
                    (None, _, d, _) => format!("~{}", d.unwrap()),
                }
            })
            .collect()
    }

    /// Das Beispiel "s runter" hinter "f runter" und wieder zurück.
    #[test]
    fn press_moves_into_other_tap_and_back() {
        let start = [tap("f"), tap("s")];
        let moved = move_block(&start, 1, 0, 0, 1).unwrap();
        assert_eq!(short(&moved), ["+f", "+s", "~50", "-f", "-s"]);
        // "s runter" (Schritt 1) wieder vor "s loslassen" (Schritt 4)
        let back = move_block(&moved, 1, 0, 4, 0).unwrap();
        assert_eq!(short(&back), ["f", "s"]);
    }

    #[test]
    fn hold_time_of_the_target_survives() {
        let held = Step {
            hold_ms: Some(900),
            ..tap("f")
        };
        let moved = move_block(&[held, tap("s")], 1, 0, 0, 1).unwrap();
        assert_eq!(short(&moved), ["+f", "+s", "~900", "-f", "-s"]);
    }

    #[test]
    fn combo_keeps_hold_while_one_pair_is_left() {
        let steps = [tap("ctrl+tab"), tap("a")];
        // "ctrl loslassen" hinter das ganze "a"
        let moved = move_block(&steps, 0, 4, 2, 0).unwrap();
        assert_eq!(short(&moved), ["+ctrl", "tab", "a", "-ctrl"]);
    }

    #[test]
    fn release_cannot_pass_its_press() {
        let steps = [tap("f"), tap("f")];
        assert!(move_block(&steps, 0, 2, 0, 0).is_none(), "vor das eigene Drücken");
        assert!(move_block(&steps, 0, 2, 1, 1).is_none(), "über das nächste Drücken");
        assert!(move_block(&steps, 0, 1, 1, 0).is_none(), "Haltezeit");
        assert!(move_block(&steps, 0, 0, 0, 1).is_none(), "gleiche Stelle");
        let single = [
            single(&(false, "f".into()), Action::Press),
            single(&(false, "f".into()), Action::Release),
        ];
        assert!(move_step(&single, 1, 0).is_none());
    }

    #[test]
    fn pause_and_whole_steps_move() {
        let pause = Step {
            delay_ms: Some(300),
            ..Default::default()
        };
        let steps = [tap("a"), pause];
        assert_eq!(short(&move_step(&steps, 1, 0).unwrap()), ["~300", "a"]);
        // Pause mitten in das Antippen
        let inside = move_block(&steps, 1, 0, 0, 1).unwrap();
        assert_eq!(short(&inside), ["+a", "~300", "~50", "-a"]);
    }

    #[test]
    fn remove_takes_the_partner_and_state_marks_orphans() {
        let mut steps = move_block(&[tap("f"), tap("s")], 1, 0, 0, 1).unwrap();
        assert!(hold_state(&steps)[2].0, "Pause während gedrückt");
        remove_step(&mut steps, 1);
        assert_eq!(short(&steps), ["+f", "~50", "-f"]);
        remove_step(&mut steps, 2);
        assert_eq!(short(&steps), ["~50"]);
        let orphan = [single(&(false, "f".into()), Action::Release)];
        assert!(hold_state(&orphan)[0].1);
    }
}
