# usher M8: Bluetooth Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Connected Bluetooth rows in the panel show their battery level. Remembered Bluetooth rows get **Connect** or **Disconnect** in their `…` menu. Ships as 0.4.0.

**Architecture:**
- **Battery and paired state:**
  - A poller thread in `src-tauri` runs `system_profiler SPBluetoothDataType -json` with a 5 s timeout.
  - A pure parser in `usher-core` turns the JSON into a `BtReport`. The report reaches the engine as `Event::Bluetooth`.
  - The engine joins the report with its snapshot and state into `PanelView.bluetooth`, keyed by row key.
- **Connect and Disconnect:**
  - These are engine events, `Event::BtAction`.
  - The engine checks the request, starts a 10 s pending window, and asks the `Shell` to run the blocking IOBluetooth call on a short-lived worker thread.
  - Success is the device appearing in a scan (or leaving one).
  - A failed call comes back as `Event::BtFailed`. The window's deadline gives the timeout error.
- **Threads:** nothing new runs on the engine thread or the main thread, except what the entry gate forces (Task 1).

**Tech Stack:**
- New dependency: `objc2-io-bluetooth` 0.3.2 (feature `IOBluetoothDevice`). With it, `objc2-foundation` 0.3.2 (already in `Cargo.lock`) gets feature `NSString`, both in `usher-coreaudio` only.
- Everything else already exists: `serde_json`, `std::process::Command`, React 19, Vitest with happy-dom.

**Spec:** `docs/superpowers/specs/2026-11-24-usher-v2-design.md`. Sections: §2, §3, §7 (M8, including §7.0.1, the entry gate), §8, §9 (ADR 0012), §10, §11 (release 0.4.0) and §12. Spike evidence: `docs/audit/bluetooth-spike.md`. The v1 spec and ADRs 0006 and 0013 still hold.

**Branch:** `feat/m8-bluetooth` from `main` at 92471ea. One PR.

## Amendments after the entry gate (2026-12-16)

`docs/audit/bluetooth-gate.md` has the evidence. Where older text in this plan disagrees, this section wins.

- **Battery** comes from `pmset -g accps -xml`, not `system_profiler`. `system_profiler` gives paired and connected state only.
- The poller runs both commands, each with the 5 s timeout. If `pmset` fails, the report goes out with empty batteries, so Connect and Disconnect stay. If `system_profiler` fails, the report is dropped.
- **Threading:** `link` runs on a background thread.
- **Denial** is read from `CBManager.authorization` after a failed call, not from the `IOReturn`.
- **Attempt ids:** a failed connect returns after about 15.4 s, past the 10 s window, so a failure names its attempt.
- **Polls after a change:** `bt_appeared` became `bt_changed`. It also fires when a headset leaves, because the old report would hide Connect for up to 60 s after a Disconnect.
- **Stale report:** Connect is not offered while the scan already has the headset's other role.

## Global Constraints

- **Size limits:**
  - Non-test `.rs`, `.ts`, `.tsx` files stay at 300 lines or fewer, and functions at 40 or fewer.
  - `src-tauri/src/engine/mod.rs` is at 293 lines. Task 3 first moves `Clock`, `PanelView` and `view()` into `engine/view.rs`. New engine logic goes in `engine/bluetooth.rs`.
  - `src-tauri/src/store.rs` is at 300 lines: do not touch it.
  - `builder()` in `src-tauri/src/lib.rs` is at 40 lines. If the new handler pushes it over, move the `generate_handler!` list into `fn handlers<R: Runtime>() -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static`.
- **`unsafe`:** only in `crates/usher-coreaudio/src/bluetooth.rs`, and every block carries a `// SAFETY:` line. `usher-core` stays pure: no process, no thread, no clock.
- **Never block:**
  - No `system_profiler` run and no IOBluetooth call on the engine thread or the main thread (spec §2 anti-goal).
  - A Bluetooth failure never affects switching (spec §3).
- **Engine-only writes:** Bluetooth never writes CoreAudio state and never changes the store, the priority lists, the Activity log or the notices. Connect does not select the device: the priority list decides (spec §2 non-goal).
- **Copy (verbatim):**
  - Badges: `80%` for a single battery; `L 80 · R 75 · case 40` for buds. The separator is ` · ` (U+00B7 with spaces).
  - Menu items: `Connect` and `Disconnect`.
  - Row status: `Connecting…` and `Disconnecting…` (U+2026).
  - Row errors:
    - timeout: `Couldn't connect <name>` and `Couldn't disconnect <name>`;
    - failed call: `Couldn't connect <name>: <error>` and `Couldn't disconnect <name>: <error>`;
    - permission denied: `Allow usher in System Settings › Privacy & Security › Bluetooth` (U+203A).
  - `Refusal::NoBluetooth` displays `Bluetooth is not available for this device right now`.
  - `NSBluetoothAlwaysUsageDescription`: `usher connects and disconnects your Bluetooth headsets when you ask it to.`
- **Values:**
  - `system_profiler` timeout: 5 s. When it passes, the child is killed and waited for.
  - Poll on panel show, every 60 s while the panel is shown, and 3 s and 15 s after a scan adds a Bluetooth device.
  - Pending window: 10 s.
  - Low battery: any shown value ≤ 20 uses `--warn`.
  - Addresses compare as 12 lowercase hex digits.
