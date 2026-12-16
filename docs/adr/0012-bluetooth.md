# 0012. Bluetooth battery levels, Connect and Disconnect

- Status: Accepted
- Date: 2026-12-16
- Spec: `docs/superpowers/specs/2026-11-24-usher-v2-design.md` §7
- Evidence: [bluetooth-spike](../audit/bluetooth-spike.md), [bluetooth-gate](../audit/bluetooth-gate.md)

## Context

M8 shows battery levels on Bluetooth rows and lets the owner connect or disconnect a remembered headset.
CoreAudio offers neither. The spec takes battery levels from `system_profiler`. On hardware (QC35 and Pixel
Buds Pro, 2026-12-16) it reports no battery for either headset while connected; `pmset -g accps -xml` reports both.

## Options

1. **`system_profiler` alone** (the spec). One source, but no battery level for the headsets tested.
2. **`system_profiler` for paired and connected state, `pmset` for battery levels.** Chosen. No permission, no
   `unsafe`, and both parsers are pure. `pmset` gives no Bluetooth address, so the two need a match.
3. **Private IOBluetooth battery properties.** One source, but undocumented selectors, `unsafe`, and the
   Bluetooth permission just to show a badge.

Connect and Disconnect have one public route: IOBluetooth. Its `unsafe` stays in `usher-coreaudio` (ADR 0005).

## Decision

1. **Report.** A poller thread runs both commands, each with a 5 s timeout. It polls when the panel opens, every
   60 s while it is open, and 3 s and 15 s after a scan in which a headset came or went or after an attempt failed. The spec polls only when one
   appears; without the second case, a row would offer no Connect for up to 60 s after a Disconnect.
2. **Battery match.** Vendor ID, product ID and name must all agree. Two connected devices with the same three
   values get no badge, and neither does a device with two sources for one part: no level beats a wrong one.
3. **Rows.** A row joins the report by the address in its CoreAudio UID. A device whose UID has another shape
   gets no badge and no action.
4. **Connect and Disconnect.** The engine checks the request and opens a 10 s window. The shell makes the blocking
   IOBluetooth call on a short-lived thread, which the gate showed needs no run loop. Success is the headset
   appearing in a scan, or leaving one. Connect never selects the device: the priority list decides.
5. **Attempt ids.** A connect to a headset that does not answer fails after about 15.4 s, past the window. Each
   failure names its attempt, so an old one cannot end a newer window.
6. **Denied permission.** A denial returns the generic `kIOReturnError`. After a failed call usher reads
   `CBManager.authorization`; restricted or denied shows the System Settings text.

## Consequences

- macOS asks for the Bluetooth permission at the first Connect or Disconnect, not at launch. usher is ad-hoc signed, so
  macOS may ask again after an update. A re-signed probe did not trigger it; a real update is untested.
- Without `NSBluetoothAlwaysUsageDescription` in `Info.plist`, macOS aborts the app at the first call.
- Both command outputs are undocumented. If they change, badges and actions disappear; switching is unaffected.
- AirPods (`Left`, `Right` and `Case` parts) and Bluetooth LE Audio devices are untested.
- Paired devices usher has never seen as audio devices stay out of the lists.
