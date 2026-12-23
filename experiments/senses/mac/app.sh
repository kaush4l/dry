#!/bin/sh
# Builds "dry senses.app" and says where it is. An app of its own, because macOS gives a permission to an
# app: started from a terminal, the program would be judged by the terminal's permissions, not its own.
#   sh app.sh && open "<the path it says>"
# Every build is a new app to macOS (it is signed by nobody), so a permission given to the last build has
# to be given again: take the old line out of the list in System Settings first.
set -e
cd "$(dirname "$0")"
target="${CARGO_TARGET_DIR:-$(cd .. && pwd)/target}"
cargo build --quiet -p senses-mac
app="$target/dry senses.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "$target/debug/senses" "$app/Contents/MacOS/senses"
cat > "$app/Contents/Info.plist" <<'P'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>dev.dry.experiment.senses</string>
<key>CFBundleName</key><string>dry senses</string>
<key>CFBundleExecutable</key><string>senses</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSMinimumSystemVersion</key><string>14.4</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSCameraUsageDescription</key><string>Takes one picture when you press Try beside "camera", then closes the camera.</string>
<key>NSMicrophoneUsageDescription</key><string>Listens for three seconds when you press Try beside "microphone", then closes it.</string>
</dict></plist>
P
codesign --force --sign - "$app" 2>/dev/null
echo "$app"
