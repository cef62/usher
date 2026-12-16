mod common;
use common::*;
use usher_core::{
    Battery, BtAction, BtAddress, BtDevice, BtReport, BtRequest, BtRow, DeviceKey, DeviceRecord,
    DeviceSnapshot, Role, State, Transport,
};
use usher_coreaudio::AudioEvent;
use usher_lib::engine::{Engine, Event, LinkFailure, Refusal};

const SPK: &str = "BuiltInSpeakerDevice";
const MIC: &str = "BuiltInMicrophoneDevice";
const OUT: &str = "aa-bb-cc-00-00-01:output";
const IN: &str = "aa-bb-cc-00-00-01:input";
const NAME: &str = "Pixel Buds Pro";

fn addr() -> BtAddress {
    BtAddress::parse("aa-bb-cc-00-00-01").unwrap()
}

fn buds() -> [DeviceSnapshot; 2] {
    let half = |uid: &str, i, o| DeviceSnapshot {
        uid: uid.into(),
        name: NAME.into(),
        input_streams: i,
        output_streams: o,
        ..pods()
    };
    [half(OUT, 0, 2), half(IN, 1, 0)]
}

fn paired(connected: bool) -> BtReport {
    vec![BtDevice {
        address: addr(),
        name: NAME.into(),
        connected,
        battery: Battery {
            main: connected.then_some(80),
            ..Battery::default()
        },
        vendor_id: None,
        product_id: None,
    }]
}

/// Speakers rank first, so a headset that appears never becomes the default.
fn remembered() -> State {
    let mut s = ranked(&[SPK, OUT]);
    s.input.order.push(IN.into());
    for (key, role) in [(OUT, Role::Output), (IN, Role::Input)] {
        s.devices.insert(
            key.into(),
            DeviceRecord {
                name: NAME.into(),
                transport: Transport::Bluetooth,
                roles: [role].into(),
                last_seen: None,
                family: None,
            },
        );
    }
    s
}

struct Rig {
    e: Engine<Fake, Recorder>,
    rec: Recorder,
    fake: Fake,
    _dir: tempfile::TempDir,
}

impl Rig {
    /// Booted with the headset remembered and, when `connected`, in the first scan.
    fn new(connected: bool) -> Rig {
        let dir = tempfile::tempdir().unwrap();
        state_file(dir.path(), &remembered());
        let fake = Fake::with(vec![spk(), mic()], SPK, MIC);
        if connected {
            fake.world().devices.extend(buds());
        }
        let (mut e, rec) = boot(fake.clone(), dir.path());
        e.handle(Event::Bluetooth(Some(paired(connected))), at(1));
        // flush the save that the first reconcile scheduled, so only Bluetooth deadlines remain
        e.tick(at(5_000));
        Rig {
            e,
            rec,
            fake,
            _dir: dir,
        }
    }

    fn act(&mut self, action: BtAction, key: &str, t: u64) -> Result<(), Refusal> {
        let key = DeviceKey::from(key);
        let req = match action {
            BtAction::Connect => BtRequest::Connect { key },
            BtAction::Disconnect => BtRequest::Disconnect { key },
        };
        let (tx, rx) = std::sync::mpsc::channel();
        self.e.handle(Event::BtAction(req, Some(tx)), at(t));
        rx.try_recv().unwrap()
    }

    fn row(&self, key: &str) -> BtRow {
        let view = self.rec.last_view().unwrap();
        view.bluetooth.get(&key.into()).cloned().unwrap_or_default()
    }

    fn error(&self) -> Option<String> {
        self.row(OUT).error
    }

    fn present(&mut self, on: bool, t: u64) {
        {
            let mut w = self.fake.world();
            w.devices.retain(|d| d.name != NAME);
            if on {
                w.devices.extend(buds());
            }
        }
        self.rescan(t);
    }

    fn rescan(&mut self, t: u64) {
        self.e
            .handle(Event::Audio(AudioEvent::DevicesChanged), at(t));
        self.e.tick(at(t + 200));
    }

    fn fail(&mut self, attempt: u32, why: LinkFailure, t: u64) {
        self.e.handle(Event::BtFailed(addr(), attempt, why), at(t));
    }
}

#[test]
fn a_report_lands_in_the_view_and_a_failed_poll_drops_it() {
    let mut r = Rig::new(true);
    assert_eq!(r.row(OUT).battery.unwrap().main, Some(80));
    assert_eq!(r.row(OUT).action, Some(BtAction::Disconnect));
    assert_eq!(r.row(OUT), r.row(IN));
    let n = r.rec.calls().len();
    r.e.handle(Event::Bluetooth(Some(paired(true))), at(2));
    assert_eq!(r.rec.calls().len(), n, "an unchanged report emits nothing");
    r.e.handle(Event::Bluetooth(None), at(3));
    assert!(r.rec.last_view().unwrap().bluetooth.is_empty());
}

