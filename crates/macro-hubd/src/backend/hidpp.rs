//! G-Tasten über HID++.
use crate::shared::Shared;
use crate::triggers::Triggers;
use ::hidpp::{decode_gkey_report, find_device_by_name, FEATURE_GKEY};
use macro_hub_core::config::DeviceCfg;
use std::{io, sync::Arc};

pub fn session(alias: &str, dcfg: &DeviceCfg, shared: &Arc<Shared>, triggers: &mut Triggers) -> io::Result<()> {
    let mut dev = find_device_by_name(&dcfg.match_name)?;
    let gkey = dev
        .feature_index(FEATURE_GKEY)?
        .ok_or_else(|| io::Error::other("Feature GKEY nicht unterstützt"))?;
    let count = dev.gkey_count(gkey)?;
    dev.set_gkey_software_mode(gkey, true)?;
    shared
        .shutdown
        .lock()
        .unwrap()
        .insert(alias.to_string(), (dev.try_clone()?, gkey));
    println!(
        "[{alias}] Verbunden: {} (Index {}), {count} G-Tasten aktiv",
        dev.path.display(),
        dev.index
    );

    let debug = std::env::var_os("MACROHUB_DEBUG").is_some();
    let mut prev = 0u32;
    loop {
        let r = dev.read_report()?;
        let Some(mask) = decode_gkey_report(&r, dev.index, gkey) else {
            continue;
        };
        if debug {
            eprintln!("[{alias}] gkey-report {:02x?}", &r[..8]);
        }
        let (pressed, released) = (mask & !prev, prev & !mask);
        prev = mask;
        for i in 0..32u32 {
            let bit = 1u32 << i;
            let name = format!("G{}", i + 1);
            if pressed & bit != 0 {
                triggers.handle(shared, alias, &name, true);
            }
            if released & bit != 0 {
                triggers.handle(shared, alias, &name, false);
            }
        }
    }
}
