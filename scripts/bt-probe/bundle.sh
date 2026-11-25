#!/bin/bash
# Builds target/bt-probe/BtProbe.app (ad-hoc signed). `--no-usage` omits NSBluetoothAlwaysUsageDescription.
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build --release --example bt_probe -p usher-coreaudio
app=target/bt-probe/BtProbe.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "$(cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys;print(json.load(sys.stdin)["target_directory"])')/release/examples/bt_probe" "$app/Contents/MacOS/BtProbe"
usage='<key>NSBluetoothAlwaysUsageDescription</key><string>usher connects and disconnects your Bluetooth headsets when you ask it to.</string>'
[ "${1:-}" = "--no-usage" ] && usage=''
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>BtProbe</string>
<key>CFBundleIdentifier</key><string>com.cef62.usher.btprobe</string>
<key>CFBundleName</key><string>BtProbe</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSUIElement</key><true/>
$usage
</dict></plist>
PLIST
codesign -s - --force "$app"
echo "built $app"
