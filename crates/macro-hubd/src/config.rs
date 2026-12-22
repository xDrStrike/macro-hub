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

/// Altes Format: `[keys.G1]` enthielt das Makro direkt, `[keys] G1 = "Name"` verwies darauf.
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
    devices: BTreeMap<String, DeviceCfg>,
    #[serde(default)]
    bindings: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    keys: BTreeMap<String, KeyEntry>,
}

/// Freien Namen finden: "Basis", "Basis 2", "Basis 3", ...
pub fn unique_name(macros: &BTreeMap<String, Macro>, base: &str) -> String {
    if !macros.contains_key(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base} {n}"))
        .find(|n| !macros.contains_key(n))
        .unwrap()
}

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

/// Liest das aktuelle und das alte Format. Alte `[keys]` landen bei Gerät `g915`.
pub fn parse(text: &str) -> Result<Config, String> {
    let raw: Raw = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut cfg = Config {
        macros: raw.macros,
        devices: raw.devices,
        bindings: raw.bindings,
    };
    for (key, entry) in raw.keys {
        let name = match entry {
            KeyEntry::Name(n) => n,
            KeyEntry::Legacy(m) => {
                let name = unique_name(&cfg.macros, &format!("Makro {key}"));
                cfg.macros.insert(name.clone(), m);
                name
            }
        };
        cfg.bindings
            .entry("g915".into())
            .or_default()
            .entry(key)
            .or_insert(name);
    }
    if cfg.devices.is_empty() {
        cfg.devices.insert("g915".into(), DeviceCfg::default_g915());
    }
    cfg.bindings.retain(|_, b| !b.is_empty());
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
    for (alias, d) in &cfg.devices {
        if alias.trim().is_empty() || d.match_name.trim().is_empty() {
            return Err(format!("Gerät '{alias}': Kurzname und match dürfen nicht leer sein"));
        }
        for b in &d.buttons {
            validate_button(d.backend, b).map_err(|e| format!("Gerät '{alias}': {e}"))?;
        }
    }
    for (alias, binds) in &cfg.bindings {
        let dev = cfg
            .devices
            .get(alias)
            .ok_or_else(|| format!("Zuweisung für unbekanntes Gerät '{alias}'"))?;
        for (button, name) in binds {
            validate_button(dev.backend, button).map_err(|e| format!("Gerät '{alias}': {e}"))?;
            if !cfg.macros.contains_key(name) {
                return Err(format!("{alias}/{button} verweist auf unbekanntes Makro '{name}'"));
            }
        }
    }
    Ok(())
}

fn validate_button(backend: Backend, name: &str) -> Result<(), String> {
    match backend {
        Backend::Hidpp => gkey_bit(name)
            .map(|_| ())
            .ok_or_else(|| format!("unbekannte Taste '{name}' (erlaubt: G1-G32)")),
        Backend::Evdev => crate::keys::key_from_name(name).map(|_| ()),
    }
}

