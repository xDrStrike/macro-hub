//! Geräteinfos der G915 (nur lesende HID++-Abfragen), in einem Hintergrund-Thread.
use std::fs;
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};

/// Akkustand eines Funkgeräts, wie ihn der Kernel meldet.
#[derive(Debug, Clone, PartialEq)]
pub struct Battery {
    pub name: String,
    pub percent: Option<u8>,
    pub charging: bool,
}

/// Akkus aller Logitech-Geräte aus sysfs. Die Geräte selbst werden dafür nicht angefragt.
pub fn batteries() -> Vec<Battery> {
    batteries_in(Path::new("/sys/class/power_supply"))
}

fn batteries_in(dir: &Path) -> Vec<Battery> {
    let read = |p: &Path, file: &str| fs::read_to_string(p.join(file)).map(|s| s.trim().to_string());
    let mut found: Vec<Battery> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("hidpp_battery"))
        .filter_map(|e| {
            let p = e.path();
            Some(Battery {
                name: read(&p, "model_name").ok()?,
                percent: read(&p, "capacity").ok().and_then(|s| s.parse().ok()),
                charging: read(&p, "status").is_ok_and(|s| s == "Charging"),
            })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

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
    let (major, minor) = dev.protocol_version().map_err(e)?;
    let gkeys = match dev.feature_index(hidpp::FEATURE_GKEY).map_err(e)? {
        Some(i) => dev.gkey_count(i).ok(),
        None => None,
    };
    let battery = match dev.feature_index(hidpp::FEATURE_BATTERY_VOLTAGE).map_err(e)? {
        Some(i) => dev.battery_voltage(i).ok(),
        None => None,
    };
    let wired = hidpp::hidpp_nodes()
        .ok()
        .and_then(|n| n.into_iter().find(|n| n.path == dev.path))
        .map(|n| n.is_wired())
        .unwrap_or(false);
    Ok(DeviceInfo {
        name,
        wired,
        path: dev.path.display().to_string(),
        index: dev.index,
        protocol: format!("HID++ {major}.{minor}"),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_hidpp_batteries() {
        let dir = std::env::temp_dir().join(format!("macro-hub-bat-{}", std::process::id()));
        let entry = |name: &str, files: &[(&str, &str)]| {
            fs::create_dir_all(dir.join(name)).unwrap();
            for (file, text) in files {
                fs::write(dir.join(name).join(file), text).unwrap();
            }
        };
        entry(
            "hidpp_battery_1",
            &[("model_name", "Maus\n"), ("capacity", "57\n"), ("status", "Charging\n")],
        );
        entry("hidpp_battery_0", &[("model_name", "Board\n")]);
        entry("BAT0", &[("model_name", "Laptop\n")]);
        let got = batteries_in(&dir);
        fs::remove_dir_all(&dir).unwrap();
        let battery = |name: &str, percent, charging| Battery {
            name: name.into(),
            percent,
            charging,
        };
        assert_eq!(
            got,
            vec![battery("Board", None, false), battery("Maus", Some(57), true)]
        );
    }
}
