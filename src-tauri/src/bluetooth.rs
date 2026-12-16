//! Bluetooth outside the engine: the poller thread that runs `system_profiler` and `pmset`, and the
//! worker that makes the blocking IOBluetooth call.

use std::collections::BTreeSet;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use log::{debug, error, info, warn};
use tauri::{AppHandle, Manager};
use usher_core::{BtAction, BtAddress, BtReport, add_batteries, parse_report};
use usher_coreaudio::bluetooth::{LinkError, link};

use crate::engine::{EngineHandle, Event, LinkFailure};

const COMMAND_TIMEOUT: Duration = Duration::from_secs(5);
const REPEAT: Duration = Duration::from_secs(60);
/// macOS lists a new headset at once, but its battery level only some seconds later.
const AFTER_CHANGE: [Duration; 2] = [Duration::from_secs(3), Duration::from_secs(15)];

#[derive(Debug, Clone, Copy)]
pub enum Signal {
    PanelShown,
    PanelHidden,
    HeadsetsChanged,
}

/// When to poll: at once and every 60 s while the panel is up, and twice after a headset change.
#[derive(Default)]
pub struct PollPlan {
    /// The next repeat; `None` while the panel is hidden.
    repeat: Option<Instant>,
    extra: BTreeSet<Instant>,
}

impl PollPlan {
    pub fn on(&mut self, signal: Signal, now: Instant) {
        match signal {
            Signal::PanelShown => self.repeat = Some(now),
            Signal::PanelHidden => self.repeat = None,
            Signal::HeadsetsChanged => self.extra = AFTER_CHANGE.map(|d| now + d).into(),
        }
    }

    pub fn next_due(&self) -> Option<Instant> {
        self.extra
            .first()
            .copied()
            .into_iter()
            .chain(self.repeat)
            .min()
    }

    /// `true` when a poll should run now; that poll covers everything already due.
    pub fn take_due(&mut self, now: Instant) -> bool {
        if self.next_due().is_none_or(|d| d > now) {
            return false;
        }
        self.extra.retain(|d| *d > now);
        self.repeat = self.repeat.map(|_| now + REPEAT);
        true
    }
}

/// Runs `cmd` and returns its stdout. A child that outlives `timeout` is killed and reaped.
pub fn run_with_timeout(mut cmd: Command, timeout: Duration) -> Result<Vec<u8>, String> {
    let deadline = Instant::now() + timeout;
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut stdout = child.stdout.take().ok_or("no stdout")?;
    // drained while it runs: a child blocks once the pipe is full
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = tx.send(stdout.read_to_end(&mut out).map(|_| out));
    });
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            waited => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(match waited {
                    Err(e) => e.to_string(),
                    Ok(_) => format!("no answer in {} ms", timeout.as_millis()),
                });
            }
        }
    };
    if !status.success() {
        return Err(status.to_string());
    }
    // a grandchild can keep the pipe open after the child exits
    rx.recv_timeout(
        deadline
            .saturating_duration_since(Instant::now())
            .max(Duration::from_millis(50)),
    )
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

fn output(program: &str, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    run_with_timeout(cmd, COMMAND_TIMEOUT)
        .map(|out| String::from_utf8_lossy(&out).into_owned())
        .map_err(|e| format!("{program}: {e}"))
}

fn poll() -> Result<BtReport, String> {
    let json = output(
        "/usr/sbin/system_profiler",
        &["SPBluetoothDataType", "-json"],
    )?;
    let mut report = parse_report(&json)?;
    // no battery levels is no reason to lose Connect and Disconnect
    match output("/usr/bin/pmset", &["-g", "accps", "-xml"]) {
        Ok(text) => add_batteries(&mut report, &text),
        Err(e) => debug!("no battery levels ({e})"),
    }
    Ok(report)
}

struct Poller(Sender<Signal>);

/// Starts the poller thread. Without it there are no badges and no Connect; switching is unaffected.
pub fn spawn(app: &AppHandle, engine: EngineHandle) {
    let (tx, rx) = mpsc::channel();
    let thread = std::thread::Builder::new().name("usher-bt-poll".into());
    match thread.spawn(move || run(&rx, &engine)) {
        Ok(_) => {
            app.manage(Poller(tx));
        }
        Err(e) => error!("bluetooth poller did not start ({e})"),
    }
}

