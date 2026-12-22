//! Geräte-Backends (HID++ und evdev) und die gemeinsame Auslöse-Logik für Makros.
use crate::engine::{self, OutputSink};
use hidpp::{decode_gkey_report, find_device_by_name, Device, FEATURE_GKEY};
use macro_hub_core::config::{self, Backend, Config, DeviceCfg, Macro, Mode};
use macro_hub_core::input::InputNodes;
use macro_hub_core::keys::key_name;
use std::{
    collections::{HashMap, HashSet},
    io,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, RwLock,
    },
    thread,
    time::Duration,
};

/// Zustand, den alle Geräte-Threads teilen.
pub struct Shared {
    pub cfg: RwLock<Config>,
    pub out: Arc<Mutex<dyn OutputSink>>,
    /// HID++-Geräte mit aktivem Software-Modus (Kurzname -> Gerät, G-Tasten-Feature-Index)
    pub shutdown: Mutex<HashMap<String, (Device, u8)>>,
    started: Mutex<HashSet<String>>,
}

impl Shared {
    pub fn new(cfg: Config, out: Arc<Mutex<dyn OutputSink>>) -> Arc<Self> {
        Arc::new(Self {
            cfg: RwLock::new(cfg),
            out,
            shutdown: Mutex::new(HashMap::new()),
            started: Mutex::new(HashSet::new()),
        })
    }

    /// G-Tasten wieder freigeben (Software-Modus aus) – bei Beenden des Daemons.
    pub fn release_all(&self) {
        for (dev, gkey) in self.shutdown.lock().unwrap().iter_mut().map(|(_, v)| v) {
            let _ = dev.set_gkey_software_mode(*gkey, false);
        }
    }
}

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
        let m: Option<Macro> = {
            let cfg = shared.cfg.read().unwrap();
            cfg.bindings
                .get(alias)
                .and_then(|b| b.get(button))
                .and_then(|n| cfg.macros.get(n))
                .cloned()
        };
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
            loop {
                if let Err(e) = engine::run_steps(&m.steps, &out, &stop) {
                    eprintln!("Makro-Fehler: {e}");
                    break;
                }
                if m.mode == Mode::Once || stop.load(Ordering::Relaxed) {
                    break;
                }
            }
            active.store(false, Ordering::Relaxed);
        });
    }
}

/// Startet für jedes konfigurierte Gerät, das noch keinen Thread hat, einen Thread.
pub fn spawn_missing(shared: &Arc<Shared>) {
    let devices: Vec<(String, DeviceCfg)> = shared
        .cfg
        .read()
        .unwrap()
        .devices
        .iter()
        .map(|(a, d)| (a.clone(), d.clone()))
        .collect();
    for (alias, d) in devices {
        if !shared.started.lock().unwrap().insert(alias.clone()) {
            continue;
        }
        let shared = shared.clone();
        let backend = d.backend;
        thread::spawn(move || {
            match backend {
                Backend::Hidpp => run_device(&alias, &shared, hidpp_session),
                Backend::Evdev => run_device(&alias, &shared, evdev_session),
            }
            shared.started.lock().unwrap().remove(&alias);
        });
    }
}

type Session = fn(&str, &DeviceCfg, &Arc<Shared>, &mut Triggers) -> io::Result<()>;

/// Verbindungsschleife eines Geräts: bei Verlust nach 3 s neu versuchen,
/// endet, sobald das Gerät aus der Konfiguration verschwindet oder sein Backend wechselt.
fn run_device(alias: &str, shared: &Arc<Shared>, session: Session) {
    let mut triggers = Triggers::default();
    let mut last_err = String::new();
    let own_backend = shared.cfg.read().unwrap().devices.get(alias).map(|d| d.backend);
    loop {
        let dev = shared.cfg.read().unwrap().devices.get(alias).cloned();
        let Some(dev) = dev.filter(|d| Some(d.backend) == own_backend) else {
            triggers.stop_held(true);
            return;
        };
        match session(alias, &dev, shared, &mut triggers) {
            Ok(()) => last_err.clear(),
            Err(e) => {
                let msg = e.to_string();
                if msg != last_err {
                    eprintln!("[{alias}] {msg} – neuer Versuch alle 3 s");
                    last_err = msg;
                }
            }
        }
        triggers.stop_held(false);
        shared.shutdown.lock().unwrap().remove(alias);
        thread::sleep(Duration::from_secs(3));
    }
}

