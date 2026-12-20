//! Minimaler HID++-2.0-Client über /dev/hidrawN (ohne externe Abhängigkeiten).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::PathBuf;

pub const LOGITECH_VID: u16 = 0x046d;
pub const REPORT_SHORT: u8 = 0x10; // 7 Bytes
pub const REPORT_LONG: u8 = 0x11; // 20 Bytes
const SW_ID: u8 = 0x07; // beliebige Software-ID, um eigene Antworten zu erkennen

/// Sucht das hidraw-Interface mit HID++-Vendor-Collection (Usage Page 0xFF00, Report-ID 0x10)
/// für die gegebene Product-ID.
pub fn find_hidpp_node(pid: u16) -> io::Result<PathBuf> {
    let want = format!("{:04X}:{:04X}", LOGITECH_VID, pid);
    for entry in fs::read_dir("/sys/class/hidraw")? {
        let entry = entry?;
        let dev = entry.path().join("device");
        let uevent = fs::read_to_string(dev.join("uevent")).unwrap_or_default();
        let is_dev = uevent.lines().any(|l| {
            l.strip_prefix("HID_ID=")
                .map(|v| v.to_uppercase().ends_with(&want.replace(':', ":0000")))
                .unwrap_or(false)
        });
        if !is_dev {
            continue;
        }
        let desc = fs::read(dev.join("report_descriptor")).unwrap_or_default();
        let vendor_page = desc.windows(3).any(|w| w == [0x06, 0x00, 0xff]);
        let has_id10 = desc.windows(2).any(|w| w == [0x85, 0x10]);
        if vendor_page && has_id10 {
            return Ok(PathBuf::from("/dev").join(entry.file_name()));
        }
    }
    Err(io::Error::new(io::ErrorKind::NotFound, "kein HID++-hidraw-Interface gefunden"))
}

pub struct Device {
    file: File,
    pub index: u8,
}

impl Device {
    pub fn open(path: &PathBuf, device_index: u8) -> io::Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        Ok(Self { file, index: device_index })
    }

    pub fn try_clone(&self) -> io::Result<Self> {
        Ok(Self { file: self.file.try_clone()?, index: self.index })
    }

    /// Sendet eine Feature-Funktion ohne auf eine Antwort zu warten.
    pub fn send(&mut self, feature_index: u8, function: u8, params: &[u8]) -> io::Result<()> {
        let mut msg = [0u8; 20];
        msg[0] = REPORT_LONG;
        msg[1] = self.index;
        msg[2] = feature_index;
        msg[3] = (function << 4) | SW_ID;
        msg[4..4 + params.len()].copy_from_slice(params);
        self.file.write_all(&msg)
    }

    /// Liest einen rohen Report (blockierend).
    pub fn read_report(&mut self) -> io::Result<Vec<u8>> {
        let mut buf = [0u8; 64];
        let n = self.file.read(&mut buf)?;
        Ok(buf[..n].to_vec())
    }

    /// Sendet eine Feature-Funktion und wartet auf die passende Antwort.
    pub fn call(&mut self, feature_index: u8, function: u8, params: &[u8]) -> io::Result<Vec<u8>> {
        let mut msg = [0u8; 20];
        msg[0] = REPORT_LONG;
        msg[1] = self.index;
        msg[2] = feature_index;
        msg[3] = (function << 4) | SW_ID;
        msg[4..4 + params.len()].copy_from_slice(params);
        self.file.write_all(&msg)?;

        let mut buf = [0u8; 64];
        for _ in 0..50 {
            let n = self.file.read(&mut buf)?;
            if n < 4 || buf[1] != self.index {
                continue;
            }
            if buf[2] == 0xFF {
                // HID++-2.0-Fehlerantwort
                return Err(io::Error::new(io::ErrorKind::Other, format!("HID++ Fehlercode 0x{:02x}", buf[5])));
            }
            if buf[2] == feature_index && buf[3] == ((function << 4) | SW_ID) {
                return Ok(buf[4..n].to_vec());
            }
        }
        Err(io::Error::new(io::ErrorKind::TimedOut, "keine Antwort"))
    }

    /// IRoot.GetFeature: Feature-ID -> Feature-Index (None, falls nicht unterstützt).
    pub fn feature_index(&mut self, feature_id: u16) -> io::Result<Option<u8>> {
        let r = self.call(0x00, 0, &feature_id.to_be_bytes())?;
        Ok(if r[0] == 0 { None } else { Some(r[0]) })
    }
}
