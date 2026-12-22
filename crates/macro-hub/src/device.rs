//! Geräteinfos der G915 (nur lesende HID++-Abfragen), in einem Hintergrund-Thread.
use std::fs;
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};

/// Akkustand eines Funkgeräts, wie ihn der Kernel meldet.
#[derive(Debug, Clone, PartialEq)]
pub struct Battery {
    /// Eintrag in sysfs, z. B. "hidpp_battery_1"
    pub id: String,
    pub name: String,
    pub manufacturer: Option<String>,
    /// Zustand laut Kernel, z. B. "Discharging"
    pub status: Option<String>,
    pub percent: Option<u8>,
}

/// Akkus aller Peripheriegeräte (jeder Hersteller), die ihn dem Kernel melden.
/// Die Geräte selbst werden dafür nicht angefragt.
pub fn batteries() -> Vec<Battery> {
    batteries_in(Path::new("/sys/class/power_supply"))
}

fn batteries_in(dir: &Path) -> Vec<Battery> {
    let read = |p: &Path, file: &str| fs::read_to_string(p.join(file)).map(|s| s.trim().to_string());
    let mut found: Vec<Battery> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        // "Device" = Akku eines angeschlossenen Geräts, nicht des Rechners selbst
        .filter(|e| read(&e.path(), "scope").is_ok_and(|s| s == "Device"))
        .map(|e| {
            let p = e.path();
            let id = e.file_name().to_string_lossy().into_owned();
            Battery {
                name: read(&p, "model_name").unwrap_or_else(|_| id.clone()),
                manufacturer: read(&p, "manufacturer").ok(),
                status: read(&p, "status").ok(),
                id,
                percent: read(&p, "capacity").ok().and_then(|s| s.parse().ok()),
            }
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
    /// Prozent und Ladezustand (Feature 0x1004), z. B. bei Mäusen
    pub percent: Option<(u8, u8)>,
}

/// Ergebnis einer Abfrage für die Status-Seite.
pub struct Report {
    pub keyboard: Result<DeviceInfo, String>,
    /// Akkus laut Kernel, bei Logitech-Geräten ergänzt um die HID++-Angaben
    pub others: Vec<(Battery, Option<DeviceInfo>)>,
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
    let percent = match dev.feature_index(hidpp::FEATURE_UNIFIED_BATTERY).map_err(e)? {
        Some(i) => dev.battery_status(i).ok(),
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
        percent,
    })
}

pub fn spawn(needle: String) -> Receiver<Report> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let keyboard = read(&needle);
        let others = batteries()
            .into_iter()
            .map(|b| {
                let logitech = b.manufacturer.as_deref() == Some("Logitech");
                // Die Tastatur ist schon abgefragt.
                let shown = keyboard.as_ref().is_ok_and(|k| k.name.eq_ignore_ascii_case(&b.name));
                let info = (logitech && !shown).then(|| read(&b.name).ok()).flatten();
                (b, info)
            })
            .collect();
        let _ = tx.send(Report { keyboard, others });
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_peripheral_batteries() {
        let dir = std::env::temp_dir().join(format!("macro-hub-bat-{}", std::process::id()));
        let entry = |name: &str, files: &[(&str, &str)]| {
            fs::create_dir_all(dir.join(name)).unwrap();
            for (file, text) in files {
                fs::write(dir.join(name).join(file), text).unwrap();
            }
        };
        let device = ("scope", "Device\n");
        let mouse = [
            device,
            ("model_name", "Maus\n"),
            ("capacity", "57\n"),
            ("status", "Charging\n"),
        ];
        entry("hidpp_battery_1", &mouse);
        entry("pad-battery", &[device]);
        entry("BAT0", &[("scope", "System\n"), ("model_name", "Laptop\n")]);
        let got = batteries_in(&dir);
        fs::remove_dir_all(&dir).unwrap();
        let battery = |id: &str, name: &str, percent, status: Option<&str>| Battery {
            id: id.into(),
            name: name.into(),
            manufacturer: None,
            status: status.map(Into::into),
            percent,
        };
        let expected = vec![
            battery("hidpp_battery_1", "Maus", Some(57), Some("Charging")),
            battery("pad-battery", "pad-battery", None, None),
        ];
        assert_eq!(got, expected);
    }
}
