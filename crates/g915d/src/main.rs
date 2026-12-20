use g915d::{config, engine};
use config::{gkey_bit, Macro, Mode};
use hidpp::{find_device_by_name, Device};
use std::{
    collections::HashMap,
    process::exit,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, RwLock,
    },
    time::SystemTime,
    thread,
    time::Duration,
};

struct Running {
    stop: Arc<AtomicBool>,
    active: Arc<AtomicBool>,
}

fn main() {
    let cfg = match config::load() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Konfigurationsfehler: {e}");
            exit(1);
        }
    };
    let out = Arc::new(engine::Output::new().unwrap_or_else(|e| {
        eprintln!("uinput nicht verfügbar: {e} (Gruppe `input`? /dev/uinput vorhanden?)");
        exit(1);
    }));
    let macros = Arc::new(RwLock::new(to_macros(&cfg)));
    println!("{} Makro(s) geladen: {}", macros.read().unwrap().len(), config::config_path().display());
    spawn_reloader(macros.clone());

    // Beim Beenden den Software-Modus abschalten, damit G-Tasten wieder normal sind.
    let shutdown: Arc<Mutex<Option<(Device, u8)>>> = Arc::new(Mutex::new(None));
    {
        let shutdown = shutdown.clone();
        ctrlc::set_handler(move || {
            if let Some((dev, gkey)) = shutdown.lock().unwrap().as_mut() {
                let _ = dev.send(*gkey, 2, &[0]);
            }
            exit(0);
        })
        .expect("Signal-Handler");
    }

    let mut running: HashMap<u8, Running> = HashMap::new();
    loop {
        if let Err(e) = session(&macros, &out, &shutdown, &mut running) {
            eprintln!("Verbindung verloren: {e} – neuer Versuch in 3 s");
        }
        *shutdown.lock().unwrap() = None;
        thread::sleep(Duration::from_secs(3));
    }
}

fn to_macros(cfg: &config::Config) -> HashMap<u8, Macro> {
    cfg.keys
        .iter()
        .filter_map(|(k, name)| Some((gkey_bit(k)?, cfg.macros.get(name)?.clone())))
        .collect()
}

fn mtime() -> Option<SystemTime> {
    std::fs::metadata(config::config_path()).and_then(|m| m.modified()).ok()
}

/// Prüft die Konfigurationsdatei jede Sekunde und übernimmt Änderungen.
/// Bei einer fehlerhaften Datei bleiben die bisherigen Makros aktiv.
fn spawn_reloader(macros: Arc<RwLock<HashMap<u8, Macro>>>) {
    thread::spawn(move || {
        let mut last = mtime();
        loop {
            thread::sleep(Duration::from_secs(1));
            let now = mtime();
            if now == last {
                continue;
            }
            // kurz warten, falls die Datei gerade noch geschrieben wird
            thread::sleep(Duration::from_millis(150));
            last = mtime();
            match config::load() {
                Ok(cfg) => {
                    let new = to_macros(&cfg);
                    println!("Konfiguration neu geladen: {} Makro(s)", new.len());
                    *macros.write().unwrap() = new;
                }
                Err(e) => eprintln!("Neu laden fehlgeschlagen, alte Makros bleiben aktiv: {e}"),
            }
        }
    });
}

fn session(
    macros: &RwLock<HashMap<u8, Macro>>,
    out: &Arc<Mutex<engine::Output>>,
    shutdown: &Arc<Mutex<Option<(Device, u8)>>>,
    running: &mut HashMap<u8, Running>,
) -> std::io::Result<()> {
    let mut dev = find_device_by_name("G915")?;
    let gkey = dev
        .feature_index(0x8010)?
        .ok_or_else(|| std::io::Error::other("Feature GKEY nicht unterstützt"))?;
    dev.send(gkey, 2, &[1])?; // Software-Modus
    *shutdown.lock().unwrap() = Some((dev.try_clone()?, gkey));
    println!("Verbunden: {} (Index {}) – G-Tasten aktiv", dev.path.display(), dev.index);

    let debug = std::env::var_os("G915_DEBUG").is_some();
    let mut prev = 0u8;
    loop {
        let r = dev.read_report()?;
        if debug && r.len() >= 5 && r[0] == 0x11 && r[2] == gkey {
            eprintln!("gkey-report {:02x?}", &r[..8]);
        }
        if r.len() < 5 || r[0] != 0x11 || r[1] != dev.index || r[2] != gkey || r[3] >> 4 != 0 {
            continue;
        }
        let mask = r[4];
        let (pressed, released) = (mask & !prev, prev & !mask);
        prev = mask;
        let macros = macros.read().unwrap();
        for bit in (0..5).map(|i| 1u8 << i) {
            if let Some(m) = macros.get(&bit) {
                if pressed & bit != 0 {
                    press(bit, m, out, running);
                }
                if released & bit != 0 && m.mode == Mode::WhileHeld {
                    if let Some(r) = running.get(&bit) {
                        r.stop.store(true, Ordering::Relaxed);
                    }
                }
            }
        }
    }
}

fn press(bit: u8, m: &Macro, out: &Arc<Mutex<engine::Output>>, running: &mut HashMap<u8, Running>) {
    if let Some(r) = running.get(&bit) {
        if r.active.load(Ordering::Relaxed) {
            if m.mode == Mode::Toggle {
                r.stop.store(true, Ordering::Relaxed);
            }
            return; // läuft schon
        }
    }
    let stop = Arc::new(AtomicBool::new(false));
    let active = Arc::new(AtomicBool::new(true));
    running.insert(bit, Running { stop: stop.clone(), active: active.clone() });
    let (m, out) = (m.clone(), out.clone());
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
