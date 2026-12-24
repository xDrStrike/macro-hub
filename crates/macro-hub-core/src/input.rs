//! Eingabegeräte finden, mitlesen und Tasten erkennen (nur lesend).
use crate::i18n::{t, tf};
use crate::keys::{key_from_name, key_name};
use crate::record::{is_recordable, Stroke};
use evdev::{EventType, KeyCode};
use std::{
    fs, io,
    os::fd::AsRawFd,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
    thread,
    time::Duration,
    time::Instant,
    time::UNIX_EPOCH,
};

/// Namensanfang der eigenen virtuellen Geräte.
const VIRTUAL_PREFIX: &str = "macro-hub";
pub const KEYBOARD_NAME: &str = "macro-hub keyboard";
pub const MOUSE_NAME: &str = "macro-hub mouse";

fn is_own_device(name: &str) -> bool {
    name.starts_with(VIRTUAL_PREFIX)
}

/// `lowercased_needle` muss schon kleingeschrieben sein.
fn name_matches(name: &str, lowercased_needle: &str) -> bool {
    name.to_lowercase().contains(lowercased_needle)
}

/// (Knoten in /dev/input, getrimmter Name) aller Eingabegeräte, nur aus sysfs gelesen.
fn sysfs_inputs() -> impl Iterator<Item = (PathBuf, String)> {
    fs::read_dir("/sys/class/input")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("event"))
        .filter_map(|e| {
            let name = fs::read_to_string(e.path().join("device/name"))
                .ok()?
                .trim()
                .to_string();
            Some((PathBuf::from("/dev/input").join(e.file_name()), name))
        })
}

/// Alle Eingabe-Knoten, deren Name passt (ein Gerät hat oft mehrere: Tastatur, Maus, ...).
/// Gesucht wird nur in sysfs. Eigene virtuelle Geräte ("macro-hub …") sind ausgenommen,
/// damit keine Rückkopplung entsteht.
pub fn find_input_nodes(name_part: &str) -> Vec<(PathBuf, String)> {
    let needle = name_part.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(PathBuf, String)> = sysfs_inputs()
        .filter(|(_, n)| !is_own_device(n) && name_matches(n, &needle))
        .collect();
    found.sort();
    found
}

/// Geöffnete Knoten eines Geräts, gemeinsam gelesen.
pub struct InputNodes(Vec<evdev::Device>);

impl InputNodes {
    /// Bewusst ohne grab(): Tasten wirken weiter wie gewohnt.
    pub fn open(name_part: &str) -> io::Result<(Self, String)> {
        let nodes = find_input_nodes(name_part);
        if nodes.is_empty() {
            let msg = tf("error.no_input_device", &[("name", name_part)]);
            return Err(io::Error::new(io::ErrorKind::NotFound, msg));
        }
        let devs = nodes
            .iter()
            .map(|(p, _)| evdev::Device::open(p))
            .collect::<io::Result<Vec<_>>>()?;
        let label = nodes
            .iter()
            .map(|(p, n)| format!("{n} ({})", p.display()))
            .collect::<Vec<_>>()
            .join(", ");
        Ok((Self(devs), label))
    }

    /// Wartet höchstens `timeout_ms` und liefert (Taste, gedrückt).
    pub fn poll_keys(&mut self, timeout_ms: i32) -> io::Result<Vec<(KeyCode, bool)>> {
        let mut fds: Vec<libc::pollfd> = self
            .0
            .iter()
            .map(|d| libc::pollfd {
                fd: d.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            })
            .collect();
        // SAFETY: `fds` ist ein gültiger Puffer der angegebenen Länge.
        if unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout_ms) } < 0 {
            let e = io::Error::last_os_error();
            return if e.kind() == io::ErrorKind::Interrupted {
                Ok(Vec::new())
            } else {
                Err(e)
            };
        }
        let mut keys = Vec::new();
        for (dev, fd) in self.0.iter_mut().zip(&fds) {
            if fd.revents == 0 {
                continue;
            }
            for ev in dev.fetch_events()? {
                // nur Drücken (1) und Loslassen (0), keine Wiederholungen
                if ev.event_type() == EventType::KEY && (0..=1).contains(&ev.value()) {
                    keys.push((KeyCode::new(ev.code()), ev.value() == 1));
                }
            }
        }
        Ok(keys)
    }
}

/// Alle Tastaturen und Mäuse, ohne die eigenen virtuellen Geräte.
fn keyboards_and_mice() -> Vec<evdev::Device> {
    sysfs_inputs()
        .filter(|(_, n)| !is_own_device(n))
        .filter_map(|(p, _)| evdev::Device::open(p).ok())
        .filter(|d| {
            d.supported_keys()
                .is_some_and(|k| k.contains(KeyCode::KEY_A) || k.contains(KeyCode::BTN_LEFT))
        })
        .collect()
}

/// Liest alle Tastaturen und Mäuse mit, bis `cancel` gesetzt wird oder niemand mehr empfängt. Ohne grab().
/// Die Ereignisse werden nur weitergereicht, nie protokolliert.
pub fn record_keys(cancel: Arc<AtomicBool>) -> Receiver<Result<Stroke, String>> {
    record_from(keyboards_and_mice, cancel)
}