fn hidpp_session(alias: &str, dcfg: &DeviceCfg, shared: &Arc<Shared>, triggers: &mut Triggers) -> io::Result<()> {
    let mut dev = find_device_by_name(&dcfg.match_name)?;
    let gkey = dev
        .feature_index(FEATURE_GKEY)?
        .ok_or_else(|| io::Error::other("Feature GKEY nicht unterstützt"))?;
    let count = dev.gkey_count(gkey)?;
    dev.set_gkey_software_mode(gkey, true)?;
    shared
        .shutdown
        .lock()
        .unwrap()
        .insert(alias.to_string(), (dev.try_clone()?, gkey));
    println!(
        "[{alias}] Verbunden: {} (Index {}), {count} G-Tasten aktiv",
        dev.path.display(),
        dev.index
    );

    let debug = std::env::var_os("MACROHUB_DEBUG").is_some();
    let mut prev = 0u32;
    loop {
        let r = dev.read_report()?;
        let Some(mask) = decode_gkey_report(&r, dev.index, gkey) else {
            continue;
        };
        if debug {
            eprintln!("[{alias}] gkey-report {:02x?}", &r[..8]);
        }
        let (pressed, released) = (mask & !prev, prev & !mask);
        prev = mask;
        for i in 0..32u32 {
            let bit = 1u32 << i;
            let name = format!("G{}", i + 1);
            if pressed & bit != 0 {
                triggers.handle(shared, alias, &name, true);
            }
            if released & bit != 0 {
                triggers.handle(shared, alias, &name, false);
            }
        }
    }
}

fn evdev_session(alias: &str, dcfg: &DeviceCfg, shared: &Arc<Shared>, triggers: &mut Triggers) -> io::Result<()> {
    let (mut nodes, label) = InputNodes::open(&dcfg.match_name)?;
    println!("[{alias}] Verbunden: {label}");
    loop {
        for (code, pressed) in nodes.poll_keys(500)? {
            triggers.handle(shared, alias, &key_name(code), pressed);
        }
        // Gerät entfernt oder anders eingestellt: neu verbinden.
        let current = shared
            .cfg
            .read()
            .unwrap()
            .devices
            .get(alias)
            .map(|d| (d.backend, d.match_name.clone()));
        if current != Some((dcfg.backend, dcfg.match_name.clone())) {
            return Ok(());
        }
    }
}

/// Wie `config::load`, aber nur die Bibliothek aus der Datei in den gemeinsamen Zustand übernehmen.
pub fn reload_into(shared: &Arc<Shared>) -> Result<usize, String> {
    let cfg = config::load()?;
    let n = cfg.macros.len();
    *shared.cfg.write().unwrap() = cfg;
    spawn_missing(shared);
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Recorder;
    use macro_hub_core::keys::parse_combo;
    use std::time::Instant;

    // Nie spawn_missing/reload_into: die würden echte Geräte bzw. die echte Konfiguration öffnen.

    /// G1 einmal, G2 solange gehalten, G3 umschalten; G4 ist frei.
    fn setup() -> (Arc<Shared>, Arc<Mutex<Recorder>>) {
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

    fn until(cond: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !cond() {
            assert!(Instant::now() < end, "Zeitüberschreitung");
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn active(t: &Triggers, button: &str) -> bool {
        t.running[button].active.load(Ordering::Relaxed)
    }

    fn presses(rec: &Mutex<Recorder>, key: &str) -> usize {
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
}
