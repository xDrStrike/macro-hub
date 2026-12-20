# G915-micro-hub

Schlanker G-Hub-Ersatz für Linux, nur für die Logitech G915 (G-Tasten-Makros), in Rust.

## Stand
- `crates/hidpp`: minimaler HID++-2.0-Client über `/dev/hidraw` (keine externen Abhängigkeiten)
- `cargo run --example probe`: prüft, ob GKEY/MKEYS/MR-Features erreichbar sind

## Plan
1. G-Tasten per HID++ (Feature 0x8010) in den Software-Modus schalten und Events lesen
2. Daemon `g915d`: Makros aus TOML per uinput ausführen (systemd-User-Service)
3. GUI zum Erstellen der Makros
