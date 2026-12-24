//! Gemeinsame Auslöse-Logik für Makros.
use crate::engine;
use crate::shared::Shared;
use macro_hub_core::config::{Macro, Mode};
use macro_hub_core::i18n::tf;
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
};

struct Running {
    mode: Mode,
    stop: Arc<AtomicBool>,
    active: Arc<AtomicBool>,
}

/// Auslöser eines Geräts: merkt sich laufende Makros pro Taste.
#[derive(Default)]
pub struct Triggers {
    running: HashMap<String, Running>,
}

impl Triggers {
    pub fn handle(&mut self, shared: &Arc<Shared>, alias: &str, button: &str, pressed: bool) {
        let m: Option<Macro> = shared.cfg.read().unwrap().bound_macro(alias, button).cloned();
        let Some(m) = m else { return };
        if pressed {
            self.press(shared, button, m);
        } else if m.mode == Mode::WhileHeld {
            if let Some(r) = self.running.get(button) {
                r.stop.store(true, Ordering::Relaxed);
            }
        }
    }

    /// Nach Verbindungsverlust fehlt das Loslassen: "solange gehalten"-Makros stoppen.
    /// Mit `all` (Gerät entfernt) werden auch umgeschaltete Makros beendet.
    pub fn stop_held(&mut self, all: bool) {
        for r in self.running.values().filter(|r| all || r.mode == Mode::WhileHeld) {
            r.stop.store(true, Ordering::Relaxed);
        }
    }

