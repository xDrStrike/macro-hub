//! Geräte-Backends (HID++ und evdev) und die gemeinsame Auslöse-Logik für Makros.
use crate::config::{self, Backend, Config, DeviceCfg, Macro, Mode};
use crate::engine::{self, Output};
use crate::keys::key_name;
use evdev::{EventType, KeyCode};
use hidpp::{find_device_by_name, Device};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::PathBuf,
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
    pub out: Arc<Mutex<Output>>,
    /// HID++-Geräte mit aktivem Software-Modus (Kurzname -> Gerät, G-Tasten-Feature-Index)
    pub shutdown: Mutex<HashMap<String, (Device, u8)>>,
    started: Mutex<HashSet<String>>,
}

impl Shared {
    pub fn new(cfg: Config, out: Arc<Mutex<Output>>) -> Arc<Self> {
        Arc::new(Self { cfg: RwLock::new(cfg), out, shutdown: Mutex::new(HashMap::new()), started: Mutex::new(HashSet::new()) })
    }

    /// G-Tasten wieder freigeben (Software-Modus aus) – bei Beenden des Daemons.
    pub fn release_all(&self) {
        for (dev, gkey) in self.shutdown.lock().unwrap().iter_mut().map(|(_, v)| v) {
            let _ = dev.send(*gkey, 2, &[0]);
        }
    }
}

struct Running {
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
            cfg.bindings.get(alias).and_then(|b| b.get(button)).and_then(|n| cfg.macros.get(n)).cloned()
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
        self.running.insert(button.to_string(), Running { stop: stop.clone(), active: active.clone() });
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
    let devices: Vec<(String, DeviceCfg)> =
        shared.cfg.read().unwrap().devices.iter().map(|(a, d)| (a.clone(), d.clone())).collect();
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
        let Some(dev) = dev.filter(|d| Some(d.backend) == own_backend) else { return };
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
        shared.shutdown.lock().unwrap().remove(alias);
        thread::sleep(Duration::from_secs(3));
    }
}

fn hidpp_session(alias: &str, dcfg: &DeviceCfg, shared: &Arc<Shared>, triggers: &mut Triggers) -> io::Result<()> {
    let mut dev = find_device_by_name(&dcfg.match_name)?;
    let gkey = dev.feature_index(0x8010)?.ok_or_else(|| io::Error::other("Feature GKEY nicht unterstützt"))?;
    let count = dev.call(gkey, 0, &[])?.first().copied().unwrap_or(0);
    dev.send(gkey, 2, &[1])?; // Software-Modus
    shared.shutdown.lock().unwrap().insert(alias.to_string(), (dev.try_clone()?, gkey));
    println!("[{alias}] Verbunden: {} (Index {}), {count} G-Tasten aktiv", dev.path.display(), dev.index);

    let debug = std::env::var_os("G915_DEBUG").is_some();
    let mut prev = 0u32;
    loop {
        let r = dev.read_report()?;
        if r.len() < 8 || r[0] != 0x11 || r[1] != dev.index || r[2] != gkey || r[3] >> 4 != 0 {
            continue;
        }
        if debug {
            eprintln!("[{alias}] gkey-report {:02x?}", &r[..8]);
        }
        let mask = u32::from_le_bytes([r[4], r[5], r[6], r[7]]);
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

/// Sucht einen Eingabe-Knoten über seinen Namen in sysfs. Es werden keine Geräte geöffnet.
/// Eigene virtuelle Geräte ("g915-hub …") sind ausgenommen, damit keine Rückkopplung entsteht.
pub fn find_input_node(name_part: &str) -> Option<(PathBuf, String)> {
    let needle = name_part.to_lowercase();
    let mut found: Vec<(PathBuf, String)> = fs::read_dir("/sys/class/input")
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("event"))
        .filter_map(|e| {
            let name = fs::read_to_string(e.path().join("device/name")).ok()?.trim().to_string();
            Some((PathBuf::from("/dev/input").join(e.file_name()), name))
        })
        .filter(|(_, n)| !n.starts_with("g915-hub") && n.to_lowercase().contains(&needle))
        .collect();
    found.sort();
    found.into_iter().next()
}

fn evdev_session(alias: &str, dcfg: &DeviceCfg, shared: &Arc<Shared>, triggers: &mut Triggers) -> io::Result<()> {
    let (path, name) = find_input_node(&dcfg.match_name)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("kein Eingabegerät mit '{}' gefunden", dcfg.match_name)))?;
    let mut dev = evdev::Device::open(&path)?; // bewusst ohne grab(): Tasten wirken weiter wie gewohnt
    println!("[{alias}] Verbunden: {name} ({})", path.display());
    loop {
        for ev in dev.fetch_events()? {
            if ev.event_type() != EventType::KEY || ev.value() > 1 {
                continue; // nur Drücken (1) und Loslassen (0), keine Wiederholungen
            }
            let button = key_name(KeyCode::new(ev.code()));
            triggers.handle(shared, alias, &button, ev.value() == 1);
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

/// Namen aller Eingabegeräte (nur aus sysfs gelesen, es wird nichts geöffnet).
pub fn list_input_names() -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir("/sys/class/input")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("event"))
        .filter_map(|e| fs::read_to_string(e.path().join("device/name")).ok())
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty() && !n.starts_with("g915-hub"))
        .collect();
    names.sort();
    names.dedup();
    names
}
