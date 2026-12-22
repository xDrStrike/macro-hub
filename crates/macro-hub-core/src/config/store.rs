use super::{parse, validate_config, Config};
use std::{fs, path::PathBuf};

pub fn config_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .expect("weder XDG_CONFIG_HOME noch HOME gesetzt");
    base.join("macro-hub").join("config.toml")
}

pub const EXAMPLE: &str = r#"# Macro Hub: Makro-Bibliothek, Geräte und Tastenzuweisung
#
# Schritte (steps):
#   { key = "ctrl+shift+t" }          Tastenkombination
#   { click = "left", count = 2 }     Mausklick (left/right/middle/side/extra)
#   { delay_ms = 100 }                Pause
#   { repeat = 3, steps = [ ... ] }   Wiederholung
#
# mode: "once" (Standard), "while_held" (solange gehalten), "toggle" (an/aus)
#
# Geräte: backend "hidpp" (Logitech G-Tasten) oder "evdev" (beliebige Tastatur/Maus,
# nur lesend; die Taste wirkt zusätzlich weiter in Programmen).

[macros."Kopieren"]
steps = [
  { key = "ctrl+c" },
]

[devices.g915]
backend = "hidpp"
match = "G915"
gkeys = 5

[bindings.g915]
G1 = "Kopieren"
"#;

pub fn load() -> Result<Config, String> {
    let path = config_path();
    if !path.exists() {
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(&path, EXAMPLE).map_err(|e| e.to_string())?;
        eprintln!("Beispiel-Konfiguration angelegt: {}", path.display());
    }
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn save(cfg: &Config) -> Result<(), String> {
    validate_config(cfg)?;
    let path = config_path();
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let text = toml::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}
