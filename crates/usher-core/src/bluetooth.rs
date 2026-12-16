//! Bluetooth headsets: the `system_profiler` report, `pmset` battery levels, and their join
//! to panel rows. Both inputs are undocumented, so odd shapes lose data but never panic.

use crate::{DeviceKey, Role, Snapshot, State, Transport};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// 12 lowercase hex digits.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct BtAddress(String);

impl BtAddress {
    /// Accepts `AA:BB:…`, `aa-bb-…` and the bare form.
    pub fn parse(s: &str) -> Option<BtAddress> {
        let hex = s.replace([':', '-'], "").to_ascii_lowercase();
        (hex.len() == 12 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then_some(BtAddress(hex))
    }

    /// CoreAudio names Bluetooth devices `<address>:output` and `<address>:input`.
    pub fn of_key(key: &DeviceKey) -> Option<BtAddress> {
        Self::parse(key.as_str().split(':').next()?)
    }

    /// The form IOBluetooth takes.
    pub fn dashed(&self) -> String {
        let pairs: Vec<&str> = (0..12).step_by(2).map(|i| &self.0[i..i + 2]).collect();
        pairs.join("-")
    }

    /// The only form that may reach a log.
    pub fn redacted(&self) -> String {
        format!("xx-xx-xx-xx-{}", &self.dashed()[12..])
    }
}

/// Percentages; `main` is a headset with one battery.
#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Battery {
    pub main: Option<u8>,
    pub left: Option<u8>,
    pub right: Option<u8>,
    pub case: Option<u8>,
}

impl Battery {
    pub fn is_empty(&self) -> bool {
        *self == Battery::default()
    }

