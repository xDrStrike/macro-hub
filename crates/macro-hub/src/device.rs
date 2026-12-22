//! Geräteinfos der G915 (nur lesende HID++-Abfragen), in einem Hintergrund-Thread.
use std::sync::mpsc::{channel, Receiver};

#[derive(Debug, Clone)]
pub struct DeviceInfo {
    pub name: String,
    pub wired: bool,
    pub path: String,
    pub index: u8,
    pub protocol: String,
    pub gkeys: Option<u8>,
    /// Akkuspannung in mV und Flag-Byte (Bit 7 gesetzt = lädt, laut Beobachtung)
    pub battery: Option<(u16, u8)>,
}

pub fn read(needle: &str) -> Result<DeviceInfo, String> {
    let mut dev = hidpp::find_device_by_name(needle).map_err(|e| e.to_string())?;
    let e = |x: std::io::Error| x.to_string();
    let name = dev.device_name().map_err(e)?;
    let pr = dev.call(0x00, 1, &[]).map_err(e)?;
    let gkeys = match dev.feature_index(0x8010).map_err(e)? {
        Some(i) => dev.call(i, 0, &[]).ok().map(|r| r[0]),
        None => None,
    };
    let battery = match dev.feature_index(0x1001).map_err(e)? {
        Some(i) => dev
            .call(i, 0, &[])
            .ok()
            .map(|r| (u16::from_be_bytes([r[0], r[1]]), r[2])),
        None => None,
    };
    let wired = hidpp::hidpp_nodes()
        .ok()
        .and_then(|n| n.into_iter().find(|n| n.path == dev.path))
        .map(|n| n.pid == 0xc33e)
        .unwrap_or(false);
    Ok(DeviceInfo {
        name,
        wired,
        path: dev.path.display().to_string(),
        index: dev.index,
        protocol: format!("HID++ {}.{}", pr[0], pr[1]),
        gkeys,
        battery,
    })
}

pub fn spawn(needle: String) -> Receiver<Result<DeviceInfo, String>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(read(&needle));
    });
    rx
}
