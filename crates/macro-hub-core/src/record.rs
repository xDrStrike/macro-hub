//! Aus aufgenommenen Tastenereignissen Makro-Schritte bauen.
use crate::config::{Step, DEFAULT_HOLD_MS};
use evdev::KeyCode;

#[derive(Debug, Clone, Copy)]
pub struct Stroke {
    pub code: KeyCode,
    pub down: bool,
    /// Zeitpunkt in Millisekunden
    pub at_ms: u64,
}

#[derive(Debug, Default)]
pub struct Recorded {
    pub steps: Vec<Step>,
    /// Zwei Tasten waren deutlich gleichzeitig gedrückt; das kann ein Makro nicht abbilden.
    pub overlapped: bool,
}

/// Kürzer hält der Daemon keine Taste.
const HOLD_MIN_MS: u64 = 12;
/// Kürzere Lücken werden nicht als Pause übernommen.
const DELAY_FROM_MS: u64 = 30;
/// Ab so langer gemeinsamer Zeit ist es mehr als schnelles Tippen.
const OVERLAP_FROM_MS: u64 = 200;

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

/// Jede normale Taste wird ein Schritt samt gehaltener Modifier; ein Modifier allein zählt, wenn er
/// unbenutzt losgelassen wird. Mit `with_times` werden Lücken zu Pausen und die Haltezeit zu `hold_ms`.
pub fn to_steps(strokes: &[Stroke], with_times: bool) -> Recorded {
    let mut out = Recorded::default();
    let mut held: Vec<Held> = Vec::new();
    let mut last_release: Option<u64> = None;
    for s in strokes {
        if s.down {
            if held.iter().any(|h| h.code == s.code) {
                continue;
            }
            if is_modifier(s.code) {
                held.push(Held {
                    code: s.code,
                    since: s.at_ms,
                    step: None,
                    used: false,
                });
                continue;
            }
            let others_down = held.iter().any(|h| !is_modifier(h.code));
            if !others_down {
                pause(&mut out.steps, last_release, s.at_ms, with_times);
            }
            let mut names: Vec<String> = Vec::new();
            for h in held.iter_mut().filter(|h| is_modifier(h.code)) {
                h.used = true;
                names.push(combo_name(h.code));
            }
            names.push(combo_name(s.code));
            out.steps.push(key_step(&names));
            held.push(Held {
                code: s.code,
                since: s.at_ms,
                step: Some(out.steps.len() - 1),
                used: true,
            });
        } else {
            let Some(pos) = held.iter().position(|h| h.code == s.code) else {
                continue; // Drücken vor Beginn der Aufnahme
            };
            let key = held.remove(pos);
            let step = match key.step {
                Some(i) => i,
                None if key.used => {
                    continue;
                }
                None => {
                    pause(&mut out.steps, last_release, key.since, with_times);
                    let mut names: Vec<String> = held.iter().map(|h| combo_name(h.code)).collect();
                    held.iter_mut().for_each(|h| h.used = true);
                    names.push(combo_name(key.code));
                    out.steps.push(key_step(&names));
                    out.steps.len() - 1
                }
            };
            let duration = s.at_ms.saturating_sub(key.since);
            if with_times {
                let hold = round10(duration).max(HOLD_MIN_MS);
                // Der Standardwert wird nicht gespeichert.
                out.steps[step].hold_ms = (hold != DEFAULT_HOLD_MS).then_some(hold);
            }
            out.overlapped |= held.iter().any(|h| {
                !is_modifier(h.code)
                    && !is_modifier(key.code)
                    && s.at_ms >= h.since + OVERLAP_FROM_MS
                    && h.since > key.since
            });
            last_release = Some(s.at_ms);
        }
    }
    out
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

    fn run(events: &[(KeyCode, bool, u64)], with_times: bool) -> Recorded {
        let strokes: Vec<Stroke> = events
            .iter()
            .map(|&(code, down, at_ms)| Stroke { code, down, at_ms })
            .collect();
        to_steps(&strokes, with_times)
    }

    /// "a", "ctrl+c", "~500" (Pause), "f@900" (gehalten)
    fn short(r: &Recorded) -> Vec<String> {
        r.steps
            .iter()
            .map(|s| match (&s.key, s.delay_ms, s.hold_ms) {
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
    fn rollover_is_two_keys_and_hold_is_kept() {
        let fast = [
            (K::KEY_A, true, 0),
            (K::KEY_B, true, 40),
            (K::KEY_A, false, 60),
            (K::KEY_B, false, 100),
            (K::KEY_F, true, 400),
            (K::KEY_F, false, 1304),
        ];
        let r = run(&fast, true);
        assert_eq!(short(&r), ["a@60", "b@60", "~300", "f@900"]);
        assert!(!r.overlapped);
        assert_eq!(short(&run(&fast, false)), ["a", "b", "f"]);
    }

    #[test]
    fn real_overlap_is_reported() {
        let r = run(
            &[
                (K::KEY_W, true, 0),
                (K::KEY_E, true, 500),
                (K::KEY_W, false, 900),
                (K::KEY_E, false, 950),
            ],
            true,
        );
        assert!(r.overlapped);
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
