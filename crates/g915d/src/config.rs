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

/// Makro-Bibliothek plus Zuweisung der G-Tasten.
/// Datei-Format: `[macros."Name"]` mit mode/steps und `[keys]` mit `G1 = "Name"`.
#[derive(Debug, Serialize, Deserialize, Default)]
pub struct Config {
    #[serde(default)]
    pub macros: BTreeMap<String, Macro>,
    /// Taste ("G1".."G5") -> Makroname
    #[serde(default)]
    pub keys: BTreeMap<String, String>,
}

/// Altes Format: `[keys.G1]` enthielt das Makro direkt.
#[derive(Deserialize)]
#[serde(untagged)]
enum KeyEntry {
    Name(String),
    Legacy(Macro),
}

#[derive(Deserialize, Default)]
struct Raw {
    #[serde(default)]
    macros: BTreeMap<String, Macro>,
    #[serde(default)]
    keys: BTreeMap<String, KeyEntry>,
}

/// Freien Namen finden: "Basis", "Basis 2", "Basis 3", ...
pub fn unique_name(macros: &BTreeMap<String, Macro>, base: &str) -> String {
    if !macros.contains_key(base) {
        return base.to_string();
    }
    (2..).map(|n| format!("{base} {n}")).find(|n| !macros.contains_key(n)).unwrap()
}

pub fn config_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .expect("weder XDG_CONFIG_HOME noch HOME gesetzt");
    base.join("g915-hub").join("config.toml")
}

pub const EXAMPLE: &str = r#"# G915 Macro Hub: Makro-Bibliothek und Tastenzuweisung
#
# Schritte (steps):
#   { key = "ctrl+shift+t" }          Tastenkombination
#   { click = "left", count = 2 }     Mausklick (left/right/middle/side/extra)
#   { delay_ms = 100 }                Pause
#   { repeat = 3, steps = [ ... ] }   Wiederholung
#
# mode: "once" (Standard), "while_held" (solange gehalten), "toggle" (an/aus)

[macros."Kopieren"]
steps = [
  { key = "ctrl+c" },
]

[keys]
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

/// Liest beide Formate; das alte `[keys.G1]`-Format wird in die Bibliothek übernommen.
pub fn parse(text: &str) -> Result<Config, String> {
    let raw: Raw = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut cfg = Config { macros: raw.macros, keys: BTreeMap::new() };
    for (key, entry) in raw.keys {
        match entry {
            KeyEntry::Name(n) => {
                cfg.keys.insert(key, n);
            }
            KeyEntry::Legacy(m) => {
                let name = unique_name(&cfg.macros, &format!("Makro {key}"));
                cfg.macros.insert(name.clone(), m);
                cfg.keys.insert(key, name);
            }
        }
    }
    validate_config(&cfg)?;
    Ok(cfg)
}

pub fn validate_config(cfg: &Config) -> Result<(), String> {
    for (name, m) in &cfg.macros {
        if name.trim().is_empty() {
            return Err("Makroname darf nicht leer sein".into());
        }
        for s in &m.steps {
            validate(s).map_err(|e| format!("Makro '{name}': {e}"))?;
        }
    }
    for (key, name) in &cfg.keys {
        gkey_bit(key).ok_or_else(|| format!("unbekannte Taste '{key}' (erlaubt: G1-G5)"))?;
        if !cfg.macros.contains_key(name) {
            return Err(format!("Taste {key} verweist auf unbekanntes Makro '{name}'"));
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

#[cfg(test)]
mod tests {
    use super::*;

    const LEGACY: &str = r#"
[keys.G1]
mode = "toggle"

[[keys.G1.steps]]
key = "f"

[[keys.G1.steps]]
delay_ms = 1000
"#;

    #[test]
    fn legacy_format_is_migrated_into_library() {
        let cfg = parse(LEGACY).unwrap();
        assert_eq!(cfg.keys["G1"], "Makro G1");
        let m = &cfg.macros["Makro G1"];
        assert_eq!(m.mode, Mode::Toggle);
        assert_eq!(m.steps.len(), 2);
    }

    #[test]
    fn new_format_roundtrips_with_unassigned_macros() {
        let mut cfg = parse(LEGACY).unwrap();
        cfg.macros.insert(
            "Ungenutzt mit Umlaut äöü".into(),
            Macro { mode: Mode::Once, steps: vec![Step { key: Some("a".into()), ..Default::default() }] },
        );
        let text = toml::to_string_pretty(&cfg).unwrap();
        let back = parse(&text).unwrap();
        assert_eq!(back.macros.len(), 2);
        assert!(back.macros.contains_key("Ungenutzt mit Umlaut äöü"));
        assert_eq!(back.keys.len(), 1);
        assert_eq!(back.keys["G1"], "Makro G1");
    }

    #[test]
    fn unknown_reference_is_rejected() {
        let err = parse("[keys]\nG2 = \"gibt es nicht\"\n").unwrap_err();
        assert!(err.contains("unbekanntes Makro"), "{err}");
    }

    #[test]
    fn invalid_key_name_is_rejected() {
        let err = parse("[macros.A]\nsteps = []\n[keys]\nG9 = \"A\"\n").unwrap_err();
        assert!(err.contains("G9"), "{err}");
    }

    #[test]
    fn unique_name_counts_up() {
        let mut m = BTreeMap::new();
        m.insert("Neues Makro".to_string(), Macro { mode: Mode::Once, steps: vec![] });
        assert_eq!(unique_name(&m, "Neues Makro"), "Neues Makro 2");
        assert_eq!(unique_name(&m, "Anderes"), "Anderes");
    }

    #[test]
    fn example_config_is_valid() {
        assert!(parse(EXAMPLE).is_ok());
    }
}
