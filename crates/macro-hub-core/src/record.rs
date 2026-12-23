//! Aus aufgenommenen Tastenereignissen Makro-Schritte bauen.
use crate::config::{Action, Step, DEFAULT_HOLD_MS};
use evdev::KeyCode;

#[derive(Debug, Clone, Copy)]
pub struct Stroke {
    pub code: KeyCode,
    pub down: bool,
    /// Zeitpunkt in Millisekunden
    pub at_ms: u64,
}

impl Stroke {
    /// Drücken der linken Maustaste; sie dient auch zum Bedienen der Oberfläche.
    pub fn is_left_press(&self) -> bool {
        self.down && self.code == KeyCode::BTN_LEFT
    }
}

/// Name für `click`, falls `code` eine Maustaste ist.
fn button_name(code: KeyCode) -> Option<&'static str> {
    Some(match code {
        KeyCode::BTN_LEFT => "left",
        KeyCode::BTN_RIGHT => "right",
        KeyCode::BTN_MIDDLE => "middle",
        KeyCode::BTN_SIDE => "side",
        KeyCode::BTN_EXTRA => "extra",
        _ => return None,
    })
}

/// Ob `code` in eine Aufnahme gehört: Tasten und die fünf Maustasten.
pub fn is_recordable(code: KeyCode) -> bool {
    button_name(code).is_some() || format!("{code:?}").starts_with("KEY_")
}

/// Ob mindestens etwas gedrückt und alles wieder losgelassen wurde.
pub fn is_complete(strokes: &[Stroke]) -> bool {
    let mut down: Vec<KeyCode> = Vec::new();
    let mut any = false;
    for s in strokes {
        if s.down {
            any = true;
            down.push(s.code);
        } else {
            down.retain(|c| *c != s.code);
        }
    }
    any && down.is_empty()
}

/// Kürzer hält der Daemon keine Taste.
const HOLD_MIN_MS: u64 = 12;
/// Kürzere Lücken werden nicht als Pause übernommen.
const DELAY_FROM_MS: u64 = 30;
fn is_modifier(code: KeyCode) -> bool {
    [
        KeyCode::KEY_LEFTCTRL,
        KeyCode::KEY_RIGHTCTRL,
        KeyCode::KEY_LEFTSHIFT,
        KeyCode::KEY_RIGHTSHIFT,
        KeyCode::KEY_LEFTALT,
        KeyCode::KEY_RIGHTALT,
        KeyCode::KEY_LEFTMETA,
        KeyCode::KEY_RIGHTMETA,
    ]
    .contains(&code)
}

/// Name, wie ihn `parse_combo` wieder liest.
fn combo_name(code: KeyCode) -> String {
    match code {
        KeyCode::KEY_LEFTCTRL => "ctrl".into(),
        KeyCode::KEY_LEFTSHIFT => "shift".into(),
        KeyCode::KEY_LEFTALT => "alt".into(),
        KeyCode::KEY_RIGHTALT => "altgr".into(),
        KeyCode::KEY_LEFTMETA => "super".into(),
        other => format!("{other:?}").trim_start_matches("KEY_").to_lowercase(),
    }
}

fn round10(ms: u64) -> u64 {
    (ms + 5) / 10 * 10
}

struct Held {
    code: KeyCode,
    since: u64,
    /// Index des Schritts; `None` bei einem noch unbenutzten Modifier
    step: Option<usize>,
    used: bool,
}

/// Aufeinanderfolgende Tasten werden Antippen; Modifier davor gehören dazu ("ctrl+c").
/// Überschneiden sich zwei normale Tasten, wird jedes Drücken und Loslassen einzeln übernommen.
/// Mit `with_times` werden auch Pausen und Haltezeiten übernommen.
pub fn to_steps(strokes: &[Stroke], with_times: bool) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut last_release = None;
    for group in groups(strokes) {
        if overlaps(&group) {
            exact(&mut steps, &group, last_release, with_times);
        } else {
            taps(&mut steps, &group, last_release, with_times);
        }
        last_release = group.iter().rev().find(|s| !s.down).map(|s| s.at_ms).or(last_release);
    }
    steps
}

