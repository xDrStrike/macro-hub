# Macro Hub

Makros für Tastaturen und Mäuse unter Linux, in Rust. Entstanden als G-Hub-Ersatz für die G-Tasten der Logitech G915.

## Stand
- `crates/hidpp`: minimaler HID++-2.0-Client über `/dev/hidraw` (keine externen Abhängigkeiten)
- `crates/macro-hub-core`: Konfiguration, Tastennamen und Lesen der Eingabegeräte, gemeinsam für Daemon und GUI
- `crates/macro-hubd`: der Daemon
- `crates/macro-hub`: die GUI
- `cargo run --example probe`: prüft, ob GKEY/MKEYS/MR-Features erreichbar sind

## Plan
1. G-Tasten per HID++ (Feature 0x8010) in den Software-Modus schalten und Events lesen
2. Daemon `macro-hubd`: Makros aus TOML per uinput ausführen (systemd-User-Service)
3. GUI zum Erstellen der Makros

## Architektur
Abhängigkeiten: `macro-hubd` und `macro-hub` nutzen `macro-hub-core` und `hidpp`; die GUI hängt nicht vom Daemon ab.

- `macro-hub-core`: `config/` (Datenmodell, Änderungen, altes Format, Prüfung, Datei), `keys` (Tastennamen),
  `input` (evdev-Geräte lesen, Tastenerkennung)
- `hidpp`: Transport und Gerätesuche in `lib.rs`, G-Tasten in `gkeys.rs`
- `macro-hubd`: `engine` (Schritte ausführen über `OutputSink`, uinput), `triggers` (Modi je Taste),
  `supervisor` (ein Thread je Gerät, Neuverbinden, Neuladen), `backend/` (`hidpp`, `evdev`), `shared` (geteilter Zustand)
- `macro-hub`: `app` (Zustand und Ablauf eines Frames), `views/` (Seiten und Leisten), `widgets`,
  `steps_editor`, `theme`, `daemon` (systemd), `device` (Geräteabfrage)

## Protokoll-Notizen (G915, USB, Device-Index 0xff)
- HID++-Node: hidraw-Interface mit Usage Page 0xFF00 und Report-ID 0x10
- Feature 0x8010 (GKEY): `getCount` -> 5; Funktion 2 mit Param `01` schaltet den Software-Modus an
- G-Tasten-Event: `11 ff <idx> 00 <Maske>`; Bit 0..4 = G1..G5, Maske 0 = losgelassen
- Software-Modus beim Beenden wieder abschalten (`gkeys`-Beispiel macht das)
- Läuft parallel zu OpenRGB ohne Konflikt

## Daemon `macro-hubd`
Konfiguration: `~/.config/macro-hub/config.toml` (wird beim ersten Start mit Beispiel angelegt).
Makros liegen als benannte Bibliothek in `[macros."Name"]`, die Tasten verweisen darauf:
`[keys]` mit `G1 = "Name"`. Makros ohne Zuweisung sind erlaubt. Das alte Format `[keys.G1]` wird
beim Laden automatisch übernommen.
Schritte: `key` (Kombi, z. B. `ctrl+shift+t`), `click` (left/right/middle/side/extra, `count`), bei beiden optional `hold_ms` (Haltezeit, Standard 50), oder `action` (`press` / `release`: nur drücken oder loslassen; am Ende eines Laufs wird alles losgelassen),
`delay_ms`, `repeat` + `steps`. Modus pro Taste: `once`, `while_held`, `toggle`.
`MACROHUB_DEBUG=1` gibt rohe G-Tasten-Reports aus.
Änderungen an der Datei (z. B. per GUI gespeichert) übernimmt der Daemon automatisch; bei Fehlern bleiben die alten Makros aktiv.

Installation (Daemon, GUI, Dienst, Menüeintrag und Icon für den aktuellen Benutzer).
Der Befehl installiert das neueste Release.
Benötigt git, Rust (cargo), einen C-Compiler und systemd:
```
curl -fsSL https://raw.githubusercontent.com/xDrStrike/macro-hub/main/install.sh | sh
```
Oder aus einem geklonten Repo:
```
./contrib/install.sh
systemctl --user restart macro-hubd
```
Danach erscheint „Macro Hub“ im Anwendungsmenü.
Voraussetzung: Benutzer in Gruppe `input` (für /dev/hidraw* und /dev/uinput).

## GUI `macro-hub`
`cargo run -p macro-hub` – Makros bearbeiten (G1-G5), Tastenkombis aufnehmen, Speichern schreibt `config.toml`.
In der grafischen Ansicht lassen sich die Kacheln mit der Maus verschieben; bei offenem „+“-Menü wird die nächste Taste oder Maustaste direkt angehängt. Die Folgen-Aufnahme erfasst auch Mausklicks.

Einstellungen: Darstellung (Makro-Editor als Liste oder grafisch, Akzentfarbe, gespeichert in `~/.config/macro-hub/ui.toml`) und Gerät
(Verbindung, Akkuspannung, Protokoll; nur lesende HID++-Abfragen, nur auf der Geräte-Seite),
Daemon (Status, Start/Stopp/Neustart, Autostart über `systemctl --user`, Log) und Über.

## Mehrere Geräte

Tasten muss man nicht abtippen: Unter Einstellungen → Geräte „Taste erkennen“ klicken und die Taste am Gerät drücken.
Makros sind von Geräten getrennt. Die Datei kennt drei Teile:
- `[macros."Name"]` – die Bibliothek
- `[devices.<kurzname>]` – `backend = "hidpp"` (Logitech G-Tasten) oder `"evdev"` (beliebige Tastatur/Maus),
  `match = "Teil des Gerätenamens"`; bei evdev `buttons = ["KEY_F13", "BTN_SIDE"]`
- `[bindings.<kurzname>]` – `G1 = "Name"` bzw. `KEY_F13 = "Name"`

Das evdev-Backend liest nur mit und sperrt das Gerät nicht: Die Taste wirkt zusätzlich weiter in Programmen.
Es werden nur Geräte geöffnet, die in `devices` stehen. `macro-hubd --check` prüft die Datei ohne Hardware.
Tests: `cargo test --workspace`; die uinput-Tests mit Wegwerf-Gerät: `cargo test --workspace -- --ignored`.

## Lizenz

GPL-3.0-or-later, siehe [LICENSE](LICENSE). Die mitgelieferten IBM-Plex-Schriften stehen unter der
SIL Open Font License, siehe [OFL.txt](crates/macro-hub/assets/fonts/OFL.txt).
