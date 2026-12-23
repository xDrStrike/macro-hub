//! Charakterisierung von Dateiformat und Fehlertexten; diese Tests werden nicht mehr geändert.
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
    let table = "[keys.G1]\nmode = \"toggle\"\n[[keys.G1.steps]]\nkey = \"f\"\n[[keys.G1.steps]]\ndelay_ms = 1000\n";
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
    let err = parse("[macros.A]\nsteps = []\n[devices.x]\nbackend = \"evdev\"\nmatch = \"x\"\n[keys]\nG1 = \"A\"\n")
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
    const NONE: &str =
        "Step { key: None, click: None, count: None, action: None, hold_ms: None, delay_ms: None, repeat: None, steps: None }";
    const TWO: &str =
        "Step { key: Some(\"a\"), click: None, count: None, action: None, hold_ms: None, delay_ms: Some(1), repeat: None, steps: None }";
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