/// Abschnitte, in denen durchgehend mindestens eine Taste gedrückt ist. Doppeltes Drücken und
/// Loslassen ohne Drücken (vor Beginn der Aufnahme) fällt weg.
fn groups(strokes: &[Stroke]) -> Vec<Vec<Stroke>> {
    let mut out = Vec::new();
    let mut group = Vec::new();
    let mut down: Vec<KeyCode> = Vec::new();
    for s in strokes {
        if s.down == down.contains(&s.code) {
            continue;
        }
        if s.down {
            down.push(s.code);
        } else {
            down.retain(|c| *c != s.code);
        }
        group.push(*s);
        if down.is_empty() {
            out.push(std::mem::take(&mut group));
        }
    }
    if !group.is_empty() {
        out.push(group);
    }
    out
}

fn overlaps(group: &[Stroke]) -> bool {
    // "click" kann keine Modifier enthalten, also wird z. B. Strg+Klick einzeln übernommen.
    if group.iter().any(|s| button_name(s.code).is_some()) && group.iter().any(|s| s.code != group[0].code) {
        return true;
    }
    let mut down = 0;
    group.iter().filter(|s| !is_modifier(s.code)).any(|s| {
        down += if s.down { 1 } else { -1 };
        down > 1
    })
}

fn exact(steps: &mut Vec<Step>, group: &[Stroke], last_release: Option<u64>, with_times: bool) {
    let mut last = last_release;
    let mut pressing = false;
    for s in group {
        pause(steps, last, s.at_ms, with_times);
        // Ohne Zeiten bleibt das Gedrückte so lange unten wie bei einem Antippen.
        if !with_times && pressing && !s.down {
            steps.push(Step {
                delay_ms: Some(DEFAULT_HOLD_MS),
                ..Default::default()
            });
        }
        pressing = s.down;
        let action = if s.down { Action::Press } else { Action::Release };
        let step = match button_name(s.code) {
            Some(button) => click_step(button),
            None => key_step(&[combo_name(s.code)]),
        };
        steps.push(Step {
            action: Some(action),
            ..step
        });
        last = Some(s.at_ms);
    }
}

fn taps(steps: &mut Vec<Step>, group: &[Stroke], mut last_release: Option<u64>, with_times: bool) {
    let mut held: Vec<Held> = Vec::new();
    for s in group {
        if s.down {
            if is_modifier(s.code) {
                held.push(Held {
                    code: s.code,
                    since: s.at_ms,
                    step: None,
                    used: false,
                });
                continue;
            }
            pause(steps, last_release, s.at_ms, with_times);
            let mut names: Vec<String> = Vec::new();
            for h in held.iter_mut().filter(|h| is_modifier(h.code)) {
                h.used = true;
                names.push(combo_name(h.code));
            }
            names.push(combo_name(s.code));
            steps.push(match button_name(s.code) {
                Some(button) => click_step(button),
                None => key_step(&names),
            });
            held.push(Held {
                code: s.code,
                since: s.at_ms,
                step: Some(steps.len() - 1),
                used: true,
            });
        } else {
            let Some(pos) = held.iter().position(|h| h.code == s.code) else {
                continue;
            };
            let key = held.remove(pos);
            let step = match key.step {
                Some(i) => i,
                None if key.used => continue,
                None => {
                    pause(steps, last_release, key.since, with_times);
                    let mut names: Vec<String> = held.iter().map(|h| combo_name(h.code)).collect();
                    held.iter_mut().for_each(|h| h.used = true);
                    names.push(combo_name(key.code));
                    steps.push(key_step(&names));
                    steps.len() - 1
                }
            };
            if with_times {
                let hold = round10(s.at_ms.saturating_sub(key.since)).max(HOLD_MIN_MS);
                // Der Standardwert wird nicht gespeichert.
                steps[step].hold_ms = (hold != DEFAULT_HOLD_MS).then_some(hold);
            }
            last_release = Some(s.at_ms);
        }
    }
}

fn click_step(button: &str) -> Step {
    Step {
        click: Some(button.into()),
        ..Default::default()
    }
}

fn key_step(names: &[String]) -> Step {
    Step {
        key: Some(names.join("+")),
        ..Default::default()
    }
}

