use evdev::{uinput::VirtualDevice, AttributeSet, KeyCode, KeyEvent, RelativeAxisCode};
use macro_hub_core::config::Step;
use macro_hub_core::input::{KEYBOARD_NAME, MOUSE_NAME};
use macro_hub_core::keys::{parse_button, parse_combo};
use std::{
    io,
    sync::atomic::{AtomicBool, Ordering},
    sync::Mutex,
    thread::sleep,
    time::Duration,
};

pub struct Output {
    kbd: VirtualDevice,
    mouse: VirtualDevice,
}

impl Output {
    pub fn new() -> io::Result<Mutex<Self>> {
        Self::with_names(KEYBOARD_NAME, MOUSE_NAME)
    }

    pub fn with_names(kbd_name: &str, mouse_name: &str) -> io::Result<Mutex<Self>> {
        let mut keys = AttributeSet::<KeyCode>::new();
        for code in 1..=248u16 {
            keys.insert(KeyCode(code));
        }
        let kbd = VirtualDevice::builder()?.name(kbd_name).with_keys(&keys)?.build()?;

        let mut buttons = AttributeSet::<KeyCode>::new();
        for b in ["left", "right", "middle", "side", "extra"] {
            buttons.insert(parse_button(b).expect("fest verdrahtet"));
        }
        let mut rel = AttributeSet::<RelativeAxisCode>::new();
        rel.insert(RelativeAxisCode::REL_X);
        rel.insert(RelativeAxisCode::REL_Y);
        rel.insert(RelativeAxisCode::REL_WHEEL);
        let mouse = VirtualDevice::builder()?
            .name(mouse_name)
            .with_keys(&buttons)?
            .with_relative_axes(&rel)?
            .build()?;
        Ok(Mutex::new(Self { kbd, mouse }))
    }

    fn key(&mut self, code: KeyCode, down: bool) -> io::Result<()> {
        self.kbd.emit(&[*KeyEvent::new(code, down as i32)])
    }

    fn button(&mut self, code: KeyCode, down: bool) -> io::Result<()> {
        self.mouse.emit(&[*KeyEvent::new(code, down as i32)])
    }
}

/// Wartet `ms` Millisekunden, bricht früh ab, sobald `stop` gesetzt wird.
fn wait(ms: u64, stop: &AtomicBool) {
    let mut left = ms;
    while left > 0 && !stop.load(Ordering::Relaxed) {
        let chunk = left.min(10);
        sleep(Duration::from_millis(chunk));
        left -= chunk;
    }
}

const TAP_MS: u64 = 12;

pub fn run_steps(steps: &[Step], out: &Mutex<Output>, stop: &AtomicBool) -> Result<(), String> {
    for s in steps {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let io = |e: io::Error| e.to_string();
        if let Some(k) = &s.key {
            let codes = parse_combo(k)?;
            for c in &codes {
                out.lock().unwrap().key(*c, true).map_err(io)?;
            }
            sleep(Duration::from_millis(TAP_MS));
            for c in codes.iter().rev() {
                out.lock().unwrap().key(*c, false).map_err(io)?;
            }
            sleep(Duration::from_millis(TAP_MS));
        } else if let Some(b) = &s.click {
            let code = parse_button(b)?;
            for _ in 0..s.count.unwrap_or(1) {
                out.lock().unwrap().button(code, true).map_err(io)?;
                sleep(Duration::from_millis(TAP_MS));
                out.lock().unwrap().button(code, false).map_err(io)?;
                wait(TAP_MS, stop);
            }
        } else if let Some(ms) = s.delay_ms {
            wait(ms, stop);
        } else if let Some(n) = s.repeat {
            let inner = s.steps.as_deref().unwrap_or(&[]);
            for _ in 0..n {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                run_steps(inner, out, stop)?;
            }
        }
    }
    Ok(())
}