pub fn save(cfg: &Config) -> Result<(), String> {
    validate_config(cfg)?;
    let path = config_path();
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let text = toml::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// "G1" -> Bit-Maske 1 << 0 usw. (bis G32)
pub fn gkey_bit(name: &str) -> Option<u32> {
    let n: u32 = name.strip_prefix('G')?.parse().ok()?;
    (1..=32).contains(&n).then(|| 1u32 << (n - 1))
}

fn validate(s: &Step) -> Result<(), String> {
    let kinds = [
        s.key.is_some(),
        s.click.is_some(),
        s.delay_ms.is_some(),
        s.repeat.is_some(),
    ];
    if kinds.iter().filter(|b| **b).count() != 1 {
        return Err(format!(
            "Schritt {s:?}: genau eines von key/click/delay_ms/repeat angeben"
        ));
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

    const LEGACY_TABLE: &str = r#"
[keys.G1]
mode = "toggle"

[[keys.G1.steps]]
key = "f"

[[keys.G1.steps]]
delay_ms = 1000
"#;

    #[test]
    fn legacy_table_format_is_migrated_to_g915_bindings() {
        let cfg = parse(LEGACY_TABLE).unwrap();
        assert_eq!(cfg.bindings["g915"]["G1"], "Makro G1");
        assert_eq!(cfg.macros["Makro G1"].mode, Mode::Toggle);
        assert_eq!(cfg.macros["Makro G1"].steps.len(), 2);
        assert_eq!(cfg.devices["g915"].backend, Backend::Hidpp);
    }

    #[test]
    fn previous_reference_format_is_migrated() {
        let cfg = parse("[macros.A]\nsteps = []\n[keys]\nG2 = \"A\"\n").unwrap();
        assert_eq!(cfg.bindings["g915"]["G2"], "A");
        assert!(cfg.devices.contains_key("g915"));
    }

    #[test]
    fn new_format_roundtrips_with_evdev_device_and_unassigned_macro() {
        let mut cfg = parse(LEGACY_TABLE).unwrap();
        cfg.macros.insert(
            "Ungenutzt mit Umlaut äöü".into(),
            Macro {
                mode: Mode::Once,
                steps: vec![Step {
                    key: Some("a".into()),
                    ..Default::default()
                }],
            },
        );
        cfg.devices.insert(
            "numpad".into(),
            DeviceCfg {
                backend: Backend::Evdev,
                match_name: "Numpad".into(),
                title: Some("Zahlenblock".into()),
                gkeys: None,
                buttons: vec!["KEY_F13".into(), "BTN_SIDE".into()],
            },
        );
        cfg.bindings
            .entry("numpad".into())
            .or_default()
            .insert("KEY_F13".into(), "Makro G1".into());
        let text = toml::to_string_pretty(&cfg).unwrap();
        let back = parse(&text).unwrap();
        assert_eq!(back.macros.len(), 2);
        assert_eq!(back.devices["numpad"].buttons, vec!["KEY_F13", "BTN_SIDE"]);
        assert_eq!(back.bindings["numpad"]["KEY_F13"], "Makro G1");
        assert_eq!(back.bindings["g915"]["G1"], "Makro G1");
    }

    #[test]
    fn unknown_device_in_bindings_is_rejected() {
        let err = parse("[macros.A]\nsteps = []\n[bindings.fehlt]\nG1 = \"A\"\n").unwrap_err();
        assert!(err.contains("unbekanntes Gerät"), "{err}");
    }

    #[test]
    fn unknown_macro_reference_is_rejected() {
        let err = parse("[bindings.g915]\nG2 = \"gibt es nicht\"\n").unwrap_err();
        assert!(err.contains("unbekanntes Makro"), "{err}");
    }

    #[test]
    fn button_names_are_checked_per_backend() {
        let e1 = parse("[macros.A]\nsteps = []\n[bindings.g915]\nKEY_F13 = \"A\"\n").unwrap_err();
        assert!(e1.contains("KEY_F13"), "{e1}");
        let e2 = parse(
            "[macros.A]\nsteps = []\n[devices.x]\nbackend = \"evdev\"\nmatch = \"x\"\n[bindings.x]\nG1 = \"A\"\n",
        )
        .unwrap_err();
        assert!(e2.contains("G1"), "{e2}");
    }

    #[test]
    fn empty_file_gets_default_g915_device() {
        let cfg = parse("").unwrap();
        assert_eq!(cfg.devices["g915"].gkeys, Some(5));
        assert_eq!(cfg.devices["g915"].button_names(), vec!["G1", "G2", "G3", "G4", "G5"]);
    }

    #[test]
    fn gkey_bits_cover_up_to_32() {
        assert_eq!(gkey_bit("G1"), Some(1));
        assert_eq!(gkey_bit("G5"), Some(16));
        assert_eq!(gkey_bit("G32"), Some(1 << 31));
        assert_eq!(gkey_bit("G33"), None);
        assert_eq!(gkey_bit("G0"), None);
    }

    #[test]
    fn unique_name_counts_up() {
        let mut m = BTreeMap::new();
        m.insert(
            "Neues Makro".to_string(),
            Macro {
                mode: Mode::Once,
                steps: vec![],
            },
        );
        assert_eq!(unique_name(&m, "Neues Makro"), "Neues Makro 2");
        assert_eq!(unique_name(&m, "Anderes"), "Anderes");
    }

    #[test]
    fn example_config_is_valid() {
        let cfg = parse(EXAMPLE).unwrap();
        assert_eq!(cfg.bindings["g915"]["G1"], "Kopieren");
    }
}

/// Charakterisierung von Dateiformat und Fehlertexten; diese Tests werden nicht mehr geändert.
#[cfg(test)]
mod golden {
    use super::{parse, Backend, Config, DeviceCfg, Macro, Mode, Step};

    const GOLDEN: &str = r#"[macros.Alles]
mode = "once"

[[macros.Alles.steps]]
key = "ctrl+shift+t"

[[macros.Alles.steps]]
click = "left"
count = 2

[[macros.Alles.steps]]
repeat = 3

[[macros.Alles.steps.steps]]
delay_ms = 100

[[macros.Alles.steps.steps]]
repeat = 2

[[macros.Alles.steps.steps.steps]]
key = "a"

[macros.Halten]
mode = "while_held"

[[macros.Halten.steps]]
delay_ms = 5

[macros."Umschalten ungenutzt äöü"]
mode = "toggle"

[[macros."Umschalten ungenutzt äöü".steps]]
delay_ms = 5

[devices.g915]
backend = "hidpp"
match = "G915"
title = "Tastatur"
gkeys = 5

[devices.numpad]
backend = "evdev"
match = "Numpad"
title = "Zahlenblock"
buttons = [
    "KEY_F13",
    "BTN_SIDE",
]

[bindings.g915]
G1 = "Alles"

[bindings.numpad]
KEY_F13 = "Halten"
"#;

    const GOLDEN_LEGACY_TABLE: &str = r#"[macros."Makro G1"]
mode = "toggle"

[[macros."Makro G1".steps]]
key = "f"

[[macros."Makro G1".steps]]
delay_ms = 1000

[devices.g915]
backend = "hidpp"
match = "G915"
gkeys = 5

[bindings.g915]
G1 = "Makro G1"
"#;

    const GOLDEN_LEGACY_REFERENCE: &str = r#"[macros.A]
mode = "once"
steps = []

[devices.g915]
backend = "hidpp"
match = "G915"
gkeys = 5

[bindings.g915]
G2 = "A"
"#;

    fn text(cfg: &Config) -> String {
        toml::to_string_pretty(cfg).unwrap()
    }

    fn key(k: &str) -> Step {
        Step {
            key: Some(k.into()),
            ..Default::default()
        }
    }

    fn delay(ms: u64) -> Step {
        Step {
            delay_ms: Some(ms),
            ..Default::default()
        }
    }

    fn repeat(n: u32, steps: Vec<Step>) -> Step {
        Step {
            repeat: Some(n),
            steps: Some(steps),
            ..Default::default()
        }
    }

    #[test]
    fn serialised_text_is_exact() {
        let mut cfg = Config::default();
        let click = Step {
            click: Some("left".into()),
            count: Some(2),
            ..Default::default()
        };
        let nested = repeat(3, vec![delay(100), repeat(2, vec![key("a")])]);
        for (name, mode, steps) in [
            ("Alles", Mode::Once, vec![key("ctrl+shift+t"), click, nested]),
            ("Halten", Mode::WhileHeld, vec![delay(5)]),
            ("Umschalten ungenutzt äöü", Mode::Toggle, vec![delay(5)]),
        ] {
            cfg.macros.insert(name.into(), Macro { mode, steps });
        }
        cfg.devices.get_mut("g915").unwrap().title = Some("Tastatur".into());
        cfg.devices.insert(
            "numpad".into(),
            DeviceCfg {
                backend: Backend::Evdev,
                match_name: "Numpad".into(),
                title: Some("Zahlenblock".into()),
                gkeys: None,
                buttons: vec!["KEY_F13".into(), "BTN_SIDE".into()],
            },
        );
        for (alias, button, name) in [("g915", "G1", "Alles"), ("numpad", "KEY_F13", "Halten")] {
            cfg.bindings
                .entry(alias.into())
                .or_default()
                .insert(button.into(), name.into());
        }
        assert_eq!(text(&cfg), GOLDEN);
        assert_eq!(text(&parse(GOLDEN).unwrap()), GOLDEN);
    }

    #[test]
    fn legacy_formats_serialise_exactly() {
        let table =
            "[keys.G1]\nmode = \"toggle\"\n[[keys.G1.steps]]\nkey = \"f\"\n[[keys.G1.steps]]\ndelay_ms = 1000\n";
        for (old, new) in [
            (table, GOLDEN_LEGACY_TABLE),
            ("[macros.A]\nsteps = []\n[keys]\nG2 = \"A\"\n", GOLDEN_LEGACY_REFERENCE),
        ] {
            assert_eq!(text(&parse(old).unwrap()), new);
            assert_eq!(text(&parse(new).unwrap()), new);
        }
    }

    #[test]
    fn legacy_macro_gets_a_free_name() {
        let cfg = parse("[macros.\"Makro G1\"]\nsteps = []\n[keys.G1]\nsteps = []\n").unwrap();
        assert_eq!(cfg.bindings["g915"]["G1"], "Makro G1 2");
        assert_eq!(cfg.macros.len(), 2);
    }

    #[test]
    fn explicit_binding_wins_over_legacy_keys() {
        let cfg = parse("[macros.A]\nsteps = []\n[bindings.g915]\nG1 = \"A\"\n[keys.G1]\nsteps = []\n").unwrap();
        assert_eq!(cfg.bindings["g915"]["G1"], "A");
        assert!(cfg.macros.contains_key("Makro G1"));
    }

    #[test]
    fn legacy_keys_need_a_g915_device() {
        let err =
            parse("[macros.A]\nsteps = []\n[devices.x]\nbackend = \"evdev\"\nmatch = \"x\"\n[keys]\nG1 = \"A\"\n")
                .unwrap_err();
        assert_eq!(err, "Zuweisung für unbekanntes Gerät 'g915'");
    }

    #[test]
    fn unknown_tables_are_ignored_but_unknown_fields_are_not() {
        assert!(parse("[irgendwas]\na = 1\n").is_ok());
        for t in [
            "[macros.A]\nsteps = [ { key = \"a\", extra = 1 } ]\n",
            "[macros.A]\nsteps = []\nextra = 1\n",
            "[devices.x]\nbackend = \"evdev\"\nmatch = \"x\"\nextra = 1\n",
        ] {
            let err = parse(t).unwrap_err();
            assert!(err.contains("unknown field"), "{err}");
        }
    }

    #[test]
    fn validation_error_strings_are_exact() {
        const NONE: &str = "Step { key: None, click: None, count: None, delay_ms: None, repeat: None, steps: None }";
        const TWO: &str =
            "Step { key: Some(\"a\"), click: None, count: None, delay_ms: Some(1), repeat: None, steps: None }";
        let kinds = |s: &str| format!("Makro 'A': Schritt {s}: genau eines von key/click/delay_ms/repeat angeben");
        let step = |s: &str| format!("[macros.A]\nsteps = [ {s} ]\n");
        for (input, expected) in [
            (step("{}"), kinds(NONE)),
            (step("{ key = \"a\", delay_ms = 1 }"), kinds(TWO)),
            (step("{ repeat = 2, steps = [ {} ] }"), kinds(NONE)),
            (step("{ repeat = 2 }"), "Makro 'A': repeat braucht `steps`".into()),
            (
                step("{ key = \"zzz\" }"),
                "Makro 'A': unbekannte Taste 'zzz' (in 'zzz')".into(),
            ),
            (
                step("{ click = \"zzz\" }"),
                "Makro 'A': unbekannte Maustaste 'zzz' (left/right/middle/side/extra)".into(),
            ),
            (
                "[macros.\" \"]\nsteps = []\n".into(),
                "Makroname darf nicht leer sein".into(),
            ),
            (
                "[devices.x]\nbackend = \"evdev\"\nmatch = \" \"\n".into(),
                "Gerät 'x': Kurzname und match dürfen nicht leer sein".into(),
            ),
            (
                "[devices.x]\nbackend = \"evdev\"\nmatch = \"x\"\nbuttons = [\"F13\"]\n".into(),
                "Gerät 'x': ungültiger Tastenname 'F13' (erwartet z. B. KEY_F13 oder BTN_SIDE)".into(),
            ),
            (
                "[macros.A]\nsteps = []\n[bindings.g915]\nKEY_F13 = \"A\"\n".into(),
                "Gerät 'g915': unbekannte Taste 'KEY_F13' (erlaubt: G1-G32)".into(),
            ),
            (
                "[bindings.g915]\nG2 = \"nix\"\n".into(),
                "g915/G2 verweist auf unbekanntes Makro 'nix'".into(),
            ),
            (
                "[macros.A]\nsteps = []\n[bindings.fehlt]\nG1 = \"A\"\n".into(),
                "Zuweisung für unbekanntes Gerät 'fehlt'".into(),
            ),
        ] {
            assert_eq!(parse(&input).unwrap_err(), expected, "{input}");
        }
    }
}
