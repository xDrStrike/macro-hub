//! Geräte-Backends (HID++ und evdev) und die gemeinsame Auslöse-Logik für Makros.
use crate::engine::{self, Output};
use evdev::{EventType, KeyCode};
use hidpp::{find_device_by_name, Device};
use macro_hub_core::config::{self, Backend, Config, DeviceCfg, Macro, Mode};
use macro_hub_core::keys::{key_from_name, key_name};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    os::fd::AsRawFd,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc, Mutex, RwLock,
    },
    thread,
    time::Duration,
    time::Instant,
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
            let _ = dev.send(*gkey, 2, &[0]);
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
        .feature_index(0x8010)?
        .ok_or_else(|| io::Error::other("Feature GKEY nicht unterstützt"))?;
    let count = dev.call(gkey, 0, &[])?.first().copied().unwrap_or(0);
    dev.send(gkey, 2, &[1])?; // Software-Modus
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

/// Alle Eingabe-Knoten, deren Name passt (ein Gerät hat oft mehrere: Tastatur, Maus, ...).
/// Gesucht wird nur in sysfs. Eigene virtuelle Geräte ("macro-hub …") sind ausgenommen,
/// damit keine Rückkopplung entsteht.
pub fn find_input_nodes(name_part: &str) -> Vec<(PathBuf, String)> {
    let needle = name_part.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(PathBuf, String)> = fs::read_dir("/sys/class/input")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("event"))
        .filter_map(|e| {
            let name = fs::read_to_string(e.path().join("device/name"))
                .ok()?
                .trim()
                .to_string();
            Some((PathBuf::from("/dev/input").join(e.file_name()), name))
        })
        .filter(|(_, n)| !n.starts_with("macro-hub") && n.to_lowercase().contains(&needle))
        .collect();
    found.sort();
    found
}

/// Geöffnete Knoten eines Geräts, gemeinsam gelesen.
struct InputNodes(Vec<evdev::Device>);

impl InputNodes {
    /// Bewusst ohne grab(): Tasten wirken weiter wie gewohnt.
    fn open(name_part: &str) -> io::Result<(Self, String)> {
        let nodes = find_input_nodes(name_part);
        if nodes.is_empty() {
            let msg = format!("kein Eingabegerät mit '{name_part}' gefunden");
            return Err(io::Error::new(io::ErrorKind::NotFound, msg));
        }
        let devs = nodes
            .iter()
            .map(|(p, _)| evdev::Device::open(p))
            .collect::<io::Result<Vec<_>>>()?;
        let label = nodes
            .iter()
            .map(|(p, n)| format!("{n} ({})", p.display()))
            .collect::<Vec<_>>()
            .join(", ");
        Ok((Self(devs), label))
    }

    /// Wartet höchstens `timeout_ms` und liefert (Taste, gedrückt).
    fn poll_keys(&mut self, timeout_ms: i32) -> io::Result<Vec<(KeyCode, bool)>> {
        let mut fds: Vec<libc::pollfd> = self
            .0
            .iter()
            .map(|d| libc::pollfd {
                fd: d.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            })
            .collect();
        // SAFETY: `fds` ist ein gültiger Puffer der angegebenen Länge.
        if unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout_ms) } < 0 {
            let e = io::Error::last_os_error();
            return if e.kind() == io::ErrorKind::Interrupted {
                Ok(Vec::new())
            } else {
                Err(e)
            };
        }
        let mut keys = Vec::new();
        for (dev, fd) in self.0.iter_mut().zip(&fds) {
            if fd.revents == 0 {
                continue;
            }
            for ev in dev.fetch_events()? {
                // nur Drücken (1) und Loslassen (0), keine Wiederholungen
                if ev.event_type() == EventType::KEY && (0..=1).contains(&ev.value()) {
                    keys.push((KeyCode::new(ev.code()), ev.value() == 1));
                }
            }
        }
        Ok(keys)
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

/// "Taste drücken zum Erkennen": wartet auf die erste gedrückte Taste des Geräts.
/// Liefert `Ok(None)` bei Zeitablauf, Abbruch oder Esc. Linke und rechte Maustaste
/// werden ignoriert, weil man sie zum Bedienen der GUI braucht.
pub fn capture_button(
    name_part: String,
    timeout: Duration,
    cancel: Arc<AtomicBool>,
) -> Receiver<Result<Option<String>, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let run = || -> io::Result<Option<String>> {
            let (mut nodes, _) = InputNodes::open(&name_part)?;
            let end = Instant::now() + timeout;
            while Instant::now() < end && !cancel.load(Ordering::Relaxed) {
                for (code, pressed) in nodes.poll_keys(100)? {
                    if !pressed || code == KeyCode::BTN_LEFT || code == KeyCode::BTN_RIGHT {
                        continue;
                    }
                    if code == KeyCode::KEY_ESC {
                        return Ok(None);
                    }
                    let name = key_name(code);
                    if key_from_name(&name).is_ok() {
                        return Ok(Some(name));
                    }
                }
            }
            Ok(None)
        };
        let _ = tx.send(run().map_err(|e| e.to_string()));
    });
    rx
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
        .filter(|n| !n.is_empty() && !n.starts_with("macro-hub"))
        .collect();
    names.sort();
    names.dedup();
    names
}
