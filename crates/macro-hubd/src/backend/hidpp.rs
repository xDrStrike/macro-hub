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
    let mut release = dev.try_clone()?;
    let hook = move || {
        let _ = release.set_gkey_software_mode(gkey, false);
    };
    shared.set_release_hook(alias, Box::new(hook));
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
        for (bit, pressed) in transitions(prev, mask) {
            triggers.handle(shared, alias, &format!("G{}", bit + 1), pressed);
        }
        prev = mask;
    }
}

/// Flanken zwischen zwei Tastenmasken als (Bit ab 0, gedrückt), aufsteigend nach Bit.
fn transitions(prev: u32, mask: u32) -> Vec<(u32, bool)> {
    let (pressed, released) = (mask & !prev, prev & !mask);
    let mut edges = Vec::new();
    for i in 0..32u32 {
        let bit = 1u32 << i;
        if pressed & bit != 0 {
            edges.push((i, true));
        }
        if released & bit != 0 {
            edges.push((i, false));
        }
    }
    edges
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transitions_are_ascending_with_direction() {
        assert_eq!(transitions(0, 0), vec![]);
        assert_eq!(transitions(5, 5), vec![]);
        assert_eq!(transitions(0, 0b101), vec![(0, true), (2, true)]);
        assert_eq!(
            transitions(0b0110, 0x8000_0003),
            vec![(0, true), (2, false), (31, true)]
        );
        assert_eq!(transitions(0x8000_0000, 0), vec![(31, false)]);
    }
}
