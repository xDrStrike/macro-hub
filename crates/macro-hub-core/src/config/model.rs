use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Haltezeit von Tasten und Mausklicks ohne eigene Angabe.
pub const DEFAULT_HOLD_MS: u64 = 50;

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

/// Nur drücken oder nur loslassen; ohne Angabe wird angetippt.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Press,
    Release,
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
    /// Nur zusammen mit `key` oder `click`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<Action>,
    /// So lange bleiben Taste oder Mausklick gedrückt, in Millisekunden (Standard: `DEFAULT_HOLD_MS`)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold_ms: Option<u64>,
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

/// Art der Eingabequelle eines Geräts.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Backend {
    /// Logitech HID++ (G-Tasten von Tastaturen)
    Hidpp,
    /// Beliebiges Eingabegerät über evdev (nur lesend, ohne Sperre)
    Evdev,
}

/// Ein Gerät, dessen Tasten Makros auslösen können.
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct DeviceCfg {
    pub backend: Backend,
    /// Teil des Gerätenamens (ohne Groß-/Kleinschreibung), z. B. "G915"
    #[serde(rename = "match")]
    pub match_name: String,
    /// Anzeigename in der GUI (Standard: der Kurzname)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Hidpp: Anzahl der G-Tasten (Standard 5)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gkeys: Option<u8>,
    /// Evdev: Tasten, auf die Makros gelegt werden können, z. B. ["KEY_F13", "BTN_SIDE"]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<String>,
}

impl DeviceCfg {
    pub fn default_g915() -> Self {
        Self {
            backend: Backend::Hidpp,
            match_name: "G915".into(),
            title: None,
            gkeys: Some(5),
            buttons: vec![],
        }
    }

    /// Tasten, die in der GUI für dieses Gerät angeboten werden.
    pub fn button_names(&self) -> Vec<String> {
        match self.backend {
            Backend::Hidpp => (1..=self.gkeys.unwrap_or(5).clamp(1, 32))
                .map(|n| format!("G{n}"))
                .collect(),
            Backend::Evdev => self.buttons.clone(),
        }
    }
}

/// Makro-Bibliothek, Geräte und Tastenzuweisung.
/// Datei: `[macros."Name"]`, `[devices.<kurzname>]`, `[bindings.<kurzname>]` mit `G1 = "Name"`.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Config {
    #[serde(default)]
    pub macros: BTreeMap<String, Macro>,
    #[serde(default)]
    pub devices: BTreeMap<String, DeviceCfg>,
    /// Gerät -> (Taste -> Makroname)
    #[serde(default)]
    pub bindings: BTreeMap<String, BTreeMap<String, String>>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            macros: BTreeMap::new(),
            devices: BTreeMap::from([("g915".to_string(), DeviceCfg::default_g915())]),
            bindings: BTreeMap::new(),
        }
    }
}

/// Freien Namen finden: "Basis", "Basis 2", "Basis 3", ...
pub(super) fn unique_name(macros: &BTreeMap<String, Macro>, base: &str) -> String {
    if !macros.contains_key(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base} {n}"))
        .find(|n| !macros.contains_key(n))
        .unwrap()
}

/// "G1" -> Bit-Maske 1 << 0 usw. (bis G32)
pub(super) fn gkey_bit(name: &str) -> Option<u32> {
    let n: u32 = name.strip_prefix('G')?.parse().ok()?;
    (1..=32).contains(&n).then(|| 1u32 << (n - 1))
}
