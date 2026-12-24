use evdev::{uinput::VirtualDevice, AttributeSet, KeyCode, KeyEvent, RelativeAxisCode};
use macro_hub_core::config::{Action, Step, DEFAULT_HOLD_MS};
use macro_hub_core::i18n::tf;
use macro_hub_core::input::{KEYBOARD_NAME, MOUSE_NAME};
use macro_hub_core::keys::{parse_button, parse_combo};
use std::{
    io,
    sync::atomic::{AtomicBool, Ordering},
    sync::Mutex,
    thread::sleep,
    time::Duration,
};

/// Ziel der Makro-Ausgabe: uinput, in Tests ein Mitschnitt.
pub trait OutputSink: Send {
    fn key(&mut self, code: KeyCode, down: bool) -> io::Result<()>;
    fn button(&mut self, code: KeyCode, down: bool) -> io::Result<()>;
}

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
}

impl OutputSink for Output {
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

/// Haltezeit eines Drucks. Ein Stopp beendet sie früh, danach wird trotzdem losgelassen.
fn hold(ms: Option<u64>, stop: &AtomicBool) {
    sleep(Duration::from_millis(TAP_MS));
    wait(ms.unwrap_or(DEFAULT_HOLD_MS).saturating_sub(TAP_MS), stop);
}

/// Durch `action = "press"` gedrückte Tasten eines Makrolaufs: (Maustaste?, Code).
pub type Held = Vec<(bool, KeyCode)>;

/// Alles loslassen, was ein Lauf noch gedrückt hält, in umgekehrter Reihenfolge.
pub fn release_held(held: &mut Held, out: &Mutex<dyn OutputSink>) {
    let mut out = out.lock().unwrap();
    while let Some((mouse, code)) = held.pop() {
        let result = if mouse {
            out.button(code, false)
        } else {
            out.key(code, false)
        };
        if let Err(e) = result {
            eprintln!("{}", tf("log.release_failed", &[("error", &e.to_string())]));
        }
    }
}

/// Ein einzelnes Drücken oder Loslassen.
fn single(
    action: Action,
    mouse: bool,
    codes: &[KeyCode],
    out: &Mutex<dyn OutputSink>,
    held: &mut Held,
) -> Result<(), String> {
    let down = action == Action::Press;
    for &code in codes {
        let mut sink = out.lock().unwrap();
        let result = if mouse {
            sink.button(code, down)
        } else {
            sink.key(code, down)
        };
        result.map_err(|e| e.to_string())?;
        held.retain(|h| *h != (mouse, code));
        if down {
            held.push((mouse, code));
        }
    }
    sleep(Duration::from_millis(TAP_MS));
    Ok(())
}

/// `held` sammelt gedrückt gelassene Tasten; der Aufrufer lässt sie am Ende des Laufs los.
pub fn run_steps(
    steps: &[Step],
    out: &Mutex<dyn OutputSink>,
    stop: &AtomicBool,
    held: &mut Held,
) -> Result<(), String> {
    for s in steps {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let io = |e: io::Error| e.to_string();
        if let Some(action) = s.action {
            match (&s.key, &s.click) {
                (Some(k), _) => single(action, false, &parse_combo(k)?, out, held)?,
                (None, Some(b)) => single(action, true, &[parse_button(b)?], out, held)?,
                (None, None) => {}
            }
        } else if let Some(k) = &s.key {
            let codes = parse_combo(k)?;
            for c in &codes {
                out.lock().unwrap().key(*c, true).map_err(io)?;
            }
            hold(s.hold_ms, stop);
            for c in codes.iter().rev() {
                out.lock().unwrap().key(*c, false).map_err(io)?;
            }
            sleep(Duration::from_millis(TAP_MS));
        } else if let Some(b) = &s.click {
            let code = parse_button(b)?;
            for _ in 0..s.count.unwrap_or(1) {
                out.lock().unwrap().button(code, true).map_err(io)?;
                hold(s.hold_ms, stop);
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
                run_steps(inner, out, stop, held)?;
            }
        }
    }
    Ok(())
}

/// Mitschnitt statt uinput, auch für die Auslöser-Tests.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct Recorder {
    /// (Maustaste?, Taste, gedrückt)
    pub events: Vec<(bool, KeyCode, bool)>,
    /// Wird beim nächsten Drücken gesetzt: Stopp mitten im Tastendruck.
    pub stop_on_press: Option<std::sync::Arc<AtomicBool>>,
    pub fail: bool,
}

#[cfg(test)]
impl Recorder {
    fn record(&mut self, mouse: bool, code: KeyCode, down: bool) -> io::Result<()> {
        if self.fail {
            return Err(io::Error::other("kaputt"));
        }
        if let (true, Some(stop)) = (down, &self.stop_on_press) {
            stop.store(true, Ordering::Relaxed);
        }
        self.events.push((mouse, code, down));
        Ok(())
    }
}

#[cfg(test)]
impl OutputSink for Recorder {
    fn key(&mut self, code: KeyCode, down: bool) -> io::Result<()> {
        self.record(false, code, down)
    }

    fn button(&mut self, code: KeyCode, down: bool) -> io::Result<()> {
        self.record(true, code, down)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::Arc, time::Instant};

    fn key(k: &str) -> Step {
        Step {
            key: Some(k.into()),
            ..Step::default()
        }
    }

