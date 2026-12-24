//! Änderungen an der Konfiguration, wie die GUI sie vornimmt.
use super::{unique_name, Backend, Config, DeviceCfg, Macro, Mode, Step};
use crate::i18n::{t, tf};

#[derive(Debug, PartialEq, Eq)]
pub enum RenameError {
    Empty,
    Taken,
}

/// Eingabefeld "KEY_F13, BTN_SIDE" in Tastennamen zerlegen.
pub fn parse_button_list(text: &str) -> Vec<String> {
    text.split(',')
        .map(|b| b.trim().to_uppercase())
        .filter(|b| !b.is_empty())
        .collect()
}

/// Kurzname eines Geräts: nur Buchstaben, Ziffern, - und _
pub fn is_valid_alias(alias: &str) -> bool {
    !alias.is_empty() && alias.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

impl Config {
    /// Name des Makros auf dieser Taste.
    pub fn owner(&self, alias: &str, button: &str) -> Option<&str> {
        self.bindings.get(alias).and_then(|b| b.get(button)).map(String::as_str)
    }

    pub fn bound_macro(&self, alias: &str, button: &str) -> Option<&Macro> {
        self.owner(alias, button).and_then(|n| self.macros.get(n))
    }

    /// Alle (Gerät, Taste), auf denen das Makro liegt.
    pub fn usages<'a>(&'a self, name: &str) -> Vec<(&'a str, &'a str)> {
        let mut used = Vec::new();
        for (alias, b) in &self.bindings {
            for (btn, n) in b {
                if n == name {
                    used.push((alias.as_str(), btn.as_str()));
                }
            }
        }
        used
    }

    /// Legt ein neues Makro an und liefert seinen Namen.
    pub fn add_macro(&mut self) -> String {
        let name = unique_name(&self.macros, t("macro.new_name"));
        self.macros.insert(
            name.clone(),
            Macro {
                mode: Mode::Once,
                steps: vec![Step {
                    key: Some(String::new()),
                    ..Default::default()
                }],
            },
        );
        name
    }

    /// `new` ist schon getrimmt. Zuweisungen wandern mit.
    pub fn rename_macro(&mut self, old: &str, new: &str) -> Result<(), RenameError> {
        if new == old {
            return Ok(());
        }
        if new.is_empty() {
            return Err(RenameError::Empty);
        }
        if self.macros.contains_key(new) {
            return Err(RenameError::Taken);
        }
        if let Some(m) = self.macros.remove(old) {
            self.macros.insert(new.to_string(), m);
        }
        for b in self.bindings.values_mut() {
            for v in b.values_mut() {
                if v == old {
                    *v = new.to_string();
                }
            }
        }
        Ok(())
    }

    /// Kopie ohne Zuweisungen; liefert den Namen der Kopie.
    pub fn duplicate_macro(&mut self, name: &str) -> Option<String> {
        let m = self.macros.get(name).cloned()?;
        let copy = unique_name(&self.macros, &tf("macro.copy_name", &[("name", name)]));
        self.macros.insert(copy.clone(), m);
        Some(copy)
    }

    pub fn delete_macro(&mut self, name: &str) {
        self.macros.remove(name);
        for b in self.bindings.values_mut() {
            b.retain(|_, v| v != name);
        }
        self.bindings.retain(|_, b| !b.is_empty());
    }

    /// Belegt die Taste, auch wenn schon ein anderes Makro darauf liegt.
    pub fn assign(&mut self, alias: &str, button: &str, name: &str) {
        self.bindings
            .entry(alias.to_string())
            .or_default()
            .insert(button.to_string(), name.to_string());
    }

    pub fn unassign(&mut self, alias: &str, button: &str) {
        if let Some(b) = self.bindings.get_mut(alias) {
            b.remove(button);
        }
        self.bindings.retain(|_, b| !b.is_empty());
    }

    pub fn add_evdev_device(&mut self, alias: &str, match_name: &str) {
        self.devices.insert(
            alias.to_string(),
            DeviceCfg {
                backend: Backend::Evdev,
                match_name: match_name.to_string(),
                title: None,
                gkeys: None,
                buttons: vec![],
            },
        );
    }

    /// Nimmt eine erkannte Taste auf; liefert die Liste, `None` bei unbekanntem Gerät.
    pub fn add_button(&mut self, alias: &str, button: &str) -> Option<&[String]> {
        let d = self.devices.get_mut(alias)?;
        if !d.buttons.iter().any(|b| b == button) {
            d.buttons.push(button.to_string());
        }
        Some(&d.buttons)
    }

    /// Entfernt das Gerät samt seinen Zuweisungen.
    pub fn remove_device(&mut self, alias: &str) {
        self.devices.remove(alias);
        self.bindings.remove(alias);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zwei Geräte; "A" liegt auf beiden, "B" nur auf g915.
    fn sample() -> Config {
        let mut cfg = Config::default();
        for name in ["A", "B"] {
            let m = Macro {
                mode: Mode::Once,
                steps: vec![],
            };
            cfg.macros.insert(name.into(), m);
        }
        cfg.add_evdev_device("pad", "Pad");
        cfg.assign("pad", "KEY_F13", "A");
        cfg.assign("g915", "G1", "A");
        cfg.assign("g915", "G2", "B");
        cfg
    }

    #[test]
    fn lookups_follow_the_bindings() {
        let cfg = sample();
        assert_eq!(cfg.owner("g915", "G2"), Some("B"));
        assert_eq!(cfg.owner("g915", "G3"), None);
        assert_eq!(cfg.owner("nix", "G1"), None);
        assert!(cfg.bound_macro("pad", "KEY_F13").is_some());
        assert!(cfg.bound_macro("pad", "KEY_F14").is_none());
        assert_eq!(cfg.usages("A"), vec![("g915", "G1"), ("pad", "KEY_F13")]);
        assert!(cfg.usages("C").is_empty());
    }

    #[test]
    fn add_macro_counts_up() {
        let mut cfg = Config::default();
        assert_eq!(cfg.add_macro(), "New macro");
        assert_eq!(cfg.add_macro(), "New macro 2");
        let m = &cfg.macros["New macro"];
        assert_eq!(m.mode, Mode::Once);
        assert_eq!(m.steps.len(), 1);
        assert_eq!(m.steps[0].key.as_deref(), Some(""));
    }

    #[test]
    fn rename_moves_bindings_on_all_devices() {
        let mut cfg = sample();
        assert_eq!(cfg.rename_macro("A", "C"), Ok(()));
        assert!(!cfg.macros.contains_key("A") && cfg.macros.contains_key("C"));
        assert_eq!(cfg.usages("C"), vec![("g915", "G1"), ("pad", "KEY_F13")]);
        assert_eq!(cfg.owner("g915", "G2"), Some("B"));
    }

    #[test]
    fn rejected_or_unchanged_rename_changes_nothing() {
        let mut cfg = sample();
        let before = toml::to_string_pretty(&cfg).unwrap();
        assert_eq!(cfg.rename_macro("A", ""), Err(RenameError::Empty));
        assert_eq!(cfg.rename_macro("A", "B"), Err(RenameError::Taken));
        assert_eq!(cfg.rename_macro("A", "A"), Ok(()));
        assert_eq!(toml::to_string_pretty(&cfg).unwrap(), before);
    }

    #[test]
    fn duplicate_copies_without_bindings() {
        let mut cfg = sample();
        assert_eq!(cfg.duplicate_macro("A").as_deref(), Some("A copy"));
        assert_eq!(cfg.duplicate_macro("A").as_deref(), Some("A copy 2"));
        assert!(cfg.usages("A copy").is_empty());
        assert_eq!(cfg.duplicate_macro("nix"), None);
    }

    #[test]
    fn delete_and_unassign_drop_empty_maps() {
        let mut cfg = sample();
        cfg.delete_macro("A");
        assert!(!cfg.macros.contains_key("A"));
        assert!(!cfg.bindings.contains_key("pad"));
        assert_eq!(cfg.owner("g915", "G1"), None);
        cfg.unassign("g915", "G2");
        assert!(cfg.bindings.is_empty());
    }

    #[test]
    fn assign_takes_over_an_occupied_button() {
        let mut cfg = sample();
        cfg.assign("g915", "G1", "B");
        assert_eq!(cfg.owner("g915", "G1"), Some("B"));
    }

    #[test]
    fn devices_and_buttons() {
        let mut cfg = sample();
        cfg.add_evdev_device("neu", "Maus");
        let d = &cfg.devices["neu"];
        assert_eq!((d.backend, d.match_name.as_str()), (Backend::Evdev, "Maus"));
        assert!(d.title.is_none() && d.gkeys.is_none() && d.buttons.is_empty());
        assert_eq!(cfg.add_button("neu", "BTN_SIDE").unwrap(), ["BTN_SIDE"]);
        assert_eq!(cfg.add_button("neu", "BTN_SIDE").unwrap(), ["BTN_SIDE"]);
        assert!(cfg.add_button("nix", "BTN_SIDE").is_none());
        cfg.remove_device("pad");
        assert!(!cfg.devices.contains_key("pad"));
        assert!(!cfg.bindings.contains_key("pad"));
    }

    #[test]
    fn button_list_and_alias() {
        assert_eq!(parse_button_list(" key_f13, ,btn_side "), ["KEY_F13", "BTN_SIDE"]);
        assert!(is_valid_alias("num-pad_2"));
        for bad in ["", "a b", "ä"] {
            assert!(!is_valid_alias(bad), "{bad}");
        }
    }
}
