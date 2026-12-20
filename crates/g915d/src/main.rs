mod config;
mod engine;
mod keys;

use config::{gkey_bit, Macro, Mode};
use hidpp::{find_hidpp_node, Device};
use std::{
    collections::HashMap,
    process::exit,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

const PID_G915_WIRED: u16 = 0xc33e;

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
    let macros: HashMap<u8, Macro> =
        cfg.keys.iter().map(|(k, m)| (gkey_bit(k).unwrap(), m.clone())).collect();
    println!("{} Makro(s) geladen: {}", macros.len(), config::config_path().display());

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

fn session(
    macros: &HashMap<u8, Macro>,
    out: &Arc<Mutex<engine::Output>>,
    shutdown: &Arc<Mutex<Option<(Device, u8)>>>,
    running: &mut HashMap<u8, Running>,
) -> std::io::Result<()> {
    let path = find_hidpp_node(PID_G915_WIRED)?;
    let mut dev = Device::open(&path, 0xff)?;
    let gkey = dev
        .feature_index(0x8010)?
        .ok_or_else(|| std::io::Error::other("Feature GKEY nicht unterstützt"))?;
    if let Some(ob) = dev.feature_index(0x8100)? {
        let _ = dev.call(ob, 1, &[2]); // Host-Modus
    }
    dev.send(gkey, 2, &[1])?; // Software-Modus
    *shutdown.lock().unwrap() = Some((dev.try_clone()?, gkey));
    println!("Verbunden: {} – G-Tasten aktiv", path.display());

    let debug = std::env::var_os("G915_DEBUG").is_some();
    let mut prev = 0u8;
    loop {
        let r = dev.read_report()?;
        if debug && r.len() >= 5 && r[0] == 0x11 && r[2] == gkey {
            eprintln!("gkey-report {:02x?}", &r[..8]);
        }
        if r.len() < 5 || r[0] != 0x11 || r[2] != gkey || r[3] >> 4 != 0 {
            continue;
        }
        let mask = r[4];
        let (pressed, released) = (mask & !prev, prev & !mask);
        prev = mask;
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