pub fn signal(app: &AppHandle, signal: Signal) {
    if let Some(p) = app.try_state::<Poller>() {
        let _ = p.0.send(signal);
    }
}

fn run(rx: &Receiver<Signal>, engine: &EngineHandle) {
    let mut plan = PollPlan::default();
    let mut failing = false;
    loop {
        let got = match plan.next_due() {
            Some(d) => rx.recv_timeout(d.saturating_duration_since(Instant::now())),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match got {
            Ok(s) => plan.on(s, Instant::now()),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // signals that queued up during a slow poll count before the next one
        while let Ok(s) = rx.try_recv() {
            plan.on(s, Instant::now());
        }
        if !plan.take_due(Instant::now()) {
            continue;
        }
        let report = poll();
        match &report {
            Err(e) if !failing => warn!("bluetooth report failed ({e})"),
            Ok(_) if failing => info!("bluetooth report works again"),
            _ => {}
        }
        failing = report.is_err();
        if !engine.send(Event::Bluetooth(report.ok())) {
            return;
        }
    }
}

/// Connects or disconnects on its own thread; only a failure is reported, a scan shows success.
pub fn start_link(engine: EngineHandle, address: BtAddress, action: BtAction, attempt: u32) {
    let failed = {
        let (engine, address) = (engine.clone(), address.clone());
        move |why| {
            engine.send(Event::BtFailed(address, attempt, why));
        }
    };
    let on_worker = failed.clone();
    let thread = std::thread::Builder::new().name("usher-bt-link".into());
    let spawned = thread.spawn(move || match link(&address, action) {
        Ok(()) => debug!("{action:?} {}: call ok", address.redacted()),
        Err(LinkError::Denied) => on_worker(LinkFailure::Denied),
        Err(e) => on_worker(LinkFailure::Error(e.to_string())),
    });
    if let Err(e) = spawned {
        failed(LinkFailure::Error(e.to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Duration = Duration::from_secs(1);

    #[test]
    fn show_polls_now_then_every_60s_until_hidden() {
        let t = Instant::now();
        let mut p = PollPlan::default();
        assert!(!p.take_due(t));
        p.on(Signal::PanelShown, t);
        assert!(p.take_due(t));
        assert!(!p.take_due(t + 59 * S));
        assert!(p.take_due(t + 60 * S));
        assert_eq!(p.next_due(), Some(t + 120 * S));
        p.on(Signal::PanelHidden, t + 61 * S);
        assert_eq!(p.next_due(), None);
    }

    #[test]
    fn a_headset_change_polls_at_3_and_15_seconds_even_when_hidden() {
        let t = Instant::now();
        let mut p = PollPlan::default();
        p.on(Signal::HeadsetsChanged, t);
        assert!(!p.take_due(t + Duration::from_millis(2_900)));
        assert!(p.take_due(t + 3 * S));
        assert_eq!(p.next_due(), Some(t + 15 * S));
        assert!(p.take_due(t + 20 * S));
        assert_eq!(p.next_due(), None, "no repeat while hidden");
    }

    #[test]
    fn run_with_timeout_kills_a_slow_child() {
        let start = Instant::now();
        let mut c = Command::new("sleep");
        c.arg("5");
        assert!(run_with_timeout(c, Duration::from_millis(200)).is_err());
        assert!(start.elapsed() < 2 * S);
    }

    #[test]
    fn run_with_timeout_returns_stdout_and_rejects_a_failed_exit() {
        let mut c = Command::new("echo");
        c.arg("hi");
        assert_eq!(run_with_timeout(c, 5 * S), Ok(b"hi\n".to_vec()));
        assert!(run_with_timeout(Command::new("false"), 5 * S).is_err());
        assert!(run_with_timeout(Command::new("/no/such/program"), 5 * S).is_err());
    }

    #[test]
    fn output_larger_than_the_pipe_arrives_whole() {
        let mut c = Command::new("head");
        c.args(["-c", "300000", "/dev/zero"]);
        assert_eq!(run_with_timeout(c, 5 * S).unwrap().len(), 300_000);
    }
}
