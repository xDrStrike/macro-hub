//! Zustand, den alle Geräte-Threads teilen.
use crate::engine::OutputSink;
use macro_hub_core::config::Config;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, RwLock},
};

/// Gibt beim Beenden ein Gerät wieder frei. Darf nur senden, nie auf Antworten warten.
type ReleaseHook = Box<dyn FnMut() + Send>;

/// Zustand, den alle Geräte-Threads teilen.
pub struct Shared {
    pub cfg: RwLock<Config>,
    pub out: Arc<Mutex<dyn OutputSink>>,
    /// Kurzname -> Freigabe des Geräts
    release: Mutex<HashMap<String, ReleaseHook>>,
    pub(crate) started: Mutex<HashSet<String>>,
}

impl Shared {
    pub fn new(cfg: Config, out: Arc<Mutex<dyn OutputSink>>) -> Arc<Self> {
        Arc::new(Self {
            cfg: RwLock::new(cfg),
            out,
            release: Mutex::new(HashMap::new()),
            started: Mutex::new(HashSet::new()),
        })
    }

    pub fn set_release_hook(&self, alias: &str, hook: ReleaseHook) {
        self.release.lock().unwrap().insert(alias.to_string(), hook);
    }

    pub fn clear_release_hook(&self, alias: &str) {
        self.release.lock().unwrap().remove(alias);
    }

    /// Alle Geräte wieder freigeben (G-Tasten: Software-Modus aus) – bei Beenden des Daemons.
    pub fn release_all(&self) {
        for hook in self.release.lock().unwrap().values_mut() {
            hook();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Recorder;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn release_all_runs_hooks_but_not_cleared_ones() {
        let shared = Shared::new(Config::default(), Arc::new(Mutex::new(Recorder::default())));
        let calls = [Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0))];
        for (alias, n) in ["a", "b"].into_iter().zip(&calls) {
            let n = n.clone();
            let hook = move || {
                n.fetch_add(1, Ordering::Relaxed);
            };
            shared.set_release_hook(alias, Box::new(hook));
        }
        shared.clear_release_hook("b");
        shared.release_all();
        assert_eq!(calls.map(|n| n.load(Ordering::Relaxed)), [1, 0]);
    }
}
