//! Ein Verbindungs-Thread je Gerät und das Neuladen der Konfiguration.
use crate::backend::{evdev::session as evdev_session, hidpp::session as hidpp_session, Session};
use crate::shared::Shared;
use crate::triggers::Triggers;
use macro_hub_core::config::{self, Backend, DeviceCfg};
use macro_hub_core::i18n::tf;
use std::{sync::Arc, thread, time::Duration};

/// Wartezeit bis zum nächsten Verbindungsversuch.
const RETRY: Duration = Duration::from_secs(3);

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
                    eprintln!("{}", tf("log.retry", &[("alias", alias), ("message", &msg)]));
                    last_err = msg;
                }
            }
        }
        triggers.stop_held(false);
        shared.clear_release_hook(alias);
        thread::sleep(retry);
    }
}

/// Lädt die Datei neu, übernimmt sie in den gemeinsamen Zustand und startet fehlende Geräte-Threads.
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
    use crate::triggers::tests::{presses, setup, until};
    use macro_hub_core::config::Config;
    use std::{
        io,
        sync::atomic::{AtomicUsize, Ordering},
        sync::mpsc,
        sync::Mutex,
    };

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
    fn reconnect_keeps_toggles_and_removal_stops_them() {
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        static RELEASED: AtomicUsize = AtomicUsize::new(0);
        // Erster Aufruf: G2 halten, G3 umschalten, Verbindung verlieren. Danach: verbunden bleiben.
        let session: Session = |alias, _, shared, triggers| {
            if CALLS.fetch_add(1, Ordering::SeqCst) == 0 {
                triggers.handle(shared, alias, "G2", true);
                triggers.handle(shared, alias, "G3", true);
                let hook = || {
                    RELEASED.fetch_add(1, Ordering::SeqCst);
                };
                shared.set_release_hook(alias, Box::new(hook));
            } else {
                while shared.cfg.read().unwrap().devices.contains_key(alias) {
                    thread::sleep(Duration::from_millis(1));
                }
            }
            Ok(())
        };
        let (shared, rec) = setup();
        let (tx, rx) = mpsc::channel();
        let remote = shared.clone();
        thread::spawn(move || {
            run_device("g915", &remote, session, Duration::from_millis(1));
            let _ = tx.send(());
        });
        until(|| CALLS.load(Ordering::SeqCst) == 2);
        // Jeder laufende Makro-Thread hält die Ausgabe: 2 Besitzer ohne Makros.
        until(|| Arc::strong_count(&rec) == 3);
        let n = presses(&rec, "c");
        until(|| presses(&rec, "c") > n + 1);
        shared.release_all();
        assert_eq!(RELEASED.load(Ordering::SeqCst), 0);
        shared.cfg.write().unwrap().devices.remove("g915");
        rx.recv_timeout(Duration::from_secs(5)).expect("run_device endet nicht");
        until(|| Arc::strong_count(&rec) == 2);
    }

    #[test]
    fn release_hook_is_cleared_before_the_retry_sleep() {
        let shared = Shared::new(Config::default(), Arc::new(Mutex::new(Recorder::default())));
        let held = Arc::new(());
        let captured = held.clone();
        shared.set_release_hook("g915", Box::new(move || drop(captured.clone())));
        // Der Thread schläft bis zum Ende des Testlaufs.
        thread::spawn(move || run_device("g915", &shared, |_, _, _, _| Ok(()), Duration::from_secs(3600)));
        until(|| Arc::strong_count(&held) == 1);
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