#[test]
fn connect_starts_one_window_and_asks_the_shell() {
    let mut r = Rig::new(false);
    assert_eq!(r.row(OUT).action, Some(BtAction::Connect));
    assert_eq!(r.act(BtAction::Connect, OUT, 10), Ok(()));
    assert_eq!(r.rec.links(), [(addr(), BtAction::Connect, 1)]);
    assert_eq!(r.row(OUT).busy, Some(BtAction::Connect));
    assert_eq!(r.row(IN).busy, Some(BtAction::Connect));
}

#[test]
fn a_second_connect_for_the_same_address_is_a_no_op() {
    let mut r = Rig::new(false);
    assert_eq!(r.act(BtAction::Connect, OUT, 10), Ok(()));
    assert_eq!(r.act(BtAction::Connect, IN, 5_000), Ok(()));
    assert_eq!(r.rec.links().len(), 1);
    r.e.tick(at(10_010));
    assert!(r.error().is_some(), "the first deadline still holds");
}

#[test]
fn refusals() {
    let mut r = Rig::new(false);
    let no = Err(Refusal::NoBluetooth);
    assert_eq!(r.act(BtAction::Connect, SPK, 10), no);
    assert_eq!(r.act(BtAction::Disconnect, OUT, 10), no);
    r.e.handle(Event::Bluetooth(None), at(11));
    assert_eq!(r.act(BtAction::Connect, OUT, 12), no);
    r.e.handle(Event::Audio(AudioEvent::ServiceRestarted), at(13));
    assert_eq!(r.act(BtAction::Connect, OUT, 14), Err(Refusal::Rebinding));
    assert!(r.rec.links().is_empty());
}

#[test]
fn an_action_before_the_first_scan_is_not_ready() {
    let dir = tempfile::tempdir().unwrap();
    state_file(dir.path(), &remembered());
    let fake = Fake::with(vec![spk(), mic()], SPK, MIC);
    fake.world().fail_scan = 1;
    let (e, rec) = boot(fake.clone(), dir.path());
    let mut r = Rig {
        e,
        rec,
        fake,
        _dir: dir,
    };
    assert_eq!(r.act(BtAction::Connect, OUT, 1), Err(Refusal::NotReady));
}

#[test]
fn success_is_the_device_appearing_in_a_scan() {
    let mut r = Rig::new(false);
    r.act(BtAction::Connect, OUT, 10).unwrap();
    r.rescan(100);
    assert_eq!(r.row(OUT).busy, Some(BtAction::Connect), "not there yet");
    r.present(true, 4_000);
    assert_eq!((r.row(OUT).busy, r.error()), (None, None));
    assert!(r.fake.world().sets.is_empty(), "the priority list decides");
    r.e.tick(at(11_000));
    assert_eq!(r.error(), None);
}

#[test]
fn disconnect_succeeds_when_the_device_leaves_a_scan() {
    let mut r = Rig::new(true);
    r.act(BtAction::Disconnect, IN, 10).unwrap();
    assert_eq!(r.rec.links(), [(addr(), BtAction::Disconnect, 1)]);
    assert_eq!(r.row(OUT).busy, Some(BtAction::Disconnect));
    r.present(false, 500);
    assert_eq!((r.row(OUT).busy, r.error()), (None, None));
}

#[test]
fn the_window_times_out_with_the_row_error() {
    let mut r = Rig::new(false);
    r.act(BtAction::Connect, OUT, 10).unwrap();
    assert_eq!(r.e.next_due(), Some(at(10_010)));
    r.e.tick(at(10_009));
    assert_eq!(r.row(OUT).busy, Some(BtAction::Connect));
    r.e.tick(at(10_010));
    assert_eq!(r.row(OUT).busy, None);
    assert_eq!(r.error().unwrap(), "Couldn't connect Pixel Buds Pro");
    assert_eq!(r.row(IN).error, r.error());
    assert_eq!(r.e.next_due(), None);

    let mut r = Rig::new(true);
    r.act(BtAction::Disconnect, OUT, 10).unwrap();
    r.e.tick(at(10_010));
    assert_eq!(r.error().unwrap(), "Couldn't disconnect Pixel Buds Pro");
}

#[test]
fn a_late_appearance_clears_the_timeout_error() {
    let mut r = Rig::new(false);
    r.act(BtAction::Connect, OUT, 10).unwrap();
    r.e.tick(at(10_010));
    r.rescan(11_000);
    assert!(r.error().is_some(), "an unrelated scan keeps the error");
    r.present(true, 12_000);
    assert_eq!(r.error(), None);
}