- **IPC:** command `bt_action`, in `PANEL_COMMANDS` only. JSON shape: `{"kind":"connect","key":"<uid>"}` or `{"kind":"disconnect","key":"<uid>"}`.
- **Privacy:**
  - Fixtures, tests, docs, logs and PR text carry no real Bluetooth address, serial or owner name.
  - Logs print an address only in the redacted form `xx-xx-xx-xx-<last two bytes>`, using the shape of `Redactor::uid`.
  - Briefs forbid reading `~/Library/Application Support/com.cef62.usher/`.
- **Hardware safety:**
  - Agents never run Connect or Disconnect, the probe's `connect` and `disconnect` modes, the app, `pnpm tauri dev`, or `cargo test -- --ignored`.
  - Agents may run `system_profiler SPBluetoothDataType -json` read-only, but never print an address from its output.
- **Quality gate (CONTRIBUTING):**
  - Verify: `pnpm build`, `pnpm test`, `pnpm check:size`, `pnpm docs:build`, `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`.
  - App build: `pnpm build:app`.
  - Report the gate as a table.
- One `minor` changeset (Task 6). The site's Usage page, the README and the screenshots move with the UI (Task 6).

## Owner prerequisites

Task 1 stops for the owner:
- Capture two `system_profiler` files: one with AirPods, Pixel Buds Pro and QC35 connected, and one with all three disconnected but paired.
- Run the probe: `uids`, then `connect` and `disconnect` on one paired headset.
- Watch the permission prompt twice: first build, and after a rebuild.

Tasks 2 to 6 start only after the owner's results are in `docs/audit/bluetooth-gate.md` and Task 1's ruling is recorded.

## Review Focus

1. **`system_profiler` hangs or runs slow** (Bluetooth daemon busy, first run after boot).
   - Expected: the child is killed at 5 s, the report is dropped, so badges and Connect/Disconnect hide.
   - One `warn` per failure streak. Switching and the panel stay responsive.
   - Pinned in Task 4 (`run_with_timeout_kills_a_slow_child`, with a 200 ms timeout on `sleep 5`).
2. **One headset is two rows** (`<addr>:output` and `<addr>:input`).
   - Expected: both rows show the same badge and the same action.
   - Connect from either row starts one pending window, keyed by address, and both rows show `Connecting…`.
   - A second request for the same address while one is pending gets `Ok` and starts nothing.
   - Pinned in Task 2 (`both_role_keys_of_one_headset_get_the_same_row`) and Task 3 (`a_second_connect_for_the_same_address_is_a_no_op`).
3. **The device appears after the 10 s window ran out.**
   - Expected: the timeout error shows, then clears as soon as a scan shows the device connected.
   - Pinned in Task 3 (`a_late_appearance_clears_the_timeout_error`).
4. **The report is lost while an action is pending** (a poll failed).
   - Expected: the menu items hide, `Connecting…` stays, and the deadline still fires its error.
   - Pinned in Task 3 (`a_dropped_report_keeps_the_pending_window`).
5. **Bluetooth is off, or the JSON has an unknown shape.** Cases: no `device_connected` key, a battery of `"NaN"` or `"105%"`, an address in `:` or `-` form, a device entry with no address.
   - Expected: an empty or partial report, never a panic.
   - A missing `SPBluetoothDataType` array is an `Err`: it counts as a failure.
   - Pinned in Task 2 (`odd_shapes_parse_without_panic`).

## Decisions the spec leaves open

1. **The shell runs the IOBluetooth call, not the engine.**
   - The engine holds `A: AudioSystem`, which is neither `Send` nor `'static`, and it has no sender for its own events.
   - So the engine calls `Shell::bt_link(address, connect)`. `TauriShell` spawns a worker thread that calls `usher_coreaudio::bluetooth::link`. On `Err` it sends `Event::BtFailed`.
   - The engine still owns the request check, the 10 s window and the outcome (spec §7.2). The fake shell records calls.
   - If Task 1 finds that IOBluetooth needs the main run loop, only `TauriShell::bt_link` changes (see Task 1 Step 5).
2. **No `minor_type` field.** Rows match remembered audio keys by address, so the report needs no type filter. `BtDevice` is `{ address, name, connected, battery }`.
3. **`PanelView.bluetooth: BTreeMap<DeviceKey, BtRow>`** sits next to the rows, not inside `PanelRow`, so `panel_state` and every existing row test stay unchanged.
   - A key is present only for a Bluetooth row whose address is in the current report, or that has a pending action or an error.
   - Both role keys of one headset map to equal `BtRow`s.
4. **Which rows get which action** (`usher_core::bt_rows`). A row is Bluetooth when its snapshot device or its `DeviceRecord` has `Transport::Bluetooth`, and its key parses to an address.
   - **Connect:** the key is remembered (in `state.devices`), not connected in the snapshot, and the report lists the address as paired and not connected.
   - **Disconnect:** the key is connected in the snapshot, and the report lists the address.
   - **Battery:** the key is connected and the report has a battery for the address. A device with no data gets no badge.
   - **No report:** nothing at all.
5. **Refusals (`Event::BtAction` reply):**
   - `NotReady`: no snapshot yet.
   - `Rebinding`: coreaudiod is restarting.
   - `NoBluetooth`: the key has no address, no report, or the action is not on offer for that row right now.
   - An action already pending for the address replies `Ok(())` and starts nothing.
6. **Errors:**
   - Each address has at most one error. A new action for the address clears it, and so does a scan where the address's connected state changed.
   - On permission denied, `link` returns `LinkError::Denied`, and the row shows the System Settings text. Task 1 decides how denial is detected: the probe prints the `IOReturn` code observed on denial.
