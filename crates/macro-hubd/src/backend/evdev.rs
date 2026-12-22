//! Beliebige Eingabegeräte über evdev.
use crate::shared::Shared;
use crate::triggers::Triggers;
use macro_hub_core::config::DeviceCfg;
use macro_hub_core::input::InputNodes;
use macro_hub_core::keys::key_name;
use std::{io, sync::Arc};

pub fn session(alias: &str, dcfg: &DeviceCfg, shared: &Arc<Shared>, triggers: &mut Triggers) -> io::Result<()> {
    let (mut nodes, label) = InputNodes::open(&dcfg.match_name)?;
    println!("[{alias}] Verbunden: {label}");
    loop {
        for (code, pressed) in nodes.poll_keys(500)? {
            triggers.handle(shared, alias, &key_name(code), pressed);
        }
        // Gerät entfernt oder anders eingestellt: neu verbinden.
        let current = shared
            .cfg
            .read()
            .unwrap()
            .devices
            .get(alias)
            .map(|d| (d.backend, d.match_name.clone()));
        if current != Some((dcfg.backend, dcfg.match_name.clone())) {
            return Ok(());
        }
    }
}
