//! Braucht /dev/uinput (Gruppe `input`): `cargo test --workspace -- --ignored`
//! Erzeugt ein Wegwerf-Eingabegerät und prüft die Tastenerkennung.
use evdev::{uinput::VirtualDevice, AttributeSet, KeyCode, KeyEvent};
use macro_hub_core::input::capture_button;
use std::{sync::Arc, thread, time::Duration};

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
    let rx = capture_button("g915-test-learn".into(), Duration::from_secs(5), cancel.clone());
    thread::sleep(Duration::from_millis(300));
    for k in [KeyCode::BTN_LEFT, KeyCode::BTN_SIDE] {
        mouse.emit(&[*KeyEvent::new(k, 1)]).unwrap();
        mouse.emit(&[*KeyEvent::new(k, 0)]).unwrap();
    }
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(6)).unwrap(),
        Ok(Some("BTN_SIDE".into()))
    );

    let rx = capture_button("g915-test-learn".into(), Duration::from_millis(500), cancel);
    assert_eq!(rx.recv_timeout(Duration::from_secs(3)).unwrap(), Ok(None));
}
