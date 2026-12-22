use super::{unique_name, validate_config, Config, DeviceCfg, Macro};
use serde::Deserialize;
use std::collections::BTreeMap;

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
