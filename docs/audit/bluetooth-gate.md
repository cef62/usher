# Bluetooth entry gate — usher M8 (2026-12-16)

Owner-run results for spec v2 §7.0.1, from `scripts/bt-probe` (ad-hoc signed, `LSUIElement`), with a Bose
QC35 and Pixel Buds Pro. A first run on 2026-11-26 is void: the probed address matches no paired device.

## Results

| Question | Result |
|---|---|
| Connection state in `system_profiler` | Works: devices move between `device_connected` and `device_not_connected` |
| Battery in `system_profiler` | None for either headset while connected |
| Battery in `pmset -g accps -xml` | Both: QC35 80 %, Pixel Buds Pro 92 %, each as one `Single` part |
| UID ↔ address | Matches for both headsets, output and input |
| Connect from a background thread, no run loop | Works: `IOReturn` 0, 4216 ms and 3591 ms |
| Connect to an address that does not answer | `0xe00002d6` (`kIOReturnTimeout`) after about 15.4 s |
| Disconnect | `IOReturn` 0 at once; `isConnected` turns false a moment later |
| First use | One permission prompt |
| Permission denied | `0xe00002bc` (`kIOReturnError`) after 0 ms |
| Changed ad-hoc signature | Connect worked; the owner reported one prompt in the whole session, so no new prompt |
| No usage string | Aborts (SIGABRT, TCC crash report) |

`pmset` prints one plist per power source, concatenated, and gives no Bluetooth address. Vendor ID, product
ID and name agree with `system_profiler` for both headsets.

## Not tested

- AirPods: neither their battery parts nor their UID. `Left`, `Right` and `Case` as `Part Identifier` values
  are an assumption.
- Any Bluetooth LE Audio device.
- The permission after a real usher update (only a re-signed probe).
- Connect on the main thread: the headset was already connected, and the background path works.

## Fixtures

`crates/usher-core/tests/fixtures/`: `bt-connected.json` and `bt-idle.json` are redacted captures.
`bt-power.xml` is rebuilt from observed `pmset` values with a reduced key set, not a raw capture.

## Ruling

1. **Threading:** the background thread works. Task 4 runs `link` on `std::thread::spawn`.
2. **Battery source:** `pmset -g accps -xml`, matched by vendor ID, product ID and name (owner approved,
   2026-12-16). An ambiguous match gives no badge. `system_profiler` stays the source of paired and connected
   state. ADR 0012 records the departure from spec §7.1.
3. **Denial:** `kIOReturnError` is generic, so it does not prove a denial. After a failed call, `link` reads
   `CBManager.authorization`; restricted or denied gives `LinkError::Denied`. Not yet seen on hardware.
4. **Late failures:** a failed connect returns after the 10 s window. Each attempt carries an id, so an old
   failure cannot end a newer window.