7. **`bt_appeared`:**
   - After a scan, the engine compares the Bluetooth addresses connected in the new snapshot with the old one.
   - Any new address calls `Shell::bt_appeared()` once. The poller then schedules polls at +3 s and +15 s.
   - The first scan after launch counts too: the old address set is empty.
8. **Poll timing** lives in a pure `PollPlan` (Task 4).
   - The 60 s repeat runs only while the panel is shown.
   - The +3 s and +15 s polls run whether the panel is shown or not.
   - A poll already due is not added twice.

## File structure

| File | Responsibility | Budget |
|---|---|---|
| `scripts/bt-probe/` (`main.rs` example + `bundle.sh`) | entry-gate probe: `uids`, `connect`, `disconnect`, in an ad-hoc-signed `LSUIElement` bundle | 120 |
| `docs/audit/bluetooth-gate.md` | owner results and the ruling | — |
| `crates/usher-core/src/bluetooth.rs` | `BtAddress`, `Battery`, `BtDevice`, `BtReport`, `parse_report`, `BtRow`, `BtAction`, `BtRequest`, `bt_rows` | 220 |
| `crates/usher-core/tests/fixtures/bt-*.json` | redacted owner captures | data |
| `src-tauri/src/engine/view.rs` | `Clock`, `PanelView`, `view()` (moved, plus the `bluetooth` field) | 70 |
| `src-tauri/src/engine/bluetooth.rs` | report, pending window, errors, `bt_appeared` detection | 150 |
| `src-tauri/src/engine/{mod,command,thread,exec}.rs` | variants, field, dispatch, `next_due`, `tick`, `Refusal::NoBluetooth`, `EngineHandle::bt_action`, the scan hook | +30 |
| `crates/usher-coreaudio/src/bluetooth.rs` | `link(address, connect) -> Result<(), LinkError>` (`unsafe`) | 60 |
| `src-tauri/src/bluetooth.rs` | `PollPlan`, `run_with_timeout`, poller thread, `panel_shown` and `panel_hidden`, the link worker | 180 |
| `src-tauri/src/{shell,panel/mod,commands,lib}.rs`, `src-tauri/Info.plist` | `Shell` methods, show and hide hooks, `bt_action`, the usage string | +50 |
| `src-tauri/tests/{common/mod.rs,bluetooth.rs}` | fake shell records, engine scenarios | tests |
| `src/types.ts`, `src/api.ts` | `Battery`, `BtRow`, `View.bluetooth`, `panelApi.btAction` | +10 |
| `src/panel/{text.ts,DeviceRow.tsx,RoleList.tsx,panel.css}` | `batteryText`, badge, menu items, status and error line | +60 |
| docs, site, ADR 0012, QA, changeset | Task 6 | — |

---

### Task 1: Entry gate (spec §7.0.1)

**Files:**
- Create:
  - `scripts/bt-probe/main.rs`, wired as `[[example]] name = "bt_probe" path = "../../scripts/bt-probe/main.rs"` in `crates/usher-coreaudio/Cargo.toml`;
  - `scripts/bt-probe/bundle.sh`;
  - `docs/audit/bluetooth-gate.md`.
- Modify: `crates/usher-coreaudio/Cargo.toml` (the dependency from the Tech Stack line, used by the probe and later by Task 4).
- The fixtures come in Step 4: `crates/usher-core/tests/fixtures/bt-connected.json`, `bt-idle.json`.

**Interfaces:**
- Produces:
  - the gate report;
  - the two redacted fixtures (Task 2);
  - the ruling on threading (Task 4's `TauriShell::bt_link`) and on detecting a denial (Task 4's `LinkError::Denied`).

- [x] **Step 1: Write the probe.** `bt_probe <mode>` writes every line to stdout and to `~/Library/Logs/usher-bt-probe.log`. Modes:
  - **`uids`:**
    - For each device in `CoreAudioSystem::new().scan()` with `Transport::Bluetooth`, print `<name>: uid shape ok|unexpected; address in system_profiler: yes|no`.
    - "yes" means the UID's 12 hex digits appear in the `system_profiler SPBluetoothDataType -json` text once both are normalised (drop `:` and `-`, lowercase).
    - It never prints an address.
  - **`connect <address>`** and **`disconnect <address>`:**
    - On a spawned thread with no run loop, call `IOBluetoothDevice::deviceWithAddressString`, then `openConnection` or `closeConnection`.
    - Print the redacted address, the `IOReturn` in hex, the elapsed ms, and whether `isConnected` is true afterwards.
    - Then wait up to 15 s on the main thread with `std::thread::sleep`. The main thread must not run a run loop, so the probe proves the background path.
  - **`connect-main <address>`:** the same call made on the main thread, for comparison when the background path fails.
- [x] **Step 2: Write `bundle.sh`.** It builds the example in release mode and lays out `target/bt-probe/BtProbe.app` with an `Info.plist`: `LSUIElement` true, `CFBundleIdentifier` `com.cef62.usher.btprobe`, and the usage string from Global Constraints. With `--no-usage`, it leaves the usage string out. It then signs with `codesign -s - --force`.
  - Run it as `open -W --stdout /dev/stdout --stderr /dev/stderr target/bt-probe/BtProbe.app --args <mode> …`, so TCC treats it as an app, not as Terminal.
  - Verify: `bash scripts/bt-probe/bundle.sh && codesign -dv target/bt-probe/BtProbe.app` shows `Signature=adhoc`. Agents run `uids` only.
