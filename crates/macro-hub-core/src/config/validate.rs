use super::{gkey_bit, Backend, Config, Step};
use crate::i18n::{t, tf};

pub(super) fn validate_config(cfg: &Config) -> Result<(), String> {
    for (name, m) in &cfg.macros {
        if name.trim().is_empty() {
            return Err(t("error.empty_macro_name").into());
        }
        for s in &m.steps {
            validate(s).map_err(|e| tf("error.macro", &[("name", name), ("error", &e)]))?;
        }
    }
    for (alias, d) in &cfg.devices {
        if alias.trim().is_empty() || d.match_name.trim().is_empty() {
            return Err(tf("error.device_empty", &[("alias", alias)]));
        }
        for b in &d.buttons {
            validate_button(d.backend, b).map_err(|e| tf("error.device", &[("alias", alias), ("error", &e)]))?;
        }
    }
    for (alias, binds) in &cfg.bindings {
        let dev = cfg
            .devices
            .get(alias)
            .ok_or_else(|| tf("error.binding_unknown_device", &[("alias", alias)]))?;
        for (button, name) in binds {
            validate_button(dev.backend, button).map_err(|e| tf("error.device", &[("alias", alias), ("error", &e)]))?;
            if !cfg.macros.contains_key(name) {
                return Err(tf(
                    "error.binding_unknown_macro",
                    &[("alias", alias), ("button", button), ("name", name)],
                ));
            }
        }
    }
    Ok(())
}

fn validate_button(backend: Backend, name: &str) -> Result<(), String> {
    match backend {
        Backend::Hidpp => gkey_bit(name)
            .map(|_| ())
            .ok_or_else(|| tf("error.unknown_gkey", &[("name", name)])),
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
        return Err(tf("error.step_one_kind", &[("step", &format!("{s:?}"))]));
    }
    if s.hold_ms.is_some() && s.key.is_none() && s.click.is_none() {
        return Err(tf("error.step_hold", &[("step", &format!("{s:?}"))]));
    }
    if s.action.is_some() && (s.key.is_none() && s.click.is_none() || s.hold_ms.is_some() || s.count.is_some()) {
        return Err(tf("error.step_action", &[("step", &format!("{s:?}"))]));
    }
    if let Some(k) = &s.key {
        crate::keys::parse_combo(k)?;
    }
    if let Some(c) = &s.click {
        crate::keys::parse_button(c)?;
    }
    if s.repeat.is_some() {
        for inner in s.steps.as_deref().ok_or(t("error.repeat_needs_steps"))? {
            validate(inner)?;
        }
    }
    Ok(())
}