/// Wie `record_keys`; `open` liefert die Geräte, damit Tests keine echten Tastaturen öffnen.
fn record_from(
    open: impl FnOnce() -> Vec<evdev::Device> + Send + 'static,
    cancel: Arc<AtomicBool>,
) -> Receiver<Result<Stroke, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        // je Gerät die gerade gedrückten Tasten
        let mut devs: Vec<(evdev::Device, Vec<KeyCode>)> = open().into_iter().map(|d| (d, Vec::new())).collect();
        let mut last_ms = 0;
        while !cancel.load(Ordering::Relaxed) {
            if devs.is_empty() {
                let _ = tx.send(Err(t("error.no_readable_input").into()));
                return;
            }
            let mut fds: Vec<libc::pollfd> = devs
                .iter()
                .map(|(d, _)| libc::pollfd {
                    fd: d.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                })
                .collect();
            // SAFETY: `fds` ist ein gültiger Puffer der angegebenen Länge.
            if unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, 100) } <= 0 {
                continue;
            }
            let mut strokes = Vec::new();
            let mut index = 0;
            devs.retain_mut(|(dev, held)| {
                let ready = fds[index].revents != 0;
                index += 1;
                if !ready {
                    return true;
                }
                let Ok(events) = dev.fetch_events() else {
                    // Gerät weg (Kabel, Funk): seine Tasten gelten als losgelassen.
                    strokes.extend(held.drain(..).map(|code| Stroke {
                        code,
                        down: false,
                        at_ms: last_ms,
                    }));
                    return false;
                };
                for ev in events {
                    let code = KeyCode::new(ev.code());
                    let is_key = ev.event_type() == EventType::KEY && is_recordable(code);
                    if !is_key || !(0..=1).contains(&ev.value()) {
                        continue; // keine Wiederholungen
                    }
                    let down = ev.value() == 1;
                    if down {
                        held.push(code);
                    } else {
                        held.retain(|c| *c != code);
                    }
                    let since = ev.timestamp().duration_since(UNIX_EPOCH).unwrap_or_default();
                    last_ms = since.as_millis() as u64;
                    strokes.push(Stroke {
                        code,
                        down,
                        at_ms: last_ms,
                    });
                }
                true
            });
            strokes.sort_by_key(|s| s.at_ms);
            for stroke in strokes {
                if tx.send(Ok(stroke)).is_err() {
                    return;
                }
            }
        }
    });
    rx
}

/// "Taste drücken zum Erkennen": wartet auf die erste gedrückte Taste des Geräts.
/// Liefert `Ok(None)` bei Zeitablauf, Abbruch oder Esc. Linke und rechte Maustaste
/// werden ignoriert, weil man sie zum Bedienen der GUI braucht.
pub fn capture_button(
    name_part: String,
    timeout: Duration,
    cancel: Arc<AtomicBool>,
) -> Receiver<Result<Option<String>, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let run = || -> io::Result<Option<String>> {
            let (mut nodes, _) = InputNodes::open(&name_part)?;
            let end = Instant::now() + timeout;
            while Instant::now() < end && !cancel.load(Ordering::Relaxed) {
                for (code, pressed) in nodes.poll_keys(100)? {
                    if !pressed || code == KeyCode::BTN_LEFT || code == KeyCode::BTN_RIGHT {
                        continue;
                    }
                    if code == KeyCode::KEY_ESC {
                        return Ok(None);
                    }
                    let name = key_name(code);
                    if key_from_name(&name).is_ok() {
                        return Ok(Some(name));
                    }
                }
            }
            Ok(None)
        };
        let _ = tx.send(run().map_err(|e| e.to_string()));
    });
    rx
}

/// Namen aller Eingabegeräte (nur aus sysfs gelesen, es wird nichts geöffnet).
pub fn list_input_names() -> Vec<String> {
    let mut names: Vec<String> = sysfs_inputs()
        .map(|(_, n)| n)
        .filter(|n| !n.is_empty() && !is_own_device(n))
        .collect();
    names.sort();
    names.dedup();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_virtual_devices_are_recognised() {
        assert!(is_own_device(KEYBOARD_NAME));
        assert!(is_own_device(MOUSE_NAME));
        assert!(!is_own_device("Logitech G915"));
    }

    #[test]
    fn names_match_as_case_insensitive_substring() {
        assert!(name_matches("Logitech G915 Keyboard", "g915"));
        assert!(!name_matches("Logitech G915", "g502"));
    }

    #[test]
    #[ignore = "braucht /dev/uinput"]
    fn records_press_and_release_of_a_throwaway_keyboard() {
        let mut keys = evdev::AttributeSet::<KeyCode>::new();
        keys.insert(KeyCode::KEY_F13);
        let mut pad = evdev::uinput::VirtualDevice::builder()
            .unwrap()
            .name("g915-test-record")
            .with_keys(&keys)
            .unwrap()
            .build()
            .unwrap();
        thread::sleep(Duration::from_millis(1500)); // udev-Rechte abwarten
        let cancel = Arc::new(AtomicBool::new(false));
        let open = || {
            let nodes = find_input_nodes("g915-test-record");
            nodes.iter().map(|(p, _)| evdev::Device::open(p).unwrap()).collect()
        };
        let rx = record_from(open, cancel.clone());
        thread::sleep(Duration::from_millis(300));
        for value in [1, 0] {
            pad.emit(&[*evdev::KeyEvent::new(KeyCode::KEY_F13, value)]).unwrap();
        }
        for down in [true, false] {
            let stroke = rx.recv_timeout(Duration::from_secs(3)).unwrap().unwrap();
            assert_eq!((stroke.code, stroke.down), (KeyCode::KEY_F13, down));
        }
        cancel.store(true, Ordering::Relaxed);
    }
}
