use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::PathBuf};

#[derive(Debug, Serialize, Deserialize, Default, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Einmal ausführen, wenn die Taste gedrückt wird
    #[default]
    Once,
    /// Wiederholen, solange die Taste gehalten wird
    WhileHeld,
    /// Erster Druck startet die Endlosschleife, zweiter stoppt sie
    Toggle,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// Tastenkombination, z. B. "ctrl+shift+t" oder "a"
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Mausklick: left, right, middle, side, extra
    #[serde(skip_serializing_if = "Option::is_none")]
    pub click: Option<String>,
    /// Anzahl der Klicks (Standard 1)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// Pause in Millisekunden
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delay_ms: Option<u64>,
    /// Anzahl der Wiederholungen der verschachtelten `steps`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps: Option<Vec<Step>>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Macro {
    #[serde(default)]
    pub mode: Mode,
    pub steps: Vec<Step>,
}

#[derive(Debug, Serialize, Deserialize, Default)]
pub struct Config {
    #[serde(default)]
    pub keys: BTreeMap<String, Macro>,
}

pub fn config_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .expect("weder XDG_CONFIG_HOME noch HOME gesetzt");
    base.join("g915-hub").join("config.toml")
}

pub const EXAMPLE: &str = r#"# G915 Macro Hub: Makros für G1-G5
#
# Schritte (steps):
#   { key = "ctrl+shift+t" }          Tastenkombination
#   { click = "left", count = 2 }     Mausklick (left/right/middle/side/extra)
#   { delay_ms = 100 }                Pause
#   { repeat = 3, steps = [ ... ] }   Wiederholung
#
# mode: "once" (Standard), "while_held" (solange gehalten), "toggle" (an/aus)

[keys.G1]
steps = [
  { key = "ctrl+c" },
]

# Beispiel Autoklicker (solange G2 gehalten wird) – einkommentieren zum Ausprobieren:
# [keys.G2]
# mode = "while_held"
# steps = [ { click = "left" }, { delay_ms = 50 } ]
"#;

pub fn load() -> Result<Config, String> {
    let path = config_path();
    if !path.exists() {
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(&path, EXAMPLE).map_err(|e| e.to_string())?;
        eprintln!("Beispiel-Konfiguration angelegt: {}", path.display());
    }
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let cfg: Config = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    validate_config(&cfg)?;
    Ok(cfg)
}

pub fn validate_config(cfg: &Config) -> Result<(), String> {
    for (name, m) in &cfg.keys {
        gkey_bit(name).ok_or_else(|| format!("unbekannte Taste '{name}' (erlaubt: G1-G5)"))?;
        for s in &m.steps {
            validate(s)?;
        }
    }
    Ok(())
}

pub fn save(cfg: &Config) -> Result<(), String> {
    validate_config(cfg)?;
    let path = config_path();
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let text = toml::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// "G1" -> Bit-Maske 0x01 usw.
pub fn gkey_bit(name: &str) -> Option<u8> {
    let n: u32 = name.strip_prefix('G')?.parse().ok()?;
    (1..=5).contains(&n).then(|| 1u8 << (n - 1))
}

fn validate(s: &Step) -> Result<(), String> {
    let kinds = [s.key.is_some(), s.click.is_some(), s.delay_ms.is_some(), s.repeat.is_some()];
    if kinds.iter().filter(|b| **b).count() != 1 {
        return Err(format!("Schritt {s:?}: genau eines von key/click/delay_ms/repeat angeben"));
    }
    if let Some(k) = &s.key {
        crate::keys::parse_combo(k)?;
    }
    if let Some(c) = &s.click {
        crate::keys::parse_button(c)?;
    }
    if s.repeat.is_some() {
        for inner in s.steps.as_deref().ok_or("repeat braucht `steps`")? {
            validate(inner)?;
        }
    }
    Ok(())
}