    fn press(&mut self, shared: &Arc<Shared>, button: &str, m: Macro) {
        if let Some(r) = self.running.get(button) {
            if r.active.load(Ordering::Relaxed) {
                if m.mode == Mode::Toggle {
                    r.stop.store(true, Ordering::Relaxed);
                }
                return; // läuft schon
            }
        }
        let stop = Arc::new(AtomicBool::new(false));
        let active = Arc::new(AtomicBool::new(true));
        self.running.insert(
            button.to_string(),
            Running {
                mode: m.mode,
                stop: stop.clone(),
                active: active.clone(),
            },
        );
        let out = shared.out.clone();
        thread::spawn(move || {
            // Gedrücktes bleibt über Wiederholungen hinweg unten und wird am Ende losgelassen.
            let mut held = engine::Held::new();
            loop {
                if let Err(e) = engine::run_steps(&m.steps, &out, &stop, &mut held) {
                    eprintln!("{}", tf("log.macro_error", &[("error", &e)]));
                    break;
                }
                if m.mode == Mode::Once || stop.load(Ordering::Relaxed) {
                    break;
                }
            }
            engine::release_held(&mut held, &out);
            active.store(false, Ordering::Relaxed);
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::engine::Recorder;
    use macro_hub_core::{config, keys::parse_combo};
    use std::{
        sync::Mutex,
        time::{Duration, Instant},
    };

    // Nie spawn_missing/reload_into: die würden echte Geräte bzw. die echte Konfiguration öffnen.

    /// G1 einmal, G2 solange gehalten, G3 umschalten; G4 ist frei.
    pub(crate) fn setup() -> (Arc<Shared>, Arc<Mutex<Recorder>>) {
        let cfg = config::parse(
            r#"
[macros.einmal]
steps = [ { key = "a" }, { delay_ms = 200 } ]
[macros.halten]
mode = "while_held"
steps = [ { key = "b" }, { delay_ms = 5 } ]
[macros.schalter]
mode = "toggle"
steps = [ { key = "c" }, { delay_ms = 5 } ]
[bindings.g915]
G1 = "einmal"
G2 = "halten"
G3 = "schalter"
"#,
        )
        .unwrap();
        let rec = Arc::new(Mutex::new(Recorder::default()));
        (Shared::new(cfg, rec.clone()), rec)
    }

    pub(crate) fn until(cond: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !cond() {
            assert!(Instant::now() < end, "Zeitüberschreitung");
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn active(t: &Triggers, button: &str) -> bool {
        t.running[button].active.load(Ordering::Relaxed)
    }

    pub(crate) fn presses(rec: &Mutex<Recorder>, key: &str) -> usize {
        let code = parse_combo(key).unwrap()[0];
        let rec = rec.lock().unwrap();
        rec.events.iter().filter(|e| e.1 == code && e.2).count()
    }

    #[test]
    fn once_runs_once_and_ignores_release_and_repress() {
        let (shared, rec) = setup();
        let mut t = Triggers::default();
        t.handle(&shared, "g915", "G1", true);
        t.handle(&shared, "g915", "G1", false);
        t.handle(&shared, "g915", "G1", true);
        until(|| !active(&t, "G1"));
        assert_eq!(presses(&rec, "a"), 1);
    }

    #[test]
    fn while_held_stops_on_release() {
        let (shared, rec) = setup();
        let mut t = Triggers::default();
        t.handle(&shared, "g915", "G2", true);
        until(|| presses(&rec, "b") >= 2);
        t.handle(&shared, "g915", "G2", false);
        until(|| !active(&t, "G2"));
        t.stop_held(true);
    }

    #[test]
    fn toggle_stops_on_second_press() {
        let (shared, rec) = setup();
        let mut t = Triggers::default();
        t.handle(&shared, "g915", "G3", true);
        t.handle(&shared, "g915", "G3", false);
        until(|| presses(&rec, "c") >= 2);
        assert!(active(&t, "G3"));
        t.handle(&shared, "g915", "G3", true);
        until(|| !active(&t, "G3"));
        t.stop_held(true);
    }

    #[test]
    fn stop_held_spares_toggles_unless_all() {
        let (shared, rec) = setup();
        let mut t = Triggers::default();
        t.handle(&shared, "g915", "G2", true);
        t.handle(&shared, "g915", "G3", true);
        t.stop_held(false);
        until(|| !active(&t, "G2"));
        let n = presses(&rec, "c");
        until(|| presses(&rec, "c") > n + 1);
        t.stop_held(true);
        until(|| !active(&t, "G3"));
    }

    #[test]
    fn unbound_button_does_nothing() {
        let (shared, rec) = setup();
        let mut t = Triggers::default();
        t.handle(&shared, "g915", "G4", true);
        t.handle(&shared, "nix", "G1", true);
        assert!(t.running.is_empty());
        assert!(rec.lock().unwrap().events.is_empty());
    }

    /// Hält einen vermuteten Fehler fest: ohne Bindung wird das Loslassen ignoriert.
    #[test]
    fn unbinding_while_held_keeps_the_loop_running() {
        let (shared, rec) = setup();
        let mut t = Triggers::default();
        t.handle(&shared, "g915", "G2", true);
        shared.cfg.write().unwrap().bindings.clear();
        t.handle(&shared, "g915", "G2", false);
        let n = presses(&rec, "b");
        until(|| presses(&rec, "b") > n + 1);
        assert!(active(&t, "G2"));
        t.stop_held(true);
        until(|| !active(&t, "G2"));
    }

    #[test]
    fn stopping_releases_keys_left_down() {
        let cfg = config::parse(
            r#"
[macros.halten]
mode = "while_held"
steps = [ { key = "w", action = "press" }, { delay_ms = 5 } ]
[bindings.g915]
G2 = "halten"
"#,
        )
        .unwrap();
        let rec = Arc::new(Mutex::new(Recorder::default()));
        let shared = Shared::new(cfg, rec.clone());
        let mut t = Triggers::default();
        t.handle(&shared, "g915", "G2", true);
        until(|| presses(&rec, "w") >= 2);
        t.handle(&shared, "g915", "G2", false);
        until(|| !active(&t, "G2"));
        let last = *rec.lock().unwrap().events.last().unwrap();
        assert!(!last.2, "w blieb gedrückt");
    }
}
