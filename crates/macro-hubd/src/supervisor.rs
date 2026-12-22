//! Ein Verbindungs-Thread je Gerät und das Neuladen der Konfiguration.
use crate::backend::{evdev::session as evdev_session, hidpp::session as hidpp_session, Session};
use crate::shared::Shared;
use crate::triggers::Triggers;
use macro_hub_core::config::{self, Backend, DeviceCfg};
use std::{sync::Arc, thread, time::Duration};

/// Wartezeit bis zum nächsten Verbindungsversuch.
pub const RETRY: Duration = Duration::from_secs(3);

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
                Backend::Hidpp => run_device(&alias, &shared, hidpp_session, RETRY),
                Backend::Evdev => run_device(&alias, &shared, evdev_session, RETRY),
            }
            shared.started.lock().unwrap().remove(&alias);
        });
    }
}

/// Verbindungsschleife eines Geräts: bei Verlust nach `retry` neu versuchen,
/// endet, sobald das Gerät aus der Konfiguration verschwindet oder sein Backend wechselt.
pub(crate) fn run_device(alias: &str, shared: &Arc<Shared>, session: Session, retry: Duration) {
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
        shared.clear_release_hook(alias);
        thread::sleep(retry);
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
    use macro_hub_core::config::Config;
    use std::{io, sync::mpsc, sync::Mutex};

    // Nur Schein-Sitzungen: echte Sitzungen, spawn_missing und reload_into fassen Geräte an.

    fn run(session: Session) {
        let shared = Shared::new(Config::default(), Arc::new(Mutex::new(Recorder::default())));
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            run_device("g915", &shared, session, Duration::from_millis(1));
            let _ = tx.send(());
        });
        rx.recv_timeout(Duration::from_secs(5)).expect("run_device endet nicht");
    }

    #[test]
    fn ends_when_device_is_removed() {
        run(|alias, _, shared, _| {
            shared.cfg.write().unwrap().devices.remove(alias);
            Ok(())
        });
    }

    #[test]
    fn ends_when_backend_changes_after_an_error() {
        run(|alias, _, shared, _| {
            let mut cfg = shared.cfg.write().unwrap();
            cfg.devices.get_mut(alias).unwrap().backend = Backend::Evdev;
            Err(io::Error::other("weg"))
        });
    }
}