- [x] **Step 3: Stop for the owner.** Hand over one copyable block with these steps:
  1. Connect AirPods, Pixel Buds Pro and QC35. Run `system_profiler SPBluetoothDataType -json > ~/Desktop/bt-connected.json`.
  2. Disconnect all three. Run `system_profiler SPBluetoothDataType -json > ~/Desktop/bt-idle.json`.
  3. With the AirPods and any LE Audio device connected, run the probe's `uids` mode and paste its output.
  4. Build with `--no-usage` and run `connect` on a disconnected headset. Report whether it aborts.
  5. Rebuild normally and run `connect`. Report the prompt, allow it, and paste the output. Run `disconnect` and paste the output.
  6. Deny once in System Settings › Privacy & Security › Bluetooth, run `connect`, and paste the `IOReturn`. Then allow again.
  7. Run `bundle.sh` again, which changes the code hash, then run `connect`. Report whether it prompts again.
- [x] **Step 4: Redact the captures into fixtures** with a scratchpad script that never prints a value.
  - Replace every address with a made-up one, keeping the format and a consistent mapping. Use the `AA:BB:CC:00:00:0n` form (n = 1, 2, 3…).
  - Replace every `*serial*` value with `REDACTED`.
  - Replace `controller_address` and every vendor or product ID that identifies the Mac.
  - Strip the owner's name from device names (`<Name>'s AirPods Pro` → `AirPods Pro`).
  - Check: `grep -Eio '([0-9a-f]{2}[:-]){5}[0-9a-f]{2}' fixtures/*.json | sort -u` lists only made-up addresses.
- [x] **Step 5: Write `docs/audit/bluetooth-gate.md`.** Cover:
  - which brands report which battery keys;
  - the UID ↔ address result;
  - background versus main thread;
  - blocking time;
  - the abort without the usage string;
  - the denial `IOReturn`;
  - the re-prompt after a rebuild.
  - End with **Ruling**:
    - **Background thread works:** Task 4 runs `link` on `std::thread::spawn`.
    - **Main thread needed:** Task 4's `bt_link` dispatches with `AppHandle::run_on_main_thread`, using `openConnection:` with a delegate target (asynchronous, returns at once). The engine's 10 s window and scan-based success stay unchanged. ADR 0012 records the change.
    - **The UID ↔ address rule fails for a device class** (LE Audio, for example): `bt_rows` skips keys whose address is not in the report. That class gets no badge and no action, which ADR 0012 records.
- [x] **Step 6: Commit:** `chore: Bluetooth entry-gate probe, owner results and fixtures`

---

### Task 2: Bluetooth report and row join (usher-core)

**Files:**
- Create: `crates/usher-core/src/bluetooth.rs`.
- Modify: `crates/usher-core/src/lib.rs` (`mod bluetooth; pub use bluetooth::*;`).
- Test: inline, plus the Task 1 fixtures loaded with `include_str!("../tests/fixtures/bt-connected.json")`.

**Interfaces:**
- Produces in `usher_core`:
  - `#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)] pub struct BtAddress(String)`: 12 lowercase hex digits.
    - `BtAddress::parse(s: &str) -> Option<BtAddress>` accepts `aa:bb:…`, `AA-BB-…` and bare forms.
    - `BtAddress::of_key(key: &DeviceKey) -> Option<BtAddress>` reads the part before the first `:` of a `<addr>:output|:input` key.
    - `fn dashed(&self) -> String` gives `aa-bb-cc-dd-ee-ff`, the form passed to `deviceWithAddressString`.
    - `fn redacted(&self) -> String` gives `xx-xx-xx-xx-ee-ff`.
  - `#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug, Default)] #[serde(rename_all = "camelCase")] pub struct Battery { pub main: Option<u8>, pub left: Option<u8>, pub right: Option<u8>, pub case: Option<u8> }`. `Battery::is_empty()` is true when all four are `None`.
  - `#[derive(Clone, PartialEq, Debug)] pub struct BtDevice { pub address: BtAddress, pub name: String, pub connected: bool, pub battery: Battery }`.
  - `pub type BtReport = Vec<BtDevice>;`
  - `BtDevice` also has `vendor_id: Option<u32>` and `product_id: Option<u32>`, from the `0x…` prefix of `device_vendorID` and `device_productID`.
  - `pub fn add_batteries(report: &mut BtReport, pmset: &str)`:
    - It splits the text after each `</plist>` and parses each part with the `plist` crate (already in `Cargo.lock`). A bad part is skipped.
    - It uses only sources with `Transport Type` = `Bluetooth`, and matches connected devices on vendor ID, product ID and name, all three.
    - `Part Identifier` `Single` fills `main`; `Left`, `Right` and `Case` fill their fields. The value is `Current Capacity` × 100 / `Max Capacity`; outside 0..=100 it is `None`.
    - Two connected devices with the same three values get no battery. So do two sources for the same device and part.
  - `pub fn parse_report(json: &str) -> Result<BtReport, String>`:
    - It reads `SPBluetoothDataType[*].device_connected[*]{name: {...}}` (connected) and `device_not_connected` the same way (not connected).
    - From each entry it reads `device_address` and the two ids. `battery` starts empty.
    - An entry with no parseable address is skipped.
    - `Err` only when the JSON does not parse or `SPBluetoothDataType` is not an array.
  - `#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)] #[serde(rename_all = "camelCase")] pub enum BtAction { Connect, Disconnect }`.
  - `#[derive(Deserialize, Clone, PartialEq, Debug)] #[serde(tag = "kind", rename_all = "camelCase")] pub enum BtRequest { Connect { key: DeviceKey }, Disconnect { key: DeviceKey } }`, with `fn key(&self) -> &DeviceKey` and `fn action(&self) -> BtAction`.
  - `#[derive(Serialize, Clone, PartialEq, Debug, Default)] #[serde(rename_all = "camelCase")] pub struct BtRow { pub battery: Option<Battery>, pub action: Option<BtAction>, pub busy: Option<BtAction>, pub error: Option<String> }`.
  - `pub fn bt_rows(state: &State, snap: &Snapshot, report: Option<&BtReport>) -> BTreeMap<DeviceKey, BtRow>`:
    - It fills `battery` and `action` per Decision 4. `busy` and `error` stay `None`: the engine overlays them.
    - It considers every key of `panel_state`'s rows: each role list's order, plus the current key.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn addresses_normalise_from_every_form() {
    let a = BtAddress::parse("AA:BB:CC:00:00:01").unwrap();
    assert_eq!(Some(a.clone()), BtAddress::parse("aa-bb-cc-00-00-01"));
    assert_eq!(Some(a.clone()), BtAddress::of_key(&"aa-bb-cc-00-00-01:output".into()));
    assert_eq!((a.dashed().as_str(), a.redacted().as_str()), ("aa-bb-cc-00-00-01", "xx-xx-xx-xx-00-01"));
    assert_eq!(BtAddress::of_key(&"BuiltInSpeakerDevice".into()), None);
    assert_eq!(BtAddress::parse("AA:BB:CC:00:00"), None);
}
#[test] fn the_connected_fixture_parses_every_headset() {
    let r = parse_report(include_str!("../tests/fixtures/bt-connected.json")).unwrap();
    // "QC35" and "Pixel Buds Pro" are connected; every other device is not; every battery is empty
}
#[test] fn the_power_fixture_fills_both_headsets() { /* add_batteries with bt-power.xml → QC35 main 80, Pixel Buds Pro main 92; the internal battery matches nothing */ }
#[test] fn an_ambiguous_or_partial_match_gives_no_battery() { /* two connected twins → both empty; same ids but another name → empty; garbage text → report unchanged */ }
#[test] fn buds_fill_left_right_and_case() { /* three sources with Part Identifier Left, Right, Case */ }
#[test] fn the_idle_fixture_lists_paired_devices_as_not_connected() { /* every device has connected == false */ }
#[test] fn odd_shapes_parse_without_panic() {
    assert_eq!(parse_report(r#"{"SPBluetoothDataType":[{}]}"#), Ok(vec![]));
    let r = parse_report(r#"{"SPBluetoothDataType":[{"device_connected":[{"X":{"device_address":"AA-BB-CC-00-00-09","device_vendorID":"zz"}},{"Y":{}}]}]}"#).unwrap();
    assert_eq!((r.len(), r[0].battery), (1, Battery::default()));
    assert!(parse_report("{}").is_err() && parse_report("not json").is_err());
}
#[test] fn both_role_keys_of_one_headset_get_the_same_row() { /* output and input keys of one address, connected, battery 80 main → equal BtRow { battery: Some(main 80), action: Some(Disconnect), .. } */ }
#[test] fn connect_only_for_a_remembered_paired_disconnected_row() { /* remembered + absent from snapshot + report connected:false → Connect; not in report → no key; report None → empty map */ }
#[test] fn no_badge_without_data_and_none_for_non_bluetooth_rows() { /* connected BT row with empty Battery → battery None; a USB row never appears */ }
#[test] fn requests_parse_from_the_panel_shape() {
    let r: BtRequest = serde_json::from_str(r#"{"kind":"connect","key":"k"}"#).unwrap();
    assert_eq!((r.action(), r.key().as_str()), (BtAction::Connect, "k"));
}
```

- [ ] **Step 2: Run to verify they fail.** Run `cargo test -p usher-core bluetooth`. Expected: compile errors.
- [ ] **Step 3: Implement.** Use `serde_json::Value` walking, no new derive structs for the system_profiler shape. Clamp nothing: a value outside 0..=100 is `None`.
- [ ] **Step 4: Run the full gate.** Expected: pass.
- [ ] **Step 5: Commit:** `feat(core): parse the system_profiler Bluetooth report and join it to rows`

---

### Task 3: Engine Bluetooth state and actions

**Files:**
- Create: `src-tauri/src/engine/view.rs` (moved code only, first commit), `src-tauri/src/engine/bluetooth.rs`, `src-tauri/tests/bluetooth.rs`.
- Modify:
  - `src-tauri/src/engine/{mod,command,thread,exec}.rs`;
  - `src-tauri/src/shell.rs` (the two `Shell` methods, as stubs that log at `debug`; Task 4 fills them);
  - `src-tauri/tests/common/mod.rs` (the recorder gets the new methods).

**Interfaces:**
- Consumes: Task 2's types and `bt_rows`.
- Produces:
  - `Event::Bluetooth(Option<BtReport>)`: `None` means the poll failed, so the last report is dropped.
  - `Event::BtAction(BtRequest, Option<Reply>)`.
  - `Event::BtFailed(BtAddress, u32, LinkFailure)`, where the `u32` is the attempt id and `pub enum LinkFailure { Denied, Error(String) }` lives in `engine/bluetooth.rs` and is re-exported.
  - The `Shell` trait gains `fn bt_link(&self, address: &BtAddress, action: BtAction, attempt: u32);` and `fn bt_appeared(&self);`.
  - `PanelView` gains `pub bluetooth: BTreeMap<DeviceKey, BtRow>` (JSON `bluetooth`).
  - `Refusal::NoBluetooth`.
  - `EngineHandle::bt_action(req: BtRequest, timeout: Duration) -> Result<(), Refusal>`.
  - `pub const BT_WINDOW: Duration = Duration::from_secs(10);`
  - Fake `Recorder`: `links: Vec<(BtAddress, BtAction)>` and `appeared: u32`.
- Engine state (`engine/bluetooth.rs`): `report: Option<BtReport>`, `pending: BTreeMap<BtAddress, (BtAction, Instant, u32)>`, `attempts: u32` (counts up per action), `errors: BTreeMap<BtAddress, String>`, `connected: BTreeSet<BtAddress>` (from the last scan).
  - **`view`:** `bt_rows(...)` with every key whose address is pending overlaid with `busy`, and every key whose address has an error overlaid with `error`. Such keys are added even when absent from `bt_rows`, so long as `BtAddress::of_key` matches a row key.
  - **`on_bt_action`:**
    - Checks in this order: `NotReady`, `Rebinding`, address, already pending (`Ok`), action on offer in `bt_rows`, else `NoBluetooth`.
    - Then it clears the address's error, inserts the pending window `now + BT_WINDOW`, calls `shell.bt_link`, logs `info` with the redacted address, and emits.
  - **After every scan (hook in `exec.rs` next to `self.snap = Some(snap)`):**
    - Compute the connected Bluetooth addresses.
    - A pending Connect whose address is now connected resolves. A pending Disconnect whose address is gone resolves.
    - An error clears when the address's connected state changed.
    - Any address that is new versus the last set calls `bt_appeared()`.
    - Emit only if something changed.
  - **`tick`:** each expired pending entry becomes an error. Connect gives `Couldn't connect <name>`, Disconnect gives `Couldn't disconnect <name>`. `<name>` comes from the record or the snapshot, as `name_of` does.
  - **`BtFailed`:**
    - If the address is still pending with the same attempt id, remove it and set the error: `Denied` gives the System Settings text, `Error(e)` gives `Couldn't connect <name>: <e>`.
    - Otherwise (it timed out, or a newer attempt is pending), ignore it at `debug`.

- [ ] **Step 1: Move `Clock`, `PanelView` and `view()` to `engine/view.rs`** with no behaviour change. Run `cargo test --workspace`; expect a pass. Commit: `refactor: engine view in its own module`.
- [ ] **Step 2: Write the failing tests** (`src-tauri/tests/bluetooth.rs`, using the fake world plus a BT device helper `bt(addr_n, role)` that builds key `aa-bb-cc-00-00-0n:<role>` with `Transport::Bluetooth`):

```rust
#[test] fn a_report_lands_in_the_view_and_a_failed_poll_drops_it() { /* Event::Bluetooth(Some(r)) → view.bluetooth has the row; Event::Bluetooth(None) → empty */ }
#[test] fn connect_starts_one_window_and_asks_the_shell() { /* remembered, disconnected, report paired → Ok; shell.links == [(addr, Connect)]; both role keys busy == Some(Connect) */ }
#[test] fn a_second_connect_for_the_same_address_is_a_no_op() { /* second request from the :input key → Ok, links.len() == 1 */ }
#[test] fn refusals() { /* no snapshot → NotReady; key with no address → NoBluetooth; report None → NoBluetooth; Disconnect on a disconnected row → NoBluetooth */ }
#[test] fn success_is_the_device_appearing_in_a_scan() { /* add device, DevicesChanged, tick past COALESCE → busy None, error None; no set_default call caused by Bluetooth (priority decides) */ }
#[test] fn disconnect_succeeds_when_the_device_leaves_a_scan() {}
#[test] fn the_window_times_out_with_the_row_error() { /* tick at +10 s → error "Couldn't connect Pixel Buds Pro", busy None; next_due included the deadline */ }
#[test] fn a_late_appearance_clears_the_timeout_error() {}
#[test] fn a_failed_call_ends_the_window_at_once() { /* BtFailed(Error("e")) → "Couldn't connect Pixel Buds Pro: e"; BtFailed(Denied) → "Allow usher in System Settings › Privacy & Security › Bluetooth" */ }
#[test] fn a_late_failure_does_not_end_a_newer_window() { /* connect, time out at +10 s, connect again, BtFailed(first attempt) → still busy; BtFailed(second attempt) → error */ }
#[test] fn a_dropped_report_keeps_the_pending_window() { /* pending, then Event::Bluetooth(None) → busy still Some; action None; deadline still fires */ }
#[test] fn a_new_bluetooth_device_in_a_scan_asks_for_polls_once() { /* recorder.appeared == 1 after the device appears; 1 still after an unrelated DevicesChanged */ }
#[test] fn bluetooth_never_touches_the_store_or_activity() { /* saves() and activity entries unchanged across report, action, timeout */ }
```

- [ ] **Step 3: Run to verify they fail.** Run `cargo test -p usher --test bluetooth`. Expected: compile errors.
- [ ] **Step 4: Implement.** `engine/mod.rs` gains only the variants, one field, the dispatch arms, one `next_due` entry and one `tick` call.
- [ ] **Step 5: Run the full gate.** Expected: pass. Check that `wc -l src-tauri/src/engine/mod.rs` is at 300 or fewer.
- [ ] **Step 6: Commit:** `feat: engine-owned Bluetooth report, connect window and errors`

---

### Task 4: Poller, IOBluetooth link and IPC

**Files:**
- Create: `crates/usher-coreaudio/src/bluetooth.rs`, `src-tauri/src/bluetooth.rs`.
- Modify:
  - `crates/usher-coreaudio/src/lib.rs` (`pub mod bluetooth;`);
  - `src-tauri/src/{shell,panel/mod,commands,lib}.rs`;
  - `src-tauri/Info.plist`.
- Test: inline in `src-tauri/src/bluetooth.rs` and `commands.rs`.

**Interfaces:**
- Consumes: Task 3's `Event`s, `Shell` methods and `EngineHandle::bt_action`; Task 1's ruling.
- Produces:
  - `usher_coreaudio::bluetooth::link(address: &str, action: BtAction) -> Result<(), LinkError>`:
    - `address` is the dashed form, and the call blocks.
    - `pub enum LinkError { NoDevice, Denied, Status(i32) }`. `Display` gives `device not paired`, `Bluetooth permission denied`, and `IOReturn 0x…`.
    - `Denied`: the call failed and `CBManager.authorization` is restricted (1) or denied (2). Read it with `msg_send!` through the existing `objc2` dependency, linking CoreBluetooth; no new crate.
  - `src-tauri/src/bluetooth.rs`:
    - `pub struct PollPlan` with `fn shown(&mut self, now: Instant)`, `fn hidden(&mut self)`, `fn appeared(&mut self, now: Instant)`, `fn next_due(&self) -> Option<Instant>` and `fn take_due(&mut self, now: Instant) -> bool`. `take_due` is true when a poll should run now, and it re-arms +60 s only while shown.
    - `pub fn run_with_timeout(cmd: Command, timeout: Duration) -> Result<Vec<u8>, String>` waits with a `try_wait` loop, sleeping 50 ms. At the timeout it calls `kill()` then `wait()`. A non-zero exit or the timeout is an `Err`.
    - `pub fn spawn(engine: EngineHandle) -> Poller` starts the thread. `Poller` is managed in Tauri state, and its methods `panel_shown()`, `panel_hidden()` and `appeared()` send on a channel.
    - The thread sends `Event::Bluetooth(Some(report))` or `Event::Bluetooth(None)`. It logs one `warn` per failure streak and one `info` when a streak ends.
  - `TauriShell::bt_link` spawns `link` on a named thread (`usher-bt-link`) or dispatches per the Task 1 ruling. It maps `Err(Denied)` to `LinkFailure::Denied` and other errors to `LinkFailure::Error(e.to_string())`, sent as `Event::BtFailed`.
  - `TauriShell::bt_appeared` calls `Poller::appeared`.
  - The `bt_action` IPC command is in `PANEL_COMMANDS` only and runs `spawn_blocking` around `EngineHandle::bt_action` with `REQUEST_TIMEOUT`.
  - In `panel::apply`, `Step::Show` calls `panel_shown()` and `Step::Hide` calls `panel_hidden()`.
  - `Info.plist` gains `NSBluetoothAlwaysUsageDescription` with the Global Constraints string.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn show_polls_now_then_every_60s_until_hidden() {
    let t = Instant::now(); let mut p = PollPlan::default();
    p.shown(t); assert!(p.take_due(t)); assert_eq!(p.next_due(), Some(t + Duration::from_secs(60)));
    p.hidden(); assert_eq!(p.next_due(), None);
}
#[test] fn appeared_polls_at_3_and_15_seconds_even_when_hidden() { /* take_due false at +2.9 s, true at +3 s, then next_due == t + 15 s */ }
#[test] fn run_with_timeout_kills_a_slow_child() {
    let start = Instant::now();
    let mut c = Command::new("sleep"); c.arg("5");
    assert!(run_with_timeout(c, Duration::from_millis(200)).is_err());
    assert!(start.elapsed() < Duration::from_secs(2));
}
#[test] fn run_with_timeout_returns_stdout_and_rejects_a_failed_exit() { /* `echo hi` → b"hi\n"; `false` → Err */ }
// commands.rs guard test: allowed("panel", "bt_action") && !allowed("settings", "bt_action")
```

- [ ] **Step 2: Run to verify they fail.**
- [ ] **Step 3: Implement.** In `link`:
  - `deviceWithAddressString(&NSString::from_str(address))`; a `None` result is `NoDevice`.
  - Then `openConnection()` or `closeConnection()`; a non-zero `IOReturn` is `Denied` when the authorization says so, else `Status`.
  - The whole body is one `unsafe` block with a `// SAFETY:` line: the objc2 methods are `unsafe fn`, and the device is retained for the call.
- [ ] **Step 4: Run the full gate.** Expected: pass. Read `src-tauri/Info.plist` after `pnpm build:app`, with `plutil -p target/aarch64-apple-darwin/release/bundle/macos/usher.app/Contents/Info.plist | grep Bluetooth`. It shows the usage string.
- [ ] **Step 5: Commit:** `feat: Bluetooth poller, IOBluetooth connect and the bt_action command`

---

### Task 5: Panel battery badges and Connect/Disconnect

**Files:**
- Modify:
  - `src/types.ts`, `src/api.ts`;
  - `src/panel/{text.ts,DeviceRow.tsx,RoleList.tsx,PanelView.tsx,panel.css}`;
  - `site/scripts/screens/mock.js` (the `bluetooth` field, so the screens keep rendering).
- Test: `src/panel/{text.test.ts,DeviceRow.test.tsx (new),RoleList.test.tsx}`.

**Interfaces:**
- Consumes:
  - the `View.bluetooth` JSON: `{ [key]: { battery: Battery | null, action: "connect" | "disconnect" | null, busy: same | null, error: string | null } }`;
  - `bt_action`.
- Produces:
  - `batteryText(b: Battery): { text: string; low: boolean } | null`:
    - `left`, `right` or `case` present: the buds form.
    - Else `main`: `80%`.
    - Else `null`.
    - `low` is true when any shown value ≤ 20.
  - `panelApi.btAction(req)`.
  - `RowProps` gains `bt: BtRow | null` and `onBt: (a: "connect" | "disconnect") => void`.

- [ ] **Step 1: Write the failing tests**

```ts
test("battery text", () => {
  expect(batteryText({ main: 80, left: null, right: null, case: null })).toEqual({ text: "80%", low: false });
  expect(batteryText({ main: null, left: 80, right: 75, case: 40 })).toEqual({ text: "L 80 · R 75 · case 40", low: false });
  expect(batteryText({ main: null, left: 15, right: null, case: null })).toEqual({ text: "L 15", low: true });
  expect(batteryText({ main: null, left: null, right: null, case: null })).toBeNull();
});
test("a connected Bluetooth row shows its badge, low in the warning style");
test("the menu offers Connect for a disconnected paired row and sends the row's key");
test("the menu offers Disconnect for a connected row");
test("a busy row shows Connecting… and its menu has no Connect");
test("a row error shows under the row as an alert");
test("rows with no bluetooth entry render as before");
```

- [ ] **Step 2: Run to verify they fail.** Run `pnpm test src/panel`. Expected: failures.
- [ ] **Step 3: Implement.**
  - The badge uses the existing `.badge` style. `low` adds `.badge.low` with `color: var(--warn)`.
  - Define `--warn` as `#b25000` in light and `#ffb340` in dark.
  - The status sits in the `.seen` slot. The error is a `.error` line with `role="alert"` under the row.
  - A failed `btAction` shows its refusal text the same way `run_command` failures do in `RoleList`.
- [ ] **Step 4: Run the full gate.** Expected: pass.
- [ ] **Step 5: Commit:** `feat: battery badges and Connect/Disconnect in the panel`

---

### Task 6: Docs, site, ADR 0012, QA and changeset

**Files:**
- Create: `docs/adr/0012-bluetooth.md`, `.changeset/bluetooth.md`.
- Modify:
  - `docs/adr/README.md` (index);
  - `docs/qa.md`;
  - `site/src/pages/usage.astro`;
  - `README.md`;
  - the site screenshots, regenerated from the mock with a connected AirPods row showing `L 80 · R 75 · case 40` and a disconnected row whose menu is open on `Connect`.

- [ ] **Step 1: Write the docs.**
  - **ADR 0012** covers:
    - `system_profiler` for paired state and `pmset -g accps -xml` for battery (departs from spec §7.1), the match by ids and name, and why (no permission, no `unsafe`, pure parsers);
    - IOBluetooth for Connect and Disconnect, and the `unsafe` scope widening to `bluetooth.rs`;
    - the shell-run worker (Decision 1) and Task 1's threading ruling;
    - the permission and the re-prompt after each update, accepted per spec §3;
    - undocumented keys: a change hides badges, never switching.
  - **QA rows** come next after the last row number:
    - battery badges for AirPods, Pixel Buds Pro and QC35, or no badge where macOS has no data;
    - a low battery in the warning colour;
    - Connect on a disconnected headset: `Connecting…`, then the row connects, and the priority list decides the active device;
    - Disconnect;
    - Connect with the headset off: the error after 10 s;
    - the first-use permission prompt;
    - the denied text;
    - the prompt after an update;
    - Bluetooth off in Control Center: badges and actions hide, and switching still works.
  - **Usage page:** one short section on badges and Connect/Disconnect.
  - **Changeset:** `"usher": minor`, "Added battery levels and Connect/Disconnect for Bluetooth headsets in the panel."
- [ ] **Step 2: Regenerate the screenshots** and check each by eye.
- [ ] **Step 3: Verify:** the quality gate table, including `pnpm docs:build` and `pnpm build:app`.
- [ ] **Step 4: Commit:** `docs: Bluetooth usage, ADR 0012, QA rows and changeset`
- [ ] **Step 5: Open the PR** `feat: Bluetooth battery levels and connect (M8)` with `## Summary`, `## Test plan` (the QA rows), and the attribution footer.

---

## Self-review notes

- **Spec coverage:**
  - §7.0.1 is covered by Task 1;
  - §7.1 by Task 2 (parser, matching), Task 4 (poll timing, timeout, failure streak) and Task 5 (badge);
  - §7.2 by Task 3 (events, window, success by scan, errors) and Task 4 (`unsafe`, permission string);
  - §9 ADR 0012 and §10 by Tasks 2 to 6; §11 by Task 6.
  - Not covered on purpose:
    - paired devices usher never saw (spec: the lists stay the remembered devices);
    - selecting on connect (a non-goal).
- **Risk:** Task 1 may change Task 4 (main-thread dispatch) and Task 2's fixture assertions. Both are written to absorb that, through the ruling and the fixture-driven asserts.
