//! G-Tasten über HID++.
use super::still_configured;
use crate::shared::Shared;
use crate::triggers::Triggers;
use ::hidpp::{
    decode_gkey_report, find_device_by_name, find_wired_by_name, is_reconnect_report, FEATURE_GKEY,
    FEATURE_WIRELESS_STATUS,
};
use macro_hub_core::config::DeviceCfg;
use macro_hub_core::i18n::{t, tf};
use std::{
    io,
    sync::Arc,
    time::{Duration, Instant},
};

/// So oft wird bei Funkverbindung nachgesehen, ob die Tastatur inzwischen am Kabel hängt.
const WIRED_CHECK: Duration = Duration::from_secs(3);
/// Nach einer neuen Funkverbindung ein zweites Mal einschalten: Direkt nach dem Aufwachen kann
/// die erste Anfrage untergehen.
const REAPPLY_AFTER: Duration = Duration::from_secs(2);

pub fn session(alias: &str, dcfg: &DeviceCfg, shared: &Arc<Shared>, triggers: &mut Triggers) -> io::Result<()> {
    let mut dev = find_device_by_name(&dcfg.match_name)?;
    let gkey = dev
        .feature_index(FEATURE_GKEY)?
        .ok_or_else(|| io::Error::other(t("log.gkey_unsupported")))?;
    let count = dev.gkey_count(gkey)?;
    let wireless_status = dev.feature_index(FEATURE_WIRELESS_STATUS)?;
    dev.set_gkey_software_mode(gkey, true)?;
    let mut release = dev.try_clone()?;
    let hook = move || {
        let _ = release.set_gkey_software_mode(gkey, false);
    };
    shared.set_release_hook(alias, Box::new(hook));
    println!(
        "{}",
        tf(
            "log.gkeys_connected",
            &[
                ("alias", alias),
                ("path", &dev.path.display().to_string()),
                ("index", &dev.index.to_string()),
                ("count", &count.to_string()),
            ]
        )
    );

    let debug = std::env::var_os("MACROHUB_DEBUG").is_some();
    let mut prev = 0u32;
    let mut last_check = Instant::now();
    let mut reapply_at: Option<Instant> = None;
    loop {
        if !still_configured(shared, alias, dcfg) {
            dev.set_gkey_software_mode(gkey, false)?;
            return Ok(());
        }
        // Beim Anstecken bleibt der Funkweg still offen: selbst nach dem Kabel sehen.
        if dev.index != 0xff && last_check.elapsed() >= WIRED_CHECK {
            if find_wired_by_name(&dcfg.match_name).is_some() {
                println!("{}", tf("log.cable_detected", &[("alias", alias)]));
                return Ok(());
            }
            last_check = Instant::now();
        }
        if reapply_at.is_some_and(|t| Instant::now() >= t) {
            dev.set_gkey_software_mode(gkey, true)?;
            reapply_at = None;
        }
        let Some(r) = dev.read_timeout(Duration::from_millis(500))? else {
            continue;
        };
        if is_reconnect_report(&r, dev.index, wireless_status) {
            if reapply_at.is_none() {
                println!("{}", tf("log.keyboard_reconnected", &[("alias", alias)]));
            }
            dev.set_gkey_software_mode(gkey, true)?;
            reapply_at = Some(Instant::now() + REAPPLY_AFTER);
            triggers.stop_held(false);
            prev = 0;
            continue;
        }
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
