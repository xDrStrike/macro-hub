//! Zustand, den alle Geräte-Threads teilen.
use crate::engine::OutputSink;
use hidpp::Device;
use macro_hub_core::config::Config;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, RwLock},
};

/// Zustand, den alle Geräte-Threads teilen.
pub struct Shared {
    pub cfg: RwLock<Config>,
    pub out: Arc<Mutex<dyn OutputSink>>,
    /// HID++-Geräte mit aktivem Software-Modus (Kurzname -> Gerät, G-Tasten-Feature-Index)
    pub shutdown: Mutex<HashMap<String, (Device, u8)>>,
    pub(crate) started: Mutex<HashSet<String>>,
}

impl Shared {
    pub fn new(cfg: Config, out: Arc<Mutex<dyn OutputSink>>) -> Arc<Self> {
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
            let _ = dev.set_gkey_software_mode(*gkey, false);
        }
    }
}
