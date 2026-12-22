//! Ein Verbindungs-Thread je Gerät und das Neuladen der Konfiguration.
use crate::backend::{evdev::session as evdev_session, hidpp::session as hidpp_session, Session};
use crate::shared::Shared;
use crate::triggers::Triggers;
use macro_hub_core::config::{self, Backend, DeviceCfg};
use std::{sync::Arc, thread, time::Duration};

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

/// Wie `config::load`, aber nur die Bibliothek aus der Datei in den gemeinsamen Zustand übernehmen.
pub fn reload_into(shared: &Arc<Shared>) -> Result<usize, String> {
    let cfg = config::load()?;
    let n = cfg.macros.len();
    *shared.cfg.write().unwrap() = cfg;
    spawn_missing(shared);
    Ok(n)
}
