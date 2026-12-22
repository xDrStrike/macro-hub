//! Braucht /dev/uinput (Gruppe `input`): `cargo test -p macro-hubd -- --ignored`
//! Erzeugt ein Wegwerf-Eingabegerät und prüft, dass nur gebundene Tasten Makros auslösen.
use evdev::{uinput::VirtualDevice, AttributeSet, EventType, KeyCode, KeyEvent};
use macro_hubd::{config, engine::Output, keys::key_name, runner};
use std::{sync::mpsc, sync::Arc, thread, time::Duration};

#[test]
fn key_names_match_config_spelling() {
    assert_eq!(key_name(KeyCode::KEY_F13), "KEY_F13");
    assert_eq!(key_name(KeyCode::BTN_SIDE), "BTN_SIDE");
}

#[test]
#[ignore = "braucht /dev/uinput"]
fn evdev_button_triggers_only_bound_macro() {
    let mut keys = AttributeSet::<KeyCode>::new();
    keys.insert(KeyCode::KEY_F13);
    keys.insert(KeyCode::KEY_F15);
    let mut pad = VirtualDevice::builder()
        .unwrap()
        .name("g915-test-pad")
        .with_keys(&keys)
        .unwrap()
        .build()
        .unwrap();
    // Erster Knoten mit passendem Namen: die gebundene Taste darf auch auf einem späteren liegen.
    let _first = VirtualDevice::builder()
        .unwrap()
        .name("g915-test-pad other")
        .with_keys(&keys)
        .unwrap()
        .build()
        .unwrap();
    let mut second = VirtualDevice::builder()
        .unwrap()
        .name("g915-test-pad second")
        .with_keys(&keys)
        .unwrap()
        .build()
        .unwrap();

    let out = Arc::new(Output::with_names("g915-test-out keyboard", "g915-test-out mouse").unwrap());
    // Wichtig: mit eigenem Gerät in `devices` wird KEIN Standard-g915 (HID++) angelegt.
    let cfg = config::parse(
        r#"
[macros.M]
steps = [ { key = "f14" } ]
[devices.pad]
backend = "evdev"
match = "g915-test-pad"
buttons = ["KEY_F13", "KEY_F15"]
[bindings.pad]
KEY_F13 = "M"
"#,
    )
    .unwrap();
    assert!(!cfg.devices.contains_key("g915"));
    let shared = runner::Shared::new(cfg, out);
    runner::spawn_missing(&shared);

    let (path, _) = runner::find_input_nodes("g915-test-out keyboard")
        .into_iter()
        .next()
        .expect("Ausgabegerät fehlt");
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        // Direkt nach dem Anlegen setzt udev erst die Rechte des Geräteknotens: kurz wiederholen.
        let mut rd = (0..50)
            .find_map(|_| {
                evdev::Device::open(&path).ok().or_else(|| {
                    thread::sleep(Duration::from_millis(100));
                    None
                })
            })
            .expect("Ausgabegerät nicht lesbar");
        loop {
            for ev in rd.fetch_events().unwrap() {
                if ev.event_type() == EventType::KEY && ev.code() == KeyCode::KEY_F14.0 && ev.value() == 1 {
                    let _ = tx.send(());
                }
            }
        }
    });

    let tap = |pad: &mut VirtualDevice, k: KeyCode| {
        pad.emit(&[*KeyEvent::new(k, 1)]).unwrap();
        pad.emit(&[*KeyEvent::new(k, 0)]).unwrap();
    };
    // Das Backend wiederholt den Verbindungsversuch alle 3 s, falls udev noch nicht fertig war.
    thread::sleep(Duration::from_millis(4500));

    tap(&mut pad, KeyCode::KEY_F15); // nicht gebunden
    assert!(
        rx.recv_timeout(Duration::from_millis(1000)).is_err(),
        "ungebundene Taste hat ein Makro ausgelöst"
    );

    tap(&mut second, KeyCode::KEY_F13); // gebunden
    assert!(
        rx.recv_timeout(Duration::from_secs(6)).is_ok(),
        "gebundene Taste hat kein Makro ausgelöst"
    );
}

#[test]
#[ignore = "braucht /dev/uinput"]
fn capture_reports_pressed_key_and_skips_left_click() {
    let mut keys = AttributeSet::<KeyCode>::new();
    keys.insert(KeyCode::BTN_LEFT);
    keys.insert(KeyCode::BTN_SIDE);
    let mut mouse = VirtualDevice::builder()
        .unwrap()
        .name("g915-test-learn")
        .with_keys(&keys)
        .unwrap()
        .build()
        .unwrap();
    thread::sleep(Duration::from_millis(1500)); // udev-Rechte abwarten

    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let rx = runner::capture_button("g915-test-learn".into(), Duration::from_secs(5), cancel.clone());
    thread::sleep(Duration::from_millis(300));
    for k in [KeyCode::BTN_LEFT, KeyCode::BTN_SIDE] {
        mouse.emit(&[*KeyEvent::new(k, 1)]).unwrap();
        mouse.emit(&[*KeyEvent::new(k, 0)]).unwrap();
    }
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(6)).unwrap(),
        Ok(Some("BTN_SIDE".into()))
    );

    let rx = runner::capture_button("g915-test-learn".into(), Duration::from_millis(500), cancel);
    assert_eq!(rx.recv_timeout(Duration::from_secs(3)).unwrap(), Ok(None));
}
