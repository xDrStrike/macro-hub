use super::*;
use std::collections::BTreeMap;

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
    let e2 =
        parse("[macros.A]\nsteps = []\n[devices.x]\nbackend = \"evdev\"\nmatch = \"x\"\n[bindings.x]\nG1 = \"A\"\n")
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
