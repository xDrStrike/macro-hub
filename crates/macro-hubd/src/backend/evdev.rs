//! Beliebige Eingabegeräte über evdev.
use super::still_configured;
use crate::shared::Shared;
use crate::triggers::Triggers;
use macro_hub_core::config::DeviceCfg;
use macro_hub_core::i18n::tf;
use macro_hub_core::input::InputNodes;
use macro_hub_core::keys::key_name;
use std::{io, sync::Arc};

pub fn session(alias: &str, dcfg: &DeviceCfg, shared: &Arc<Shared>, triggers: &mut Triggers) -> io::Result<()> {
    let (mut nodes, label) = InputNodes::open(&dcfg.match_name)?;
    println!("{}", tf("log.connected", &[("alias", alias), ("label", &label)]));
    loop {
        for (code, pressed) in nodes.poll_keys(500)? {
            triggers.handle(shared, alias, &key_name(code), pressed);
        }
        // Gerät entfernt oder anders eingestellt: neu verbinden.
        if !still_configured(shared, alias, dcfg) {
            return Ok(());
        }
    }
}