#[test]
fn a_failed_call_ends_the_window_at_once() {
    let mut r = Rig::new(false);
    r.act(BtAction::Connect, OUT, 10).unwrap();
    r.fail(1, LinkFailure::Error("e".into()), 20);
    assert_eq!(r.error().unwrap(), "Couldn't connect Pixel Buds Pro: e");
    assert_eq!((r.row(OUT).busy, r.e.next_due()), (None, None));
    r.act(BtAction::Connect, OUT, 30).unwrap();
    assert_eq!(r.error(), None, "a new action clears the error");
    r.fail(2, LinkFailure::Denied, 40);
    assert_eq!(
        r.error().unwrap(),
        "Allow usher in System Settings › Privacy & Security › Bluetooth"
    );
}

#[test]
fn a_late_failure_does_not_end_a_newer_window() {
    let mut r = Rig::new(false);
    r.act(BtAction::Connect, OUT, 10).unwrap();
    r.e.tick(at(10_010));
    r.act(BtAction::Connect, OUT, 11_000).unwrap();
    r.fail(1, LinkFailure::Error("old".into()), 15_400);
    assert_eq!(r.row(OUT).busy, Some(BtAction::Connect));
    assert_eq!(r.error(), None);
    r.fail(2, LinkFailure::Error("new".into()), 15_500);
    assert_eq!(r.error().unwrap(), "Couldn't connect Pixel Buds Pro: new");
}

#[test]
fn a_dropped_report_keeps_the_pending_window() {
    let mut r = Rig::new(false);
    r.act(BtAction::Connect, OUT, 10).unwrap();
    r.e.handle(Event::Bluetooth(None), at(20));
    let row = r.row(OUT);
    assert_eq!((row.busy, row.action), (Some(BtAction::Connect), None));
    r.e.tick(at(10_010));
    assert!(r.error().is_some());
}

#[test]
fn a_headset_that_comes_or_goes_asks_for_polls_once() {
    let mut r = Rig::new(false);
    assert_eq!(r.rec.headset_changes(), 0);
    r.present(true, 100);
    assert_eq!(r.rec.headset_changes(), 1);
    r.rescan(1_000);
    assert_eq!(r.rec.headset_changes(), 1);
    r.present(false, 2_000);
    assert_eq!(r.rec.headset_changes(), 2);
    assert_eq!(
        Rig::new(true).rec.headset_changes(),
        1,
        "the first scan counts"
    );
}

#[test]
fn bluetooth_never_touches_the_store_or_activity() {
    let mut r = Rig::new(false);
    r.e.tick(at(5_000));
    let (saves, entries, state) = (r.e.saves(), r.rec.entries(), r.e.state().clone());
    r.act(BtAction::Connect, OUT, 5_010).unwrap();
    r.e.tick(at(20_000));
    r.act(BtAction::Connect, OUT, 20_010).unwrap();
    r.fail(2, LinkFailure::Denied, 20_020);
    r.e.handle(Event::Bluetooth(None), at(20_030));
    r.e.tick(at(40_000));
    assert_eq!((r.e.saves(), r.rec.entries()), (saves, entries));
    assert_eq!(r.e.state(), &state);
    assert!(r.rec.notices().is_empty() && r.fake.world().sets.is_empty());
}

#[test]
fn a_denial_after_the_window_still_explains_the_timeout() {
    let mut r = Rig::new(false);
    r.act(BtAction::Connect, OUT, 10).unwrap();
    r.e.tick(at(10_010));
    r.fail(1, LinkFailure::Error("late".into()), 11_000);
    assert_eq!(r.error().unwrap(), "Couldn't connect Pixel Buds Pro");
    r.fail(1, LinkFailure::Denied, 12_000);
    assert!(r.error().unwrap().starts_with("Allow usher in"));
    r.act(BtAction::Connect, OUT, 13_000).unwrap();
    r.fail(1, LinkFailure::Denied, 13_010);
    assert_eq!(r.error(), None, "a newer attempt is running");
}

#[test]
fn a_failed_attempt_asks_for_a_new_report() {
    let mut r = Rig::new(false);
    r.act(BtAction::Connect, OUT, 10).unwrap();
    r.e.handle(Event::Bluetooth(Some(paired(true))), at(5_000));
    r.e.tick(at(10_010));
    assert_eq!(
        r.row(OUT).action,
        None,
        "the report is wrong until a new poll"
    );
    assert_eq!(r.rec.headset_changes(), 1);
    r.e.handle(Event::Bluetooth(Some(paired(false))), at(13_000));
    r.act(BtAction::Connect, OUT, 13_010).unwrap();
    r.fail(2, LinkFailure::Error("e".into()), 13_020);
    assert_eq!(r.rec.headset_changes(), 2);
}
