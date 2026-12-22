//! Minimaler HID++-2.0-Client über /dev/hidrawN (ohne externe Abhängigkeiten).

mod gkeys;
pub use gkeys::*;

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub const LOGITECH_VID: u16 = 0x046d;
pub const REPORT_SHORT: u8 = 0x10; // 7 Bytes
pub const REPORT_LONG: u8 = 0x11; // 20 Bytes
const SW_ID: u8 = 0x07; // beliebige Software-ID, um eigene Antworten zu erkennen
pub const WIRED_PID: u16 = 0xc33e; // G915 am Kabel
pub const FEATURE_DEVICE_NAME: u16 = 0x0005;
pub const FEATURE_BATTERY_VOLTAGE: u16 = 0x1001;
pub const FEATURE_UNIFIED_BATTERY: u16 = 0x1004;

/// Ein hidraw-Interface mit HID++-Vendor-Collection (Usage Page 0xFF00, Report-ID 0x10).
#[derive(Debug, Clone)]
pub struct Node {
    pub path: PathBuf,
    pub pid: u16,
}

impl Node {
    /// Per Kabel angeschlossen (kein Funk-Empfänger)?
    pub fn is_wired(&self) -> bool {
        self.pid == WIRED_PID
    }
}

/// Alle Logitech-hidraw-Interfaces mit HID++-Collection (Kabel-Geräte und Funk-Empfänger).
pub fn hidpp_nodes() -> io::Result<Vec<Node>> {
    let mut out = vec![];
    for entry in fs::read_dir("/sys/class/hidraw")? {
        let entry = entry?;
        let dev = entry.path().join("device");
        let uevent = fs::read_to_string(dev.join("uevent")).unwrap_or_default();
        let Some(id) = uevent.lines().find_map(|l| l.strip_prefix("HID_ID=")) else {
            continue;
        };
        let mut parts = id.split(':');
        let (_bus, vid, pid) = (parts.next(), parts.next(), parts.next());
        let (Some(vid), Some(pid)) = (vid, pid) else { continue };
        let (Ok(vid), Ok(pid)) = (u32::from_str_radix(vid, 16), u32::from_str_radix(pid, 16)) else {
            continue;
        };
        if vid != LOGITECH_VID as u32 {
            continue;
        }
        let desc = fs::read(dev.join("report_descriptor")).unwrap_or_default();
        let vendor_page = desc.windows(3).any(|w| w == [0x06, 0x00, 0xff]);
        let has_id10 = desc.windows(2).any(|w| w == [0x85, 0x10]);
        if vendor_page && has_id10 {
            out.push(Node {
                path: PathBuf::from("/dev").join(entry.file_name()),
                pid: pid as u16,
            });
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

/// Sucht die Tastatur, deren Gerätename `name_part` enthält: erst per Kabel (Index 0xff),
/// dann über Funk-Empfänger (Index 1..=6). Es werden nur Anfragen gesendet, die nichts verändern.
pub fn find_device_by_name(name_part: &str) -> io::Result<Device> {
    let mut nodes = hidpp_nodes()?;
    nodes.sort_by_key(|n| !n.is_wired()); // Kabelgeräte zuerst
    for node in nodes {
        let indices: Vec<u8> = if node.is_wired() { vec![0xff] } else { (1..=6).collect() };
        if let Some(dev) = indices.into_iter().find_map(|idx| open_if_named(&node, idx, name_part)) {
            return Ok(dev);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!("kein Gerät mit Namen '{name_part}' gefunden"),
    ))
}

/// Nur per Kabel suchen, um von Funk auf Kabel zu wechseln. Der Empfänger bleibt dabei
/// eingesteckt, ein Lesefehler tritt also nicht auf.
pub fn find_wired_by_name(name_part: &str) -> Option<Device> {
    let nodes = hidpp_nodes().ok()?;
    nodes
        .iter()
        .filter(|n| n.is_wired())
        .find_map(|n| open_if_named(n, 0xff, name_part))
}

/// Öffnet `node`/`index`, wenn sich dort ein Gerät mit passendem Namen meldet.
fn open_if_named(node: &Node, index: u8, name_part: &str) -> Option<Device> {
    let mut dev = Device::open(&node.path, index).ok()?;
    dev.timeout = Duration::from_millis(300);
    let name = dev.device_name().ok()?;
    if !name.to_lowercase().contains(&name_part.to_lowercase()) {
        return None;
    }
    dev.timeout = Duration::from_millis(1500);
    Some(dev)
}

pub struct Device {
    file: File,
    pub index: u8,
    pub path: PathBuf,
    /// Wartezeit auf Antworten in `call`
    pub timeout: Duration,
}

impl Device {
    pub fn open(path: &PathBuf, device_index: u8) -> io::Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        Ok(Self {
            file,
            index: device_index,
            path: path.clone(),
            timeout: Duration::from_millis(1500),
        })
    }

    pub fn try_clone(&self) -> io::Result<Self> {
        Ok(Self {
            file: self.file.try_clone()?,
            index: self.index,
            path: self.path.clone(),
            timeout: self.timeout,
        })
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
        self.send(feature_index, function, params)?;

        let deadline = Instant::now() + self.timeout;
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            let Some(buf) = self.read_timeout(left)? else { break };
            if buf.len() < 4 || buf[1] != self.index {
                continue;
            }
            if buf[2] == 0xFF && buf.len() > 5 {
                // HID++-2.0-Fehlerantwort
                return Err(io::Error::other(format!("HID++ Fehlercode 0x{:02x}", buf[5])));
            }
            if buf[2] == 0x8F {
                // HID++-1.0-Fehlerantwort (z. B. ungültiger Geräte-Index am Empfänger)
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "Gerät am Index nicht erreichbar",
                ));
            }
            if buf[2] == feature_index && buf[3] == ((function << 4) | SW_ID) {
                return Ok(buf[4..].to_vec());
            }
        }
        Err(io::Error::new(io::ErrorKind::TimedOut, "keine Antwort"))
    }

    /// Liest einen Report, wartet höchstens `timeout`. `None` bei Timeout.
    pub fn read_timeout(&mut self, timeout: Duration) -> io::Result<Option<Vec<u8>>> {
        let mut pfd = libc::pollfd {
            fd: self.file.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let ms = timeout.as_millis().min(i32::MAX as u128) as i32;
        let r = unsafe { libc::poll(&mut pfd, 1, ms) };
        if r < 0 {
            return Err(io::Error::last_os_error());
        }
        if r == 0 {
            return Ok(None);
        }
        let mut buf = [0u8; 64];
        let n = self.file.read(&mut buf)?;
        Ok(Some(buf[..n].to_vec()))
    }

    /// HID++-Protokollversion (Haupt-, Nebenversion).
    pub fn protocol_version(&mut self) -> io::Result<(u8, u8)> {
        let r = self.call(0x00, 1, &[])?;
        Ok((r[0], r[1]))
    }

    /// Akkuspannung in mV und Flag-Byte; `index` gehört zu Feature 0x1001.
    pub fn battery_voltage(&mut self, index: u8) -> io::Result<(u16, u8)> {
        let r = self.call(index, 0, &[])?;
        Ok((u16::from_be_bytes([r[0], r[1]]), r[2]))
    }

    /// Ladestand in Prozent und Ladezustand (0 = entlädt); `index` gehört zu Feature 0x1004.
    pub fn battery_status(&mut self, index: u8) -> io::Result<(u8, u8)> {
        let r = self.call(index, 1, &[])?;
        Ok((r[0], r[2]))
    }

    /// Gerätename über Feature 0x0005 (DEVICE_NAME).
    pub fn device_name(&mut self) -> io::Result<String> {
        let idx = self
            .feature_index(FEATURE_DEVICE_NAME)?
            .ok_or_else(|| io::Error::other("kein DEVICE_NAME"))?;
        let len = self.call(idx, 0, &[])?[0] as usize;
        let mut name = Vec::new();
        while name.len() < len {
            let chunk = self.call(idx, 1, &[name.len() as u8])?;
            if chunk.is_empty() {
                break;
            }
            name.extend(chunk.iter().take(len - name.len()).copied());
        }
        name.retain(|b| *b != 0);
        Ok(String::from_utf8_lossy(&name).into_owned())
    }

    /// IRoot.GetFeature: Feature-ID -> Feature-Index (None, falls nicht unterstützt).
    pub fn feature_index(&mut self, feature_id: u16) -> io::Result<Option<u8>> {
        let r = self.call(0x00, 0, &feature_id.to_be_bytes())?;
        Ok(if r[0] == 0 { None } else { Some(r[0]) })
    }
}