    fn click(b: &str, count: u32) -> Step {
        Step {
            click: Some(b.into()),
            count: Some(count),
            ..Step::default()
        }
    }

    fn repeat(n: u32, steps: Vec<Step>) -> Step {
        Step {
            repeat: Some(n),
            steps: Some(steps),
            ..Step::default()
        }
    }

    fn delay(ms: u64) -> Step {
        Step {
            delay_ms: Some(ms),
            ..Step::default()
        }
    }

    fn events(steps: &[Step]) -> Vec<(bool, KeyCode, bool)> {
        let out = Mutex::new(Recorder::default());
        run_steps(steps, &out, &AtomicBool::new(false), &mut Vec::new()).unwrap();
        out.into_inner().unwrap().events
    }

    #[test]
    fn combo_is_released_in_reverse_order() {
        let (c, t) = (KeyCode::KEY_LEFTCTRL, KeyCode::KEY_T);
        assert_eq!(
            events(&[key("ctrl+t")]),
            vec![(false, c, true), (false, t, true), (false, t, false), (false, c, false)]
        );
    }

    #[test]
    fn click_count_and_nested_repeat() {
        let l = KeyCode::BTN_LEFT;
        assert_eq!(
            events(&[click("left", 2)]),
            [(true, l, true), (true, l, false)].repeat(2)
        );
        let a = KeyCode::KEY_A;
        assert_eq!(
            events(&[repeat(2, vec![repeat(3, vec![key("a")])])]),
            [(false, a, true), (false, a, false)].repeat(6)
        );
    }

    #[test]
    fn preset_stop_emits_nothing() {
        let out = Mutex::new(Recorder::default());
        run_steps(
            &[key("a"), click("left", 1)],
            &out,
            &AtomicBool::new(true),
            &mut Vec::new(),
        )
        .unwrap();
        assert!(out.lock().unwrap().events.is_empty());
    }

    #[test]
    fn stop_during_tap_still_releases_all_keys() {
        let stop = Arc::new(AtomicBool::new(false));
        let out = Mutex::new(Recorder {
            stop_on_press: Some(stop.clone()),
            ..Recorder::default()
        });
        run_steps(&[key("ctrl+t"), key("a")], &out, &stop, &mut Vec::new()).unwrap();
        let ev = out.into_inner().unwrap().events;
        assert_eq!(ev.len(), 4);
        assert_eq!(ev.iter().filter(|e| !e.2).count(), 2);
    }

    #[test]
    fn long_delay_ends_on_stop() {
        let stop = Arc::new(AtomicBool::new(false));
        let remote = stop.clone();
        let stopper = std::thread::spawn(move || {
            sleep(Duration::from_millis(30));
            remote.store(true, Ordering::Relaxed);
        });
        let start = Instant::now();
        run_steps(
            &[delay(60_000)],
            &Mutex::new(Recorder::default()),
            &stop,
            &mut Vec::new(),
        )
        .unwrap();
        assert!(start.elapsed() < Duration::from_secs(5));
        stopper.join().unwrap();
    }

    #[test]
    fn sink_error_is_returned() {
        let out = Mutex::new(Recorder {
            fail: true,
            ..Recorder::default()
        });
        let res = run_steps(&[key("a")], &out, &AtomicBool::new(false), &mut Vec::new());
        assert_eq!(res, Err("kaputt".to_string()));
    }

    #[test]
    fn hold_keeps_key_down_until_time_or_stop() {
        let held = |ms| Step {
            hold_ms: Some(ms),
            ..key("f")
        };
        let rec = Mutex::new(Recorder::default());
        let start = std::time::Instant::now();
        run_steps(&[held(150)], &rec, &AtomicBool::new(false), &mut Vec::new()).unwrap();
        assert!(start.elapsed() >= Duration::from_millis(150));

        // Stopp beim Drücken: nicht die volle Zeit warten, aber loslassen.
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        rec.lock().unwrap().stop_on_press = Some(stop.clone());
        let start = std::time::Instant::now();
        run_steps(&[held(60_000)], &rec, &stop, &mut Vec::new()).unwrap();
        assert!(start.elapsed() < Duration::from_secs(5));
        assert!(!rec.lock().unwrap().events.last().unwrap().2);
    }

    #[test]
    fn press_stays_down_until_release_or_end_of_run() {
        let event = |name: &str, action| Step {
            action: Some(action),
            ..key(name)
        };
        let code = parse_combo("f").unwrap()[0];
        let rec = Mutex::new(Recorder::default());
        let stop = AtomicBool::new(false);
        let mut held = Held::new();
        let twice = repeat(2, vec![event("f", Action::Press)]);
        run_steps(&[twice], &rec, &stop, &mut held).unwrap();
        // Zweimal gedrückt, noch nicht losgelassen, aber nur einmal gemerkt
        assert!(rec.lock().unwrap().events.iter().all(|e| e.2));
        assert_eq!(held, vec![(false, code)]);
        release_held(&mut held, &rec);
        assert_eq!(rec.lock().unwrap().events.last(), Some(&(false, code, false)));
        assert!(held.is_empty());

        let pair = [event("f", Action::Press), event("f", Action::Release)];
        run_steps(&pair, &rec, &stop, &mut held).unwrap();
        assert!(held.is_empty());
    }
}
