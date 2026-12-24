use macro_hub_core::config;
use macro_hub_core::i18n::tf;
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
                Ok(n) => println!("{}", tf("log.reloaded", &[("n", &n.to_string())])),
                Err(e) => eprintln!("{}", tf("log.reload_failed", &[("error", &e)])),
            }
        }
    });
}

/// `macro-hubd --check`: Konfiguration prüfen und zusammenfassen, ohne Geräte oder uinput anzufassen.
fn check() -> ! {
    match config::load() {
        Ok(c) => {
            println!("OK: {}", config::config_path().display());
            println!("{}", tf("log.check_macros", &[("n", &c.macros.len().to_string())]));
            for n in c.macros.keys() {
                println!("  - {n}");
            }
            for (alias, d) in &c.devices {
                println!(
                    "{}",
                    tf(
                        "log.check_device",
                        &[
                            ("alias", alias),
                            ("backend", &format!("{:?}", d.backend)),
                            ("match", &d.match_name)
                        ]
                    )
                );
                for (button, name) in c.bindings.get(alias).into_iter().flatten() {
                    println!("  {button} -> {name}");
                }
            }
            exit(0)
        }
        Err(e) => {
            eprintln!("{}", tf("log.error", &[("error", &e)]));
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
            eprintln!("{}", tf("log.config_error", &[("error", &e)]));
            exit(1);
        }
    };
    let out = Arc::new(engine::Output::new().unwrap_or_else(|e| {
        eprintln!("{}", tf("log.uinput", &[("error", &e.to_string())]));
        exit(1);
    }));
    println!(
        "{}",
        tf(
            "log.loaded",
            &[
                ("macros", &cfg.macros.len().to_string()),
                ("devices", &cfg.devices.len().to_string()),
                ("path", &config::config_path().display().to_string())
            ]
        )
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
