//! The engine: one thread's worth of state. Audio events coalesce, a scan feeds `usher_core::reconcile`, the
//! actions run against the `AudioSystem`, and a `Shell` hears about every visible change. No clock of its own:
//! every entry point takes `now`, so tests drive time by hand.

mod activity;
mod bluetooth;
mod command;
mod exec;
mod level;
mod rebind;
mod thread;
mod view;

pub use bluetooth::{BT_WINDOW, LinkFailure};
pub use command::{Refusal, Reply};
pub use rebind::retry_delay;
pub use thread::{EngineHandle, REQUEST_TIMEOUT, run};
pub use view::{Clock, PanelView};

use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use log::debug;
use usher_core::{
    BtAction, BtAddress, BtReport, BtRequest, Command, Diagnostics, Entry, LevelRequest,
    NoticeGate, PausedReason, PerRole, Runtime, Snapshot, State, Trigger,
};
use usher_coreaudio::{AudioEvent, AudioSystem, Notify};

use crate::store::Store;

pub const COALESCE: Duration = Duration::from_millis(150);
pub const USB_RECHECK: Duration = Duration::from_millis(500);

pub enum Event {
    Audio(AudioEvent),
    Command(Command, Option<Reply>),
    ToggleAutoSwitch,
    /// Answered with the engine's own view; the shell fills `app`.
    Diagnostics(Sender<Diagnostics>),
    /// A volume or mute write for a role's active device.
    Level(LevelRequest, Option<Reply>),
    /// A finished poll; `None` when it failed.
    Bluetooth(Option<BtReport>),
    BtAction(BtRequest, Option<Reply>),
    /// The IOBluetooth call of this attempt failed.
    BtFailed(BtAddress, u32, LinkFailure),
    Quit(Sender<()>),
}

#[derive(Debug, PartialEq)]
pub enum Flow {
    Continue,
    Stop,
}

pub trait Shell {
    fn state_changed(&self, view: &PanelView);
    fn auto_switch_changed(&self, on: bool);
    fn paused(&self, reason: &PausedReason);
    fn debug_changed(&self, on: bool);
    fn activity(&self, entry: &Entry);
    fn notice(&self, body: &str);
    /// Starts the blocking call off the engine thread; a failure comes back as `Event::BtFailed`.
    fn bt_link(&self, address: &BtAddress, action: BtAction, attempt: u32);
    /// A headset came or went in a scan, or an attempt failed: the report may be stale.
    fn bt_changed(&self);
}

pub struct Engine<A: AudioSystem, S: Shell> {
    audio: A,
    shell: S,
    store: Store,
    clock: Clock,
    state: State,
    rt: Runtime,
    /// Last good scan; `None` until one succeeds. Commands wait for it.
    snap: Option<Snapshot>,
    seed_pending: bool,
    errors: PerRole<Option<String>>,
    levels: level::Levels,
    bluetooth: bluetooth::Bluetooth,
    reconcile_due: Option<Instant>,
    /// What woke the pending reconcile (merged); kept through a USB deferral and a scan retry.
    trigger: Option<Trigger>,
    notices: NoticeGate,
    usb_due: Option<Instant>,
    /// A recheck ran since the last device event: do not schedule another.
    usb_rechecked: bool,
    /// The last scan could not tell a serial-less USB device from a moved one.
    usb_unresolved: bool,
    notify: Notify,
    subscribed: bool,
    rebind_due: Option<Instant>,
    rebind_attempt: u32,
    /// coreaudiod restarted and the rebind has not succeeded yet.
    restarted: bool,
}

impl<A: AudioSystem, S: Shell> Engine<A, S> {
    pub fn start(
        audio: A,
        shell: S,
        store: Store,
        state: Option<State>,
        notify: Notify,
        clock: Clock,
        now: Instant,
    ) -> Self {
        let seed_pending = state.is_none();
        let mut e = Engine {
            audio,
            shell,
            store,
            clock,
            state: state.unwrap_or_default(),
            rt: Runtime::default(),
            snap: None,
            seed_pending,
            errors: PerRole::default(),
            levels: level::Levels::default(),
            bluetooth: bluetooth::Bluetooth::default(),
            reconcile_due: None,
            trigger: Some(Trigger::Launch),
            notices: NoticeGate::default(),
            usb_due: None,
            usb_rechecked: false,
            usb_unresolved: false,
            notify,
            subscribed: false,
            rebind_due: None,
            rebind_attempt: 0,
            restarted: false,
        };
        e.notices.quiet_from(e.clock.wall(now));
        e.attempt_bind(now);
        e.shell.auto_switch_changed(e.state.auto_switch);
        e.emit();
        e
    }

