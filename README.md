# usher

usher is a macOS menu-bar app. It keeps the default output and input audio devices on your preferred device: the highest-ranked device in a priority list that is currently connected.

Docs: <https://cef62.github.io/usher>

## Install

1. Download `usher_<version>_aarch64.dmg` from the [latest release](https://github.com/cef62/usher/releases/latest).
2. Open the dmg and drag usher to Applications.
3. Open usher from Applications. usher is not signed with an Apple Developer ID, so macOS blocks the first launch. Either go to System Settings › Privacy & Security and click **Open Anyway** next to usher, or run `xattr -cr /Applications/usher.app` and open usher again. Later versions install from inside usher and need neither step.

usher needs an Apple silicon Mac.

## Updates

usher checks for a new version 30 seconds after launch and then daily. Turn this off in Settings (Check for updates daily). Settings also has Check now, and the right-click menu has Check for Updates…. A pending update shows as a button in the panel footer, an item in the right-click menu and a line in Settings. Each opens What's new, which shows the release notes. usher installs an update only when you click Install and restart, and relaunches itself. Updates are signed; usher refuses any other.

## Build from source

```bash
pnpm install
pnpm build
pnpm tauri dev
```

Build the app bundle (unsigned, local use) with `pnpm build:app`; it lands at `target/aarch64-apple-darwin/release/bundle/macos/usher.app`.

Logs: `~/Library/Logs/com.cef62.usher/usher.log`; `USHER_LOG=debug` adds detail.

## Using usher

Left-click the menu-bar icon to open the panel. It lists output and input devices in priority order. Drag a row, or focus it and press Alt+Up or Alt+Down, to reorder. Return promotes a row to the top. The `…` menu on each row moves it, stops it being used, or forgets a disconnected device. Right-click the icon for Auto-switch, Activity…, Settings…, Check for Updates… and Quit usher. Settings has Open at login, Notify when usher switches, Debug logging, Open Activity… and Show log in Finder. If usher has to correct the output (or the input) 3 times in 10 seconds, it turns Auto-switch off and the panel says `usher paused auto-switch: <device> kept taking <role>`; turn Auto-switch back on to resume. When usher switches a device by itself, macOS shows a notification (at most one per role every 10 s, and none in the first 10 s after launch or after the audio system restarts; never for a change you make in usher; turn it off with Notify when usher switches). Activity… opens a window with this session's last 200 entries and why, and a diagnostics report: Copy diagnostics puts it on the clipboard for a GitHub issue, without your name (any word of your account's names in a device name), full Bluetooth addresses or USB serials. A connected Bluetooth headset shows its battery level when macOS reports one, in a warning colour at 20% or less. The `…` menu of a remembered Bluetooth headset has Connect or Disconnect; macOS asks for the Bluetooth permission the first time. Connecting a headset does not make it active: your priority list decides. Under the Auto-switch header, the panel shows a volume slider and a Mute button for the active output and for the active input. They follow the volume keys, Control Center and System Settings. A device with no volume control (an HDMI display, a fixed-volume DAC) shows a disabled slider and `No volume control`. Changing the volume or mute never changes which device is active. While the active input is muted, the menu-bar icon has a dot and its tooltip reads `usher: microphone muted`. A device you forget is removed from both lists.
