use evdev::KeyCode;
use std::str::FromStr;

fn alias(name: &str) -> String {
    let n = match name {
        "ctrl" | "control" => "LEFTCTRL",
        "shift" => "LEFTSHIFT",
        "alt" => "LEFTALT",
        "altgr" => "RIGHTALT",
        "super" | "meta" | "win" => "LEFTMETA",
        "enter" | "return" => "ENTER",
        "esc" | "escape" => "ESC",
        "del" | "delete" => "DELETE",
        "pgup" | "pageup" => "PAGEUP",
        "pgdn" | "pagedown" => "PAGEDOWN",
        "plus" => "KPPLUS",
        "period" | "dot" => "DOT",
        other => return format!("KEY_{}", other.to_uppercase()),
    };
    format!("KEY_{n}")
}

/// "ctrl+shift+t" -> [LEFTCTRL, LEFTSHIFT, T] (Reihenfolge = Druckreihenfolge)
pub fn parse_combo(s: &str) -> Result<Vec<KeyCode>, String> {
    s.split('+')
        .map(|part| {
            let name = alias(&part.trim().to_lowercase());
            KeyCode::from_str(&name).map_err(|_| format!("unbekannte Taste '{part}' (in '{s}')"))
        })
        .collect()
}

pub fn parse_button(s: &str) -> Result<KeyCode, String> {
    let name = match s.to_lowercase().as_str() {
        "left" => "BTN_LEFT",
        "right" => "BTN_RIGHT",
        "middle" => "BTN_MIDDLE",
        "side" => "BTN_SIDE",
        "extra" => "BTN_EXTRA",
        _ => return Err(format!("unbekannte Maustaste '{s}' (left/right/middle/side/extra)")),
    };
    KeyCode::from_str(name).map_err(|_| format!("Maustaste '{s}' nicht gefunden"))
}

/// Taste oder Maustaste anhand ihres evdev-Namens ("KEY_F13", "BTN_SIDE").
pub fn key_from_name(name: &str) -> Result<KeyCode, String> {
    let up = name.trim().to_uppercase();
    if !(up.starts_with("KEY_") || up.starts_with("BTN_")) {
        return Err(format!(
            "ungültiger Tastenname '{name}' (erwartet z. B. KEY_F13 oder BTN_SIDE)"
        ));
    }
    KeyCode::from_str(&up).map_err(|_| format!("unbekannte Taste '{name}'"))
}

/// Name zu einem Tastencode, wie ihn die Konfiguration verwendet ("KEY_F13").
pub fn key_name(code: KeyCode) -> String {
    format!("{code:?}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_names_match_config_spelling() {
        assert_eq!(key_name(KeyCode::KEY_F13), "KEY_F13");
        assert_eq!(key_name(KeyCode::BTN_SIDE), "BTN_SIDE");
    }
}
