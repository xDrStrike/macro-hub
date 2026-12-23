use super::{gkey_bit, Backend, Config, Step};

pub(super) fn validate_config(cfg: &Config) -> Result<(), String> {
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
    if s.hold_ms.is_some() && s.key.is_none() && s.click.is_none() {
        return Err(format!("Schritt {s:?}: hold_ms geht nur mit key oder click"));
    }
    if s.action.is_some() && (s.key.is_none() && s.click.is_none() || s.hold_ms.is_some() || s.count.is_some()) {
        return Err(format!(
            "Schritt {s:?}: action geht nur mit key oder click, ohne hold_ms und count"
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