fn pause(steps: &mut Vec<Step>, last_release: Option<u64>, now: u64, with_times: bool) {
    let Some(last) = last_release else { return };
    let gap = now.saturating_sub(last);
    if with_times && gap >= DELAY_FROM_MS {
        steps.push(Step {
            delay_ms: Some(round10(gap)),
            ..Default::default()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::parse_combo;
    use KeyCode as K;

    fn run(events: &[(KeyCode, bool, u64)], with_times: bool) -> Vec<Step> {
        let strokes: Vec<Stroke> = events
            .iter()
            .map(|&(code, down, at_ms)| Stroke { code, down, at_ms })
            .collect();
        to_steps(&strokes, with_times)
    }

    /// "a", "ctrl+c", "~500" (Pause), "f@900" (gehalten)
    /// "+w" drücken, "-w" loslassen
    fn short(steps: &[Step]) -> Vec<String> {
        steps
            .iter()
            .map(|s| match (&s.key, s.delay_ms, s.hold_ms) {
                (Some(k), ..) if s.action == Some(Action::Press) => format!("+{k}"),
                (Some(k), ..) if s.action == Some(Action::Release) => format!("-{k}"),
                (Some(k), _, Some(h)) => format!("{k}@{h}"),
                (Some(k), _, None) => k.clone(),
                (None, d, _) => format!("~{}", d.unwrap()),
            })
            .collect()
    }

    #[test]
    fn held_modifier_applies_to_each_key() {
        let r = run(
            &[
                (K::KEY_LEFTCTRL, true, 0),
                (K::KEY_C, true, 50),
                (K::KEY_C, false, 100),
                (K::KEY_V, true, 600),
                (K::KEY_V, false, 650),
                (K::KEY_LEFTCTRL, false, 700),
            ],
            true,
        );
        assert_eq!(short(&r), ["ctrl+c", "~500", "ctrl+v"]);
    }

    #[test]
    fn modifier_alone_and_release_without_press() {
        let r = run(
            &[
                (K::KEY_ENTER, false, 0),
                (K::KEY_LEFTSHIFT, true, 10),
                (K::KEY_LEFTSHIFT, false, 60),
            ],
            true,
        );
        assert_eq!(short(&r), ["shift"]);
    }

    #[test]
    fn keys_one_after_another_stay_taps() {
        let events = [
            (K::KEY_A, true, 0),
            (K::KEY_A, false, 60),
            (K::KEY_F, true, 360),
            (K::KEY_F, false, 1264),
        ];
        assert_eq!(short(&run(&events, true)), ["a@60", "~300", "f@900"]);
        assert_eq!(short(&run(&events, false)), ["a", "f"]);
    }

    #[test]
    fn keys_held_together_are_recorded_exactly() {
        let events = [
            (K::KEY_W, true, 0),
            (K::KEY_S, true, 10),
            (K::KEY_W, false, 60),
            (K::KEY_S, false, 70),
            (K::KEY_A, true, 370),
            (K::KEY_A, false, 420),
        ];
        assert_eq!(short(&run(&events, true)), ["+w", "+s", "~50", "-w", "-s", "~300", "a"]);
        assert_eq!(short(&run(&events, false)), ["+w", "+s", "~50", "-w", "-s", "a"]);
    }

    #[test]
    fn mouse_buttons_are_recorded() {
        let click = [(K::BTN_LEFT, true, 0), (K::BTN_LEFT, false, 80)];
        let steps = run(&click, true);
        assert_eq!(steps.len(), 1);
        assert_eq!((steps[0].click.as_deref(), steps[0].hold_ms), (Some("left"), Some(80)));

        let ctrl_click = [
            (K::KEY_LEFTCTRL, true, 0),
            (K::BTN_RIGHT, true, 10),
            (K::BTN_RIGHT, false, 20),
            (K::KEY_LEFTCTRL, false, 30),
        ];
        let steps = run(&ctrl_click, false);
        assert_eq!(steps[1].click.as_deref(), Some("right"));
        assert_eq!(steps[1].action, Some(Action::Press));
        assert!(steps.iter().all(|s| s.key.as_deref() != Some("ctrl+right")));
    }

    #[test]
    fn complete_means_pressed_and_released() {
        let stroke = |down| Stroke {
            code: K::KEY_A,
            down,
            at_ms: 0,
        };
        assert!(!is_complete(&[]));
        assert!(!is_complete(&[stroke(false)]));
        assert!(!is_complete(&[stroke(true)]));
        assert!(is_complete(&[stroke(true), stroke(false)]));
    }

    #[test]
    fn every_recorded_name_can_be_played_back() {
        for code in 1..=248u16 {
            let name = combo_name(KeyCode(code));
            if format!("{:?}", KeyCode(code)).starts_with("KEY_") {
                assert_eq!(parse_combo(&name), Ok(vec![KeyCode(code)]), "{name}");
            }
        }
    }
}
