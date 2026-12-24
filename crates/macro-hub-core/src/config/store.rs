use super::{parse, validate_config, Config};
use crate::i18n::tf;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub fn config_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .expect("weder XDG_CONFIG_HOME noch HOME gesetzt");
    base.join("macro-hub").join("config.toml")
}

pub(super) const EXAMPLE: &str = r#"# Macro Hub: macro library, devices and key assignments
#
# Steps:
#   { key = "ctrl+shift+t" }          key combo
#   { click = "left", count = 2 }     mouse click (left/right/middle/side/extra)
#   { delay_ms = 100 }                pause
#   { repeat = 3, steps = [ ... ] }   repetition
#
# mode: "once" (default), "while_held", "toggle" (on/off)
#
# Devices: backend "hidpp" (Logitech G-keys) or "evdev" (any keyboard/mouse,
# read only; the key still reaches the focused program as well).

[macros."Copy"]
steps = [
  { key = "ctrl+c" },
]

[devices.g915]
backend = "hidpp"
match = "G915"
gkeys = 5

[bindings.g915]
G1 = "Copy"
"#;

pub fn load() -> Result<Config, String> {
    load_from(&config_path())
}

/// Liest `path`; fehlt die Datei, wird dort die Beispiel-Konfiguration angelegt.
fn load_from(path: &Path) -> Result<Config, String> {
    if !path.exists() {
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(path, EXAMPLE).map_err(|e| e.to_string())?;
        eprintln!(
            "{}",
            tf("log.example_created", &[("path", &path.display().to_string())])
        );
    }
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn save(cfg: &Config) -> Result<(), String> {
    save_to(cfg, &config_path())
}

/// Prüft zuerst; bei ungültiger Konfiguration bleibt die Datei unangetastet.
fn save_to(cfg: &Config, path: &Path) -> Result<(), String> {
    validate_config(cfg)?;
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let text = toml::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eigenes Verzeichnis unter /tmp, wird am Ende wieder entfernt.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(test: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("macro-hub-test-{}-{test}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn missing_file_is_created_with_example() {
        let dir = TempDir::new("example");
        let path = dir.0.join("sub/config.toml");
        let cfg = load_from(&path).unwrap();
        assert_eq!(cfg.bindings["g915"]["G1"], "Copy");
        assert_eq!(fs::read_to_string(&path).unwrap(), EXAMPLE);
    }

    #[test]
    fn parse_errors_name_the_file() {
        let dir = TempDir::new("broken");
        fs::create_dir_all(&dir.0).unwrap();
        let path = dir.0.join("config.toml");
        fs::write(&path, "[macros").unwrap();
        let err = load_from(&path).unwrap_err();
        assert!(err.starts_with(&format!("{}: ", path.display())), "{err}");
    }

    #[test]
    fn save_roundtrips_and_leaves_file_alone_if_invalid() {
        let dir = TempDir::new("save");
        let path = dir.0.join("config.toml");
        let mut cfg = Config::default();
        save_to(&cfg, &path).unwrap();
        let before = fs::read_to_string(&path).unwrap();
        assert_eq!(toml::to_string_pretty(&load_from(&path).unwrap()).unwrap(), before);
        cfg.bindings
            .entry("g915".into())
            .or_default()
            .insert("G1".into(), "fehlt".into());
        assert!(save_to(&cfg, &path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
    }
}