    pub fn handle(&mut self, ev: Event, now: Instant) -> Flow {
        match ev {
            Event::Audio(a) => self.on_audio(a, now),
            Event::Command(c, reply) => {
                let r = self.on_command(c, now);
                if let Some(tx) = reply {
                    let _ = tx.send(r);
                }
            }
            Event::ToggleAutoSwitch => {
                let on = !self.state.auto_switch;
                let _ = self.on_command(Command::SetAutoSwitch(on), now);
                // the tray flipped its own check on click: say the truth on every path (dropped, no-op, rejected)
                self.shell.auto_switch_changed(self.state.auto_switch);
            }
            Event::Level(req, reply) => {
                let r = self.on_level(req);
                if let Some(tx) = reply {
                    let _ = tx.send(r);
                }
            }
            Event::Bluetooth(report) => self.on_bt_report(report),
            Event::BtAction(req, reply) => {
                let r = self.on_bt_action(&req, now);
                if let Some(tx) = reply {
                    let _ = tx.send(r);
                }
            }
            Event::BtFailed(address, attempt, why) => self.on_bt_failed(&address, attempt, &why),
            Event::Diagnostics(tx) => {
                let _ = tx.send(self.diagnostics());
            }
            Event::Quit(done) => {
                self.shutdown();
                let _ = done.send(());
                return Flow::Stop;
            }
        }
        Flow::Continue
    }

    pub fn tick(&mut self, now: Instant) {
        if self.rebind_due.is_some_and(|d| d <= now) {
            self.rebind_due = None;
            self.attempt_bind(now);
        }
        if self.reconcile_due.is_some_and(|d| d <= now) {
            self.reconcile_due = None;
            // a recheck that is already due would scan twice back to back: this scan is the recheck
            if self.usb_due.is_some_and(|d| d <= now) {
                self.usb_due = None;
                self.usb_rechecked = true;
            }
            self.reconcile_or_retry(now);
        }
        if self.usb_due.is_some_and(|d| d <= now) {
            self.usb_due = None;
            self.usb_rechecked = true;
            self.reconcile_or_retry(now);
        }
        self.tick_bluetooth(now);
        self.store.save_if_due(&self.state, now);
    }

    pub fn next_due(&self) -> Option<Instant> {
        [
            self.reconcile_due,
            self.usb_due,
            self.rebind_due,
            self.bluetooth.next_due(),
            self.store.due(),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn saves(&self) -> u32 {
        self.store.saves()
    }

    fn emit(&self) {
        self.shell.state_changed(&self.view());
    }

    fn schedule_reconcile(&mut self, now: Instant, trigger: Trigger) {
        self.trigger = Some(self.trigger.map_or(trigger, |t| t.merge(trigger)));
        if self.rebind_due.is_some() {
            return;
        }
        self.reconcile_due.get_or_insert(now + COALESCE);
    }

    fn on_audio(&mut self, ev: AudioEvent, now: Instant) {
        if let AudioEvent::LevelChanged(role) = ev {
            self.on_level_changed(role);
            return;
        }
        if ev == AudioEvent::ServiceRestarted {
            self.begin_rebind(now);
            return;
        }
        if self.rebind_due.is_some() {
            debug!("ignored {ev:?}: rebind pending");
            return;
        }
        if self.reconcile_due.is_some() {
            debug!("coalesced {ev:?}");
        } else {
            debug!("event {ev:?}");
        }
        if ev == AudioEvent::DevicesChanged {
            self.usb_rechecked = false;
        }
        let trigger = match ev {
            AudioEvent::DefaultChanged(r) => Trigger::DefaultChanged(r),
            AudioEvent::DevicesChanged => Trigger::DevicesChanged,
            // handled above and by the rebind branch
            AudioEvent::LevelChanged(_) | AudioEvent::ServiceRestarted => return,
        };
        self.schedule_reconcile(now, trigger);
    }
}