    fn part(&mut self, id: &str) -> Option<&mut Option<u8>> {
        match id {
            "Single" => Some(&mut self.main),
            "Left" => Some(&mut self.left),
            "Right" => Some(&mut self.right),
            "Case" => Some(&mut self.case),
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct BtDevice {
    pub address: BtAddress,
    pub name: String,
    pub connected: bool,
    pub battery: Battery,
    pub vendor_id: Option<u32>,
    pub product_id: Option<u32>,
}

pub type BtReport = Vec<BtDevice>;

/// Parses `system_profiler SPBluetoothDataType -json`: paired devices and their connection
/// state. Batteries start empty; [`add_batteries`] fills them.
pub fn parse_report(json: &str) -> Result<BtReport, String> {
    let root: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let controllers = root["SPBluetoothDataType"]
        .as_array()
        .ok_or("no SPBluetoothDataType array")?;
    let mut report = Vec::new();
    for controller in controllers {
        for (list, connected) in [("device_connected", true), ("device_not_connected", false)] {
            let entries = controller[list].as_array().into_iter().flatten();
            for (name, info) in entries.filter_map(Value::as_object).flatten() {
                report.extend(bt_device(name, info, connected));
            }
        }
    }
    Ok(report)
}

fn bt_device(name: &str, info: &Value, connected: bool) -> Option<BtDevice> {
    let id = |key: &str| u32::from_str_radix(info[key].as_str()?.strip_prefix("0x")?, 16).ok();
    Some(BtDevice {
        address: BtAddress::parse(info["device_address"].as_str()?)?,
        name: name.to_string(),
        connected,
        battery: Battery::default(),
        vendor_id: id("device_vendorID"),
        product_id: id("device_productID"),
    })
}

/// One Bluetooth power source from `pmset`.
struct Source {
    vendor_id: u32,
    product_id: u32,
    name: String,
    part: String,
    level: Option<u8>,
}

impl Source {
    fn parse(xml: &str) -> Option<Source> {
        let value = plist::Value::from_reader_xml(xml.trim().as_bytes()).ok()?;
        let dict = value.as_dictionary()?;
        let text = |key: &str| dict.get(key)?.as_string();
        let int = |key: &str| dict.get(key)?.as_signed_integer();
        if text("Transport Type")? != "Bluetooth" {
            return None;
        }
        let percent = || {
            let (level, max) = (int("Current Capacity")?, int("Max Capacity")?);
            // checked before the division, which would round -1/1000 and 1001/1000 into range
            if max <= 0 || !(0..=max).contains(&level) {
                return None;
            }
            u8::try_from(level.checked_mul(100)? / max).ok()
        };
        Some(Source {
            vendor_id: int("Vendor ID")?.try_into().ok()?,
            product_id: int("Product ID")?.try_into().ok()?,
            name: text("Name")?.to_string(),
            part: text("Part Identifier")?.to_string(),
            level: percent(),
        })
    }

    fn is_for(&self, d: &BtDevice) -> bool {
        d.connected
            && d.vendor_id == Some(self.vendor_id)
            && d.product_id == Some(self.product_id)
            && d.name == self.name
    }
}

/// Fills batteries from `pmset -g accps -xml`, which prints one plist per power source and no
/// Bluetooth address. Devices match on vendor ID, product ID and name; an ambiguous match gives
/// no battery, because a wrong level is worse than none.
pub fn add_batteries(report: &mut BtReport, pmset: &str) {
    let sources: Vec<Source> = pmset
        .split_inclusive("</plist>")
        .filter_map(Source::parse)
        .collect();
    let twins = |s: &Source| report.iter().filter(|d| s.is_for(d)).count() > 1;
    let usable: Vec<&Source> = sources.iter().filter(|s| !twins(s)).collect();
    for device in report.iter_mut() {
        let own: Vec<&&Source> = usable.iter().filter(|s| s.is_for(device)).collect();
        let parts: BTreeSet<&str> = own.iter().map(|s| s.part.as_str()).collect();
        if parts.len() < own.len() {
            continue;
        }
        for source in own {
            if let Some(slot) = device.battery.part(&source.part) {
                *slot = source.level;
            }
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum BtAction {
    Connect,
    Disconnect,
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BtRequest {
    Connect { key: DeviceKey },
    Disconnect { key: DeviceKey },
}

impl BtRequest {
    pub fn key(&self) -> &DeviceKey {
        match self {
            BtRequest::Connect { key } | BtRequest::Disconnect { key } => key,
        }
    }

    pub fn action(&self) -> BtAction {
        match self {
            BtRequest::Connect { .. } => BtAction::Connect,
            BtRequest::Disconnect { .. } => BtAction::Disconnect,
        }
    }
}

/// What the panel adds to a Bluetooth row.
#[derive(Serialize, Clone, PartialEq, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct BtRow {
    pub battery: Option<Battery>,
    pub action: Option<BtAction>,
    pub busy: Option<BtAction>,
    pub error: Option<String>,
}

/// Joins the report to the panel's Bluetooth rows by address. `busy` and `error` stay `None`:
/// the engine overlays them.
pub fn bt_rows(
    state: &State,
    snap: &Snapshot,
    report: Option<&BtReport>,
) -> BTreeMap<DeviceKey, BtRow> {
    let Some(report) = report else {
        return BTreeMap::new();
    };
    let keys = Role::ALL
        .into_iter()
        .flat_map(|role| state.list(role).order.iter().chain(snap.current.get(role)));
    keys.filter(|key| is_bluetooth(state, snap, key))
        .filter_map(|key| {
            let address = BtAddress::of_key(key)?;
            let device = report.iter().find(|d| d.address == address)?;
            Some((key.clone(), bt_row(state, snap, key, device)))
        })
        .collect()
}

fn is_bluetooth(state: &State, snap: &Snapshot, key: &DeviceKey) -> bool {
    let live = snap.device(key).map(|d| d.transport);
    let remembered = state.devices.get(key).map(|r| r.transport);
    [live, remembered].contains(&Some(Transport::Bluetooth))
}

fn bt_row(state: &State, snap: &Snapshot, key: &DeviceKey, device: &BtDevice) -> BtRow {
    let here = snap.is_connected(key);
    let action = if here {
        Some(BtAction::Disconnect)
    } else {
        // the report can lag behind the scan, where the headset's other role may already be live
        let live = snap.devices.iter().any(|d| {
            d.transport == Transport::Bluetooth
                && BtAddress::of_key(&d.uid).as_ref() == Some(&device.address)
        });
        (state.devices.contains_key(key) && !device.connected && !live).then_some(BtAction::Connect)
    };
    BtRow {
        battery: (here && !device.battery.is_empty()).then_some(device.battery),
        action,
        ..BtRow::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DeviceRecord, DeviceSnapshot, PerRole};

    const CONNECTED: &str = include_str!("../tests/fixtures/bt-connected.json");
    const IDLE: &str = include_str!("../tests/fixtures/bt-idle.json");
    const POWER: &str = include_str!("../tests/fixtures/bt-power.xml");

    fn addr(n: u8) -> BtAddress {
        BtAddress::parse(&format!("aa-bb-cc-00-00-{n:02x}")).unwrap()
    }

    fn headset(n: u8, connected: bool, main: Option<u8>) -> BtDevice {
        BtDevice {
            address: addr(n),
            name: "Buds".into(),
            connected,
            battery: Battery {
                main,
                ..Battery::default()
            },
            vendor_id: Some(1),
            product_id: Some(2),
        }
    }

    fn source(name: &str, part: &str, level: i64, max: i64) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>Transport Type</key><string>Bluetooth</string>
<key>Name</key><string>{name}</string>
<key>Vendor ID</key><integer>1</integer>
<key>Product ID</key><integer>2</integer>
<key>Part Identifier</key><string>{part}</string>
<key>Current Capacity</key><integer>{level}</integer>
<key>Max Capacity</key><integer>{max}</integer>
</dict></plist>
"#
        )
    }

    fn batteries(mut report: BtReport, pmset: &str) -> Vec<Battery> {
        add_batteries(&mut report, pmset);
        report.into_iter().map(|d| d.battery).collect()
    }

    fn device(uid: &str, transport: Transport) -> DeviceSnapshot {
        DeviceSnapshot {
            uid: uid.into(),
            name: "Buds".into(),
            transport,
            alive: true,
            hidden: false,
            input_streams: u32::from(uid.ends_with(":input")),
            output_streams: u32::from(!uid.ends_with(":input")),
            serialless_usb: false,
        }
    }

    fn snap(devices: Vec<DeviceSnapshot>) -> Snapshot {
        Snapshot {
            devices,
            current: PerRole::default(),
        }
    }

    fn remember(state: &mut State, role: Role, uid: &str, transport: Transport) {
        state.list_mut(role).order.push(uid.into());
        state.devices.insert(
            uid.into(),
            DeviceRecord {
                name: "Buds".into(),
                transport,
                roles: [role].into(),
                last_seen: None,
                family: None,
            },
        );
    }

    #[test]
    fn addresses_normalise_from_every_form() {
        let a = BtAddress::parse("AA:BB:CC:00:00:01").unwrap();
        assert_eq!(Some(a.clone()), BtAddress::parse("aa-bb-cc-00-00-01"));
        assert_eq!(Some(a.clone()), BtAddress::parse("AABBCC000001"));
        assert_eq!(
            Some(a.clone()),
            BtAddress::of_key(&"aa-bb-cc-00-00-01:output".into())
        );
        assert_eq!(a.dashed(), "aa-bb-cc-00-00-01");
        assert_eq!(a.redacted(), "xx-xx-xx-xx-00-01");
        assert_eq!(BtAddress::of_key(&"BuiltInSpeakerDevice".into()), None);
        assert_eq!(BtAddress::parse("AA:BB:CC:00:00"), None);
        assert_eq!(BtAddress::parse("é-bb-cc-00-00-01"), None);
    }

    #[test]
    fn the_connected_fixture_parses_every_headset() {
        let r = parse_report(CONNECTED).unwrap();
        let connected: Vec<_> = r.iter().filter(|d| d.connected).collect();
        assert_eq!(r.len(), 4);
        assert_eq!(connected.len(), 2);
        assert_eq!(
            (connected[0].name.as_str(), &connected[0].address),
            ("Pixel Buds Pro", &addr(2))
        );
        assert_eq!(
            (connected[1].name.as_str(), &connected[1].address),
            ("QC35", &addr(3))
        );
        assert_eq!(
            (connected[1].vendor_id, connected[1].product_id),
            (Some(0x9e), Some(0x400c))
        );
        assert!(r.iter().all(|d| d.battery.is_empty()));
    }

    #[test]
    fn the_idle_fixture_lists_paired_devices_as_not_connected() {
        let r = parse_report(IDLE).unwrap();
        assert_eq!(r.len(), 4);
        assert!(r.iter().all(|d| !d.connected));
        assert!(batteries(r, POWER).iter().all(Battery::is_empty));
    }

    #[test]
    fn the_power_fixture_fills_both_headsets() {
        let mut r = parse_report(CONNECTED).unwrap();
        add_batteries(&mut r, POWER);
        let main: Vec<_> = r
            .iter()
            .map(|d| (d.name.as_str(), d.battery.main))
            .collect();
        assert_eq!(
            main,
            [
                ("Pixel Buds Pro", Some(92)),
                ("QC35", Some(80)),
                ("Magic Trackpad", None),
                ("MacBook Pro", None)
            ]
        );
    }

    #[test]
    fn an_ambiguous_or_partial_match_gives_no_battery() {
        let none = Battery::default();
        let one = source("Buds", "Single", 80, 100);
        let twins = vec![headset(1, true, None), headset(2, true, None)];
        assert_eq!(batteries(twins, &one), [none, none]);
        let idle_twin = vec![headset(1, true, None), headset(2, false, None)];
        assert_eq!(batteries(idle_twin, &one)[0].main, Some(80));

        let single = || vec![headset(1, true, None)];
        assert_eq!(
            batteries(single(), &source("Other", "Single", 80, 100)),
            [none]
        );
        let doubled = one.clone() + &source("Buds", "Single", 70, 100) + &one;
        assert_eq!(batteries(single(), &doubled), [none]);
        assert_eq!(batteries(single(), "garbage"), [none]);
        assert_eq!(
            batteries(single(), &format!("garbage</plist>{one}"))[0].main,
            Some(80)
        );
        let no_ids = BtDevice {
            vendor_id: None,
            ..headset(1, true, None)
        };
        assert_eq!(batteries(vec![no_ids], &one), [none]);
    }

    #[test]
    fn capacity_scales_and_rejects_values_out_of_range() {
        let level = |cur, max| {
            batteries(
                vec![headset(1, true, None)],
                &source("Buds", "Single", cur, max),
            )[0]
            .main
        };
        assert_eq!(level(30, 60), Some(50));
        assert_eq!(level(0, 100), Some(0));
        assert_eq!(level(105, 100), None);
        assert_eq!(level(-1, 100), None);
        assert_eq!(level(50, 0), None);
        assert_eq!(level(i64::MAX, 100), None);
    }

    #[test]
    fn capacity_out_of_bounds_is_not_rounded_into_range() {
        for (level, max) in [(-1, 1000), (1001, 1000), (-10, -20), (0, 0)] {
            let got = batteries(
                vec![headset(1, true, None)],
                &source("Buds", "Single", level, max),
            );
            assert_eq!(got[0], Battery::default(), "{level}/{max}");
        }
    }

    #[test]
    fn buds_fill_left_right_and_case() {
        let text = source("Buds", "Left", 80, 100)
            + &source("Buds", "Right", 75, 100)
            + &source("Buds", "Case", 40, 100);
        assert_eq!(
            batteries(vec![headset(1, true, None)], &text),
            [Battery {
                main: None,
                left: Some(80),
                right: Some(75),
                case: Some(40)
            }]
        );
    }

    #[test]
    fn odd_shapes_parse_without_panic() {
        assert_eq!(parse_report(r#"{"SPBluetoothDataType":[{}]}"#), Ok(vec![]));
        let r = parse_report(
            r#"{"SPBluetoothDataType":[7,{"device_connected":[{"X":{"device_address":"AA-BB-CC-00-00-09","device_vendorID":"zz"}},{"Y":{}},{"Z":3},null]}]}"#,
        )
        .unwrap();
        assert_eq!((r.len(), r[0].battery), (1, Battery::default()));
        assert_eq!(r[0].vendor_id, None);
        assert!(parse_report("{}").is_err() && parse_report("not json").is_err());
    }

    #[test]
    fn both_role_keys_of_one_headset_get_the_same_row() {
        let (out, inp) = ("aa-bb-cc-00-00-01:output", "aa-bb-cc-00-00-01:input");
        let mut state = State::default();
        remember(&mut state, Role::Output, out, Transport::Bluetooth);
        remember(&mut state, Role::Input, inp, Transport::Bluetooth);
        let snap = snap(vec![
            device(out, Transport::Bluetooth),
            device(inp, Transport::Bluetooth),
        ]);
        let rows = bt_rows(&state, &snap, Some(&vec![headset(1, true, Some(80))]));
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[&out.into()], rows[&inp.into()]);
        assert_eq!(rows[&out.into()].battery.unwrap().main, Some(80));
        assert_eq!(rows[&out.into()].action, Some(BtAction::Disconnect));
    }

    #[test]
    fn an_unranked_current_device_still_gets_a_row() {
        let key = DeviceKey::from("aa-bb-cc-00-00-01:output");
        let mut snap = snap(vec![device(key.as_str(), Transport::Bluetooth)]);
        snap.current.output = Some(key.clone());
        let report = vec![headset(1, true, None)];
        let rows = bt_rows(&State::default(), &snap, Some(&report));
        assert_eq!(rows[&key].action, Some(BtAction::Disconnect));
    }

    #[test]
    fn connect_only_for_a_remembered_paired_disconnected_row() {
        let key = "aa-bb-cc-00-00-01:output";
        let mut state = State::default();
        remember(&mut state, Role::Output, key, Transport::Bluetooth);
        let empty = snap(vec![]);
        let action = |report: &BtReport| {
            bt_rows(&state, &empty, Some(report))
                .get(&key.into())
                .map(|r| r.action)
        };
        assert_eq!(
            action(&vec![headset(1, false, None)]),
            Some(Some(BtAction::Connect))
        );
        assert_eq!(action(&vec![headset(1, true, None)]), Some(None));
        assert_eq!(action(&vec![headset(2, false, None)]), None);
        assert!(bt_rows(&state, &empty, None).is_empty());
        // a stale report: the other role is already in the scan
        let half = snap(vec![device(
            "aa-bb-cc-00-00-01:input",
            Transport::Bluetooth,
        )]);
        let rows = bt_rows(&state, &half, Some(&vec![headset(1, false, None)]));
        assert_eq!(rows[&key.into()].action, None);
    }

    #[test]
    fn no_badge_without_data_and_none_for_non_bluetooth_rows() {
        let key = "aa-bb-cc-00-00-01:output";
        let usb = "aa-bb-cc-00-00-02:output";
        let mut state = State::default();
        remember(&mut state, Role::Output, key, Transport::Bluetooth);
        remember(&mut state, Role::Output, usb, Transport::Usb);
        let snap = snap(vec![
            device(key, Transport::Bluetooth),
            device(usb, Transport::Usb),
        ]);
        let report = vec![headset(1, true, None), headset(2, true, Some(50))];
        let rows = bt_rows(&state, &snap, Some(&report));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[&key.into()].battery, None);
    }

    #[test]
    fn requests_parse_from_the_panel_shape() {
        let r: BtRequest = serde_json::from_str(r#"{"kind":"connect","key":"k"}"#).unwrap();
        assert_eq!((r.action(), r.key().as_str()), (BtAction::Connect, "k"));
        let r: BtRequest = serde_json::from_str(r#"{"kind":"disconnect","key":"k"}"#).unwrap();
        assert_eq!(r.action(), BtAction::Disconnect);
    }
}
