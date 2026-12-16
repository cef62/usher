# Manual QA checklist

Run these on a real Mac with the checks below. Start usher with `USHER_LOG=debug`. Watch
`~/Library/Logs/com.cef62.usher/usher.log`.

| # | Action | Expected result |
|---|--------|-----------------|
| 1 | **AirPods connect.** Rank the built-in mic above AirPods, then put the AirPods in. | The input goes back to the built-in mic within about 1 s. The log shows `set input default … ok`. |
| 2 | **AirPods output ranked first.** Connect the AirPods. | The output moves to the AirPods. System alert sounds play on the AirPods too. |
| 3 | **USB interface on two ports.** Plug it into port A and rank it first. Quit, move it to port B, relaunch. | It keeps its rank (`alias merged` in the log). No duplicate row appears in `state.json`. |
| 4 | **Display reconnect.** Unplug and replug an HDMI/DP display that has audio. | Its rank is kept. The default returns to the top-ranked device. |
| 5 | **coreaudiod restart.** Run `sudo killall coreaudiod`. | The log shows `coreaudiod restarted; rebinding`, then `rebound after 1 attempt(s)`. Connecting a device afterwards still switches. |
| 6 | **Loop guard.** Rank the speakers first and play audio to the AirPods. Re-pick the AirPods in Control Center 3 times within 10 s. | Auto-switch turns off and the icon gets its slash. On the first trip the notification permission is asked. The notification `usher paused auto-switch: AirPods kept taking output` appears. |
| 7 | **Toggle back on.** Use the tray Auto-switch item. | The icon is restored, the check mark is set, and the top-ranked device is applied. |
| 8 | **Corrupt file.** Quit, write `{oops` into `state.json`, relaunch. | `state.json.corrupt` exists. A fresh `state.json` is seeded. Audio is not switched. |
| 9 | **Newer schema.** Quit, set `"schema_version": 2`, relaunch. | The log has an error line. The file is byte-identical after a toggle and a quit. |
| 10 | **Quit flush.** Toggle Auto-switch and quit within 0.5 s. | After relaunch the toggle has persisted. |
| 11 | **Quit leaves no temp file.** Quit usher. | `~/Library/Application Support/com.cef62.usher/state.json.tmp` does not exist. |
| 12 | **Multi-display placement.** Left-click the icon on the built-in display, then on an external display with another scale. | The panel opens under the icon on that display, inside its edges. |
| 13 | **Dismiss paths.** Click outside the panel; reopen; press Escape; reopen; click the icon. | Each closes it. The icon click does not reopen it. Focus returns to the app that was frontmost. |
| 14 | **Keyboard only.** Tab, Down, Alt+Down, Return. | Focus order is switch, Output row, its `…`, Input row, its `…`, Settings…, Quit. Alt+Down moves the row and keeps focus on it. Return promotes. |
| 15 | **Drag reorder.** Drag the third Output row to the top. | The order changes at once and persists after a relaunch. The output switches to that device. |
| 16 | **Forget.** Forget a disconnected device from its `…` menu. | A confirmation appears first. After Forget the row is gone from both lists and the log shows `forgot <name> (<key>)`. |
| 17 | **Paused line.** Trip the loop guard (QA 6). | The panel shows `usher paused auto-switch: …` until the switch is turned back on. No error line remains. |
| 18 | **Read-only banner.** Newer schema (QA 9), then open the panel. | The panel shows `Changes are not saved: state.json is from a newer usher or could not be read.` |
| 19 | **VoiceOver.** VoiceOver on: move through the Output list. | Each row reads like `AirPods, 3 of 4, disconnected, last seen 2 d`. A move announces `Moved … to position …`. |
| 20 | **Full-screen app.** Open the panel while a full-screen app is frontmost. | Known limit (ADR 0007): the panel may not appear over the full-screen Space. Record the result. |
| 21 | **Debug logging.** Settings: Debug logging on, then off. | The log shows `debug logging on`, `log level DEBUG`, then `debug logging off`, `log level INFO`, with no restart. The panel badge follows. |
| 22 | **Open at login.** Settings: Open at login on (installed app), log out and in. | usher starts and its icon appears. System Settings › Login Items lists it. |
| 23 | **Row menu click.** With the real mouse, click `…` on a row, then click a menu item. | The menu stays open on mouse down and the click runs the item. The window grows to fit the menu, and nothing is clipped at the bottom. |
| 24 | **Row menu dismiss.** Click `…` on a row, then click elsewhere in the panel. | The menu closes. The panel stays open. |
| 25 | **Dev-build login item.** Run a `pnpm tauri dev` build and try Settings › Open at login. | The change is refused with a message. The installed app's login item is not touched. |
| 26 | **CSP.** Release build: open the panel and Settings. | The panel and Settings show no Content-Security-Policy violation (Safari Web Inspector → Console, or usher.log forwarded console). |
| 27 | **Check now.** Release build: Settings › Check now, with the network on, then with it off. | On: `usher <version> is up to date.` (or the pending version). Off: `Could not check for updates: <e>` (the error text in place of `<e>`), and no crash. The log has an `update check` line either way. |
| 28 | **Daily check off.** Settings: Check for updates daily off, quit, relaunch. Read `state.json` only through the app. | The box is still off after the relaunch. No `update check` line appears 30 s after launch. |
| 29 | **Install from What's new.** After 0.1.1 ships, run 0.1.0 and open What's new from the panel footer. Click Install and restart. | usher relaunches as 0.1.1. The panel order is kept. The menu bar shows exactly one usher. |
| 30 | **Pending update surfaces.** With an update pending, open the panel, the right-click menu and Settings. | The panel footer shows `Update to usher <version>…`. The tray menu has the update item. Settings shows the pending version. Each opens What's new. |
| 31 | **What's new Escape.** Open What's new with the panel or Settings also open. Press Escape. | Only the What's new window closes. |
| 32 | **Gatekeeper.** Download the release dmg in a browser, install it, open usher. | macOS blocks the first launch. **Open Anyway** or `xattr -cr /Applications/usher.app` lets it start. Later launches and updates need neither. |
| 33 | **Window glass.** Open Settings and What's new, in light and dark mode, over a busy wallpaper. Drag each by its top strip. Press Tab once in What's new. | Both windows show the panel's translucent Liquid Glass, with round corners and no square edges. The title and traffic lights sit on the glass, not over a control. Each window drags. What's new opens with no focus ring; Tab then shows one. |
| 34 | **Moved USB device at launch.** Rank a serial-less USB interface first. Quit usher, move the interface to another port, launch usher. Read the log with Debug logging on. | Output stays on the interface: no `set output default to` line naming another device. The log shows `reconcile deferred to the USB recheck` once. |
| 35 | **Connect notice.** Notify on (default). Connect AirPods that rank above the current output. | One macOS notification titled `usher`: `Output: … → AirPods` (and `Input: …` when AirPods rank for input). The Activity window shows the same line with `AirPods connected`. |
| 36 | **Unplug notice.** Unplug the top-ranked connected output (or switch its Bluetooth off), then plug it back in more than 10 s apart. | Each change gives one notice, `Output: … → …`. The Activity window shows `… disconnected`, then `… connected`. |
| 37 | **Flapping device.** Connect and drop a Bluetooth headset several times within 10 s. | At most one notice per role in 10 s. The Activity window lists every change. The loop guard still trips as in v1, with its own pause notification. |
| 38 | **Notices off.** Settings: Notify when usher switches off, then repeat row 35. Quit and relaunch. | No notification, yet the Activity window still gets the line. The setting is still off after the relaunch. The log has `switch notices off`. |
| 39 | **History.** Move a connected device to the top in the panel, then turn Auto-switch off and on. Open Activity… from the panel footer. | Newest line on top, each with a time. A reorder reads `… changed in usher` with no notification. `Auto-switch on` is listed. Nothing is listed from before this launch. |
| 40 | **Copy diagnostics.** With AirPods and a USB interface connected, open Activity…, open Diagnostics, click Copy diagnostics, paste into a text editor. | The text has no owner name, no full Bluetooth address (only `xx-xx-xx-xx-` and the last two bytes), no USB serial, and `~` in place of the home folder. The status reads `Copied.` |
| 41 | **Footer at 360 pt.** Turn Debug logging on and have an update pending. Open the panel. | The footer shows Debug, `Update to usher <version>…`, `Activity…`, `Settings…` and `Quit` in one row, or in a clean wrap, with nothing clipped. |
| 42 | **Activity window.** Open it from the panel footer, the right-click menu (`Activity…`) and Settings › Troubleshooting (`Open Activity…`). | Each opens the same single window. New lines appear while it is open. It drags and resizes, and shows Liquid Glass in light and dark mode. |
| 43 | **Quiet period.** Log in (or relaunch usher) with a slow Thunderbolt display or Bluetooth headset connecting. | No notification in the first 10 seconds. The Activity window has the entry. A change after 10 seconds notifies as usual. |
| 44 | **Volume keys.** Press the volume keys with the panel open. | The output slider follows. |
| 45 | **Drag the slider.** Drag the output slider. | The volume in Control Center follows, and the final value sticks. Focus the slider and press the arrow keys: the volume moves one step per press. |
| 46 | **Mute.** Mute and unmute the output and the input from the panel. | Control Center agrees. |
| 47 | **Mic dot.** Mute the input. | The menu-bar dot appears, and the tooltip reads `usher: microphone muted`. Unmuting it in Audio MIDI Setup or from the panel removes it. |
| 48 | **No volume control.** Use a device with no volume control (HDMI display or a fixed-volume DAC). | A disabled slider with `No volume control`. |
| 49 | **Device change and restart.** Unplug the active headset while dragging, then run `sudo killall coreaudiod` and press the volume keys. | The new device's volume is untouched; after the restart the slider still follows the keys. |
| 50 | **Esc closes Settings and Activity.** Open Settings, press Escape. Open Activity, press Escape. With the panel also open, repeat. | Each press closes only that window. The panel stays open. |
| 51 | **Battery badges.** Connect AirPods, Pixel Buds Pro and a QC35 in turn. Wait 15 s, then open the panel. | Each connected row shows its level (`80%`, or `L 80 · R 75 · case 40` for buds that report parts), on the output and the input row. A headset with no data shows no badge. |
| 52 | **Low battery.** Open the panel with a headset at 20 % or less. | The badge uses the warning colour, in light and dark mode. |
| 53 | **Connect.** Disconnect a remembered headset and keep it on and nearby. Choose Connect in its `…` menu. | The row shows `Connecting…`, then connects. The priority list decides whether it becomes active. |
| 54 | **Disconnect.** Choose Disconnect in the `…` menu of a connected headset. About 5 s later open the menu again. | The row shows `Disconnecting…`, then disconnects. The menu offers Connect. |
| 55 | **Headset off.** Switch a remembered headset off, then choose Connect. Try again as soon as the error shows. | After 10 s the row shows `Couldn't connect <name>`. The second try keeps its full 10 s. Switching the headset on clears the error once it connects. |
| 56 | **First permission prompt.** On a Mac where usher never had the Bluetooth permission, choose Connect. | macOS asks once, with usher's reason. There is no prompt before the first Connect or Disconnect. |
| 57 | **Permission denied.** Turn usher off in System Settings › Privacy & Security › Bluetooth, then choose Connect. | The row shows `Allow usher in System Settings › Privacy & Security › Bluetooth`. Badges and switching still work. |
| 58 | **Permission after an update.** Allow Bluetooth, install a newer usher, then choose Connect. | Connect works. Note whether macOS asks again. |
| 59 | **Bluetooth off.** Turn Bluetooth off in Control Center with the panel open, then switch between two other devices. | Badges disappear. Connect may stay for paired headsets, and fails with a row error. Switching still works. |
