//! Status und Steuerung des macro-hubd-Daemons über `systemctl --user`.
use macro_hub_core::i18n::t;
use std::process::Command;
use std::sync::mpsc::{channel, Receiver};

pub const UNIT: &str = "macro-hubd";

#[derive(Debug, Clone, Default)]
pub struct Status {
    pub installed: bool,
    pub active: String,
    pub enabled: bool,
    pub pid: Option<u32>,
    pub since: Option<String>,
    /// macro-hubd läuft, aber nicht als systemd-Dienst
    pub manual_pid: Option<u32>,
    pub log: Vec<String>,
    pub error: Option<String>,
}

fn run(prog: &str, args: &[&str]) -> Option<(bool, String)> {
    let o = Command::new(prog).args(args).output().ok()?;
    let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
    if !o.status.success() {
        text.push_str(&String::from_utf8_lossy(&o.stderr));
    }
    Some((o.status.success(), text))
}

/// Ausgabe von `systemctl show` in den Status übernehmen.
fn parse_show(out: &str, st: &mut Status) {
    for line in out.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        match k {
            "LoadState" => st.installed = v == "loaded",
            "ActiveState" => st.active = v.to_string(),
            "UnitFileState" => st.enabled = v == "enabled",
            "MainPID" => st.pid = v.parse().ok().filter(|p| *p != 0),
            "ActiveEnterTimestamp" if !v.is_empty() => {
                // "Sun 2026-12-20 19:10:21 CET" -> "2026-12-20 19:10:21"
                let parts: Vec<&str> = v.split_whitespace().collect();
                st.since = Some(if parts.len() >= 3 {
                    format!("{} {}", parts[1], parts[2])
                } else {
                    v.to_string()
                });
            }
            _ => {}
        }
    }
}

pub fn query() -> Status {
    let mut st = Status::default();
    if let Some((_, out)) = run(
        "systemctl",
        &[
            "--user",
            "show",
            UNIT,
            "-p",
            "LoadState,ActiveState,MainPID,ActiveEnterTimestamp,UnitFileState",
        ],
    ) {
        parse_show(&out, &mut st);
    }
    if st.active != "active" {
        if let Some((true, out)) = run("pgrep", &["-x", "macro-hubd"]) {
            st.manual_pid = out.lines().next().and_then(|l| l.trim().parse().ok());
        }
    }
    if st.installed {
        if let Some((_, out)) = run(
            "journalctl",
            &["--user", "-u", UNIT, "-n", "12", "--no-pager", "-o", "short"],
        ) {
            st.log = out
                .lines()
                .filter(|l| !l.starts_with("-- "))
                .map(str::to_string)
                .collect();
        }
    }
    st
}

pub fn act(verb: &str) -> Status {
    let result = run("systemctl", &["--user", verb, UNIT]);
    let mut st = query();
    match result {
        Some((false, msg)) => st.error = Some(msg.trim().to_string()),
        None => st.error = Some(t("daemon.no_systemctl").into()),
        _ => {}
    }
    st
}

pub fn spawn_query() -> Receiver<Status> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(query());
    });
    rx
}

pub fn spawn_act(verb: &'static str) -> Receiver<Status> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(act(verb));
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn show_output_fills_the_status() {
        let mut st = Status::default();
        parse_show(
            "MainPID=0\nLoadState=loaded\nActiveState=inactive\n\
             ActiveEnterTimestamp=Sun 2026-12-20 19:10:21 CET\nUnitFileState=enabled\n",
            &mut st,
        );
        assert!(st.installed && st.enabled);
        assert_eq!(st.active, "inactive");
        assert_eq!(st.pid, None);
        assert_eq!(st.since.as_deref(), Some("2026-12-20 19:10:21"));
    }
}
