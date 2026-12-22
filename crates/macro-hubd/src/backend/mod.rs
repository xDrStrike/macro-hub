//! Geräte-Backends (HID++ und evdev).
use crate::shared::Shared;
use crate::triggers::Triggers;
use macro_hub_core::config::DeviceCfg;
use std::{io, sync::Arc};

pub mod evdev;
pub mod hidpp;

pub type Session = fn(&str, &DeviceCfg, &Arc<Shared>, &mut Triggers) -> io::Result<()>;

/// Gilt `dcfg` noch? Sonst wurde das Gerät entfernt oder anders eingestellt.
fn still_configured(shared: &Shared, alias: &str, dcfg: &DeviceCfg) -> bool {
    let cfg = shared.cfg.read().unwrap();
    cfg.devices
        .get(alias)
        .is_some_and(|d| d.backend == dcfg.backend && d.match_name == dcfg.match_name)
}
