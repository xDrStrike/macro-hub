# Macro Hub

Macros for keyboards and mice on Linux, written in Rust. It started as a replacement for
Logitech G HUB to drive the G-keys of the Logitech G915.

## Features
- Macros on Logitech G-keys (HID++) or on any key of other keyboards and mice
- Key combos, mouse clicks, pauses, hold times, single press/release and repeats
- Macro types: once, repeat while held, toggle
- List editor or graphical editor with draggable blocks
- Recording of key and mouse sequences
- Background service (systemd) that picks up changes automatically
- Interface in English (US), English (UK) and German

## Installation
This installs the latest release (daemon, GUI, service, menu entry and icon) for the current user.
You need git, Rust (cargo), a C compiler and systemd:
```
curl -fsSL https://raw.githubusercontent.com/xDrStrike/macro-hub/main/install.sh | sh
```
Or from a cloned repository:
```
./contrib/install.sh
systemctl --user restart macro-hubd
```
"Macro Hub" then appears in your application menu.

Requirement: your user is in the `input` group (for `/dev/hidraw*` and `/dev/uinput`).

## GUI `macro-hub`
`cargo run -p macro-hub` – create macros, assign them to keys and save them to `config.toml`.
In the graphical view you can drag the blocks with the mouse. While the "+" menu is open, the next
key or mouse button is added directly. Sequence recording captures mouse clicks as well.

Settings:
- **Appearance:** language, accent color, size and macro editor (list or graphical),
  stored in `~/.config/macro-hub/ui.toml`. The default language is English (US).
- **Devices:** add keyboards and mice.
- **Status:** connection, battery and protocol (read-only HID++ queries).
- **Daemon:** status, start/stop/restart, autostart via `systemctl --user`, and log.
- **About**

## Daemon `macro-hubd`
Configuration: `~/.config/macro-hub/config.toml` (created with an example on first start).
Changes to the file, for example saved by the GUI, are applied automatically. If the file has errors,
the previous macros stay active.

The file has three parts. Macros are independent of devices:
- `[macros."Name"]` – the library; macros don't need to be assigned
- `[devices.<alias>]` – `backend = "hidpp"` (Logitech G-keys) or `"evdev"` (any keyboard or mouse),
  `match = "part of the device name"`; for evdev `buttons = ["KEY_F13", "BTN_SIDE"]`
- `[bindings.<alias>]` – `G1 = "Name"` or `KEY_F13 = "Name"`

The old format `[keys.G1]` is converted automatically when loading.

Steps:
- `key` (combo, e.g. `ctrl+shift+t`) or `click` (left/right/middle/side/extra, `count`), both with an
  optional `hold_ms` (default 50) or `action` (`press` / `release`: only press or release; everything
  still held is released when a run ends)
- `delay_ms`
- `repeat` + `steps`

Modes: `once`, `while_held`, `toggle`.

## Multiple devices
You don't have to type key names: under Settings → Devices, click "Detect key" and press the key on
the device.

The evdev backend only listens and does not grab the device, so the key still reaches the focused
program. Only devices listed in `devices` are opened.

## Development
Crates:
- `crates/hidpp`: minimal HID++ 2.0 client over `/dev/hidraw` (no external dependencies)
- `crates/macro-hub-core`: configuration, key names, input devices and translations, shared by
  daemon and GUI
- `crates/macro-hubd`: the daemon
- `crates/macro-hub`: the GUI

`macro-hubd` and `macro-hub` use `macro-hub-core` and `hidpp`; the GUI does not depend on the daemon.

- `macro-hub-core`: `config/` (data model, changes, old format, validation, file), `keys` (key names),
  `input` (reading evdev devices, key detection), `record`, `blocks`, `i18n`
- `hidpp`: transport and device discovery in `lib.rs`, G-keys in `gkeys.rs`
- `macro-hubd`: `engine` (runs steps through `OutputSink`, uinput), `triggers` (modes per key),
  `supervisor` (one thread per device, reconnect, reload), `backend/` (`hidpp`, `evdev`),
  `shared` (shared state)
- `macro-hub`: `app` (state and frame logic), `views/` (pages and bars), `widgets`, `steps_editor`,
  `graph_editor`, `theme`, `daemon` (systemd), `device` (device queries)

Translations live in `crates/macro-hub-core/locales/`. `en-US.toml` contains every key,
`en-GB.toml` only what differs from it, `de.toml` is the German version. To add a language, copy
`en-US.toml` to `<code>.toml`, set `language.name`, translate and rebuild; it then appears in the
settings. The tests check that the files and the keys used in the code match.

`macro-hubd --check` validates the configuration without hardware. `MACROHUB_DEBUG=1` prints raw
G-key reports. Tests: `cargo test --workspace`; the uinput tests with a throwaway device:
`cargo test --workspace -- --ignored`. `cargo run --example probe` checks whether the
GKEY/MKEYS/MR features are reachable.

### Protocol notes (G915, USB, device index 0xff)
- HID++ node: hidraw interface with usage page 0xFF00 and report ID 0x10
- Feature 0x8010 (GKEY): `getCount` returns 5; function 2 with parameter `01` enables software mode
- G-key event: `11 ff <idx> 00 <mask>`; bits 0..4 = G1..G5, mask 0 = released
- Disable software mode again on exit (the `gkeys` example does this)
- Runs alongside OpenRGB without conflicts

## License
GPL-3.0-or-later, see [LICENSE](LICENSE). The bundled IBM Plex fonts are licensed under the SIL Open
Font License, see [OFL.txt](crates/macro-hub/assets/fonts/OFL.txt).
