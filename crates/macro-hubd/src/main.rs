use macro_hub_core::config;
use macro_hubd::{
    engine,
    shared::Shared,
    supervisor::{reload_into, spawn_missing},
};
use std::{
    process::exit,
    sync::Arc,
    thread,
    time::{Duration, SystemTime},
};

fn mtime() -> Option<SystemTime> {
    std::fs::metadata(config::config_path()).and_then(|m| m.modified()).ok()
}

/// Prüft die Konfigurationsdatei jede Sekunde und übernimmt Änderungen.
/// Bei einer fehlerhaften Datei bleiben die bisherigen Einstellungen aktiv.
fn spawn_reloader(shared: Arc<Shared>) {
    thread::spawn(move || {
        let mut last = mtime();
        loop {
            thread::sleep(Duration::from_secs(1));
            if mtime() == last {
                continue;
            }
            thread::sleep(Duration::from_millis(150)); // Datei wird evtl. noch geschrieben
            last = mtime();
            match reload_into(&shared) {
                Ok(n) => println!("Konfiguration neu geladen: {n} Makro(s)"),
                Err(e) => eprintln!("Neu laden fehlgeschlagen, alte Einstellungen bleiben aktiv: {e}"),
            }
        }
    });
}

/// `macro-hubd --check`: Konfiguration prüfen und zusammenfassen, ohne Geräte oder uinput anzufassen.
fn check() -> ! {
    match config::load() {
        Ok(c) => {
            println!("OK: {}", config::config_path().display());
            println!("{} Makro(s):", c.macros.len());
            for n in c.macros.keys() {
                println!("  - {n}");
            }
            for (alias, d) in &c.devices {
                println!("Gerät {alias} ({:?}, match \"{}\")", d.backend, d.match_name);
                for (button, name) in c.bindings.get(alias).into_iter().flatten() {
                    println!("  {button} -> {name}");
                }
            }
            exit(0)
        }
        Err(e) => {
            eprintln!("FEHLER: {e}");
            exit(1)
        }
    }
}

fn main() {
    if std::env::args().any(|a| a == "--check") {
        check();
    }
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
    println!(
        "{} Makro(s), {} Gerät(e) geladen: {}",
        cfg.macros.len(),
        cfg.devices.len(),
        config::config_path().display()
    );
    let shared = Shared::new(cfg, out);

    // Beim Beenden die G-Tasten aller HID++-Geräte wieder freigeben.
    {
        let shared = shared.clone();
        ctrlc::set_handler(move || {
            shared.release_all();
            exit(0);
        })
        .expect("Signal-Handler");
    }

    spawn_missing(&shared);
    spawn_reloader(shared.clone());
    loop {
        thread::park();
    }
}
