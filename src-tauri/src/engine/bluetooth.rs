//! Bluetooth in the engine: the last report, one Connect or Disconnect window per headset, and
//! row errors. Nothing here touches the store, the lists, the Activity log or CoreAudio.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use log::{debug, info, warn};
use usher_core::{
    BtAction, BtAddress, BtReport, BtRequest, BtRow, DeviceKey, PanelState, Snapshot, State,
    Transport, bt_rows,
};
use usher_coreaudio::AudioSystem;

use super::{Engine, Refusal, Shell};

/// How long a Connect or Disconnect may take to show up in a scan.
pub const BT_WINDOW: Duration = Duration::from_secs(10);

const DENIED: &str = "Allow usher in System Settings › Privacy & Security › Bluetooth";

/// Why the IOBluetooth call failed.
#[derive(Clone, PartialEq, Debug)]
pub enum LinkFailure {
    Denied,
    Error(String),
}

struct Pending {
    action: BtAction,
    due: Instant,
    /// A failed call can return after its window closed: it must not end a newer one.
    attempt: u32,
    name: String,
}

impl Pending {
    fn error(&self) -> String {
        let verb = match self.action {
            BtAction::Connect => "connect",
            BtAction::Disconnect => "disconnect",
        };
        format!("Couldn't {verb} {}", self.name)
    }
}

#[derive(Default)]
pub(super) struct Bluetooth {
    report: Option<BtReport>,
    pending: BTreeMap<BtAddress, Pending>,
    attempts: u32,
    /// With the attempt that failed.
    errors: BTreeMap<BtAddress, (u32, String)>,
    /// Headsets in the last scan.
    connected: BTreeSet<BtAddress>,
}

impl Bluetooth {
    pub(super) fn next_due(&self) -> Option<Instant> {
        self.pending.values().map(|p| p.due).min()
    }

    /// `bt_rows` plus the pending action and the error of each headset, on all its rows.
    pub(super) fn rows(
        &self,
        state: &State,
        snap: &Snapshot,
        panel: &PanelState,
    ) -> BTreeMap<DeviceKey, BtRow> {
        let mut rows = bt_rows(state, snap, self.report.as_ref());
        for row in panel.output.iter().chain(&panel.input) {
            let Some(address) = BtAddress::of_key(&row.key) else {
                continue;
            };
            let busy = self.pending.get(&address).map(|p| p.action);
            let error = self.errors.get(&address).map(|(_, text)| text.clone());
            if busy.is_some() || error.is_some() {
                let bt = rows.entry(row.key.clone()).or_default();
                bt.busy = busy;
                bt.error = error;
            }
        }
        rows
    }

    /// Settles windows and errors against a new scan. `true` when a headset came or went.
    fn scanned(&mut self, snap: &Snapshot) -> bool {
        let connected: BTreeSet<BtAddress> = snap
            .devices
            .iter()
            .filter(|d| d.transport == Transport::Bluetooth)
            .filter_map(|d| BtAddress::of_key(&d.uid))
            .collect();
        self.pending
            .retain(|a, p| connected.contains(a) != (p.action == BtAction::Connect));
        self.errors
            .retain(|a, _| connected.contains(a) == self.connected.contains(a));
        let changed = connected != self.connected;
        self.connected = connected;
        changed
    }

    /// Turns every window that ran out into an error. `true` when there was one.
    fn expire(&mut self, now: Instant) -> bool {
        let late: Vec<BtAddress> = self
            .pending
            .iter()
            .filter(|(_, p)| p.due <= now)
            .map(|(a, _)| a.clone())
            .collect();
        for address in &late {
            if let Some(p) = self.pending.remove(address) {
                warn!("bluetooth {:?} {}: timed out", p.action, address.redacted());
                self.errors.insert(address.clone(), (p.attempt, p.error()));
            }
        }
        !late.is_empty()
    }
}

impl<A: AudioSystem, S: Shell> Engine<A, S> {
    /// `None`: the poll failed, so the old report is no longer true.
    pub(super) fn on_bt_report(&mut self, report: Option<BtReport>) {
        if self.bluetooth.report != report {
            self.bluetooth.report = report;
            self.emit();
        }
    }

    pub(super) fn on_bt_action(&mut self, req: &BtRequest, now: Instant) -> Result<(), Refusal> {
        let snap = self.snap.as_ref().ok_or(Refusal::NotReady)?;
        if self.rebinding() {
            return Err(Refusal::Rebinding);
        }
        let address = BtAddress::of_key(req.key()).ok_or(Refusal::NoBluetooth)?;
        if self.bluetooth.pending.contains_key(&address) {
            return Ok(());
        }
        let action = req.action();
        let offered = bt_rows(&self.state, snap, self.bluetooth.report.as_ref())
            .get(req.key())
            .and_then(|r| r.action);
        if offered != Some(action) {
            return Err(Refusal::NoBluetooth);
        }
        let name = self.name_of(snap, req.key());
        let bt = &mut self.bluetooth;
        bt.attempts = bt.attempts.wrapping_add(1);
        let attempt = bt.attempts;
        bt.errors.remove(&address);
        let pending = Pending {
            action,
            due: now + BT_WINDOW,
            attempt,
            name,
        };
        bt.pending.insert(address.clone(), pending);
        info!("bluetooth {action:?} {}", address.redacted());
        self.shell.bt_link(&address, action, attempt);
        self.emit();
        Ok(())
    }

    pub(super) fn on_bt_failed(&mut self, address: &BtAddress, attempt: u32, why: &LinkFailure) {
        let bt = &mut self.bluetooth;
        if bt.pending.get(address).is_none_or(|p| p.attempt != attempt) {
            // a slow answer to the permission prompt still says why this attempt timed out
            if *why == LinkFailure::Denied
                && let Some((failed, text)) = bt.errors.get_mut(address)
                && *failed == attempt
            {
                *text = DENIED.to_string();
                self.emit();
                return;
            }
            debug!("late bluetooth failure for {}: {why:?}", address.redacted());
            return;
        }
        warn!("bluetooth call for {} failed: {why:?}", address.redacted());
        if let Some(p) = bt.pending.remove(address) {
            let text = match why {
                LinkFailure::Denied => DENIED.to_string(),
                LinkFailure::Error(e) => format!("{}: {e}", p.error()),
            };
            bt.errors.insert(address.clone(), (attempt, text));
        }
        self.shell.bt_changed();
        self.emit();
    }

    /// Runs after every scan, before its view goes out.
    pub(super) fn sync_bluetooth(&mut self) {
        if let Some(snap) = &self.snap
            && self.bluetooth.scanned(snap)
        {
            self.shell.bt_changed();
        }
    }

    pub(super) fn tick_bluetooth(&mut self, now: Instant) {
        if self.bluetooth.expire(now) {
            // a poll during the attempt can have caught a state that did not last
            self.shell.bt_changed();
            self.emit();
        }
    }
}
