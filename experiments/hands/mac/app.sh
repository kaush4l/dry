#!/bin/sh
# Builds "dry hands.app" and says where it is. An app of its own, because macOS gives a permission to an
# app: started from a terminal, the program would be judged by the terminal's permissions, not its own.
#   sh app.sh && open "<the path it says>"
# Every build is a new app to macOS (it is signed by nobody), so a permission given to the last build has
# to be given again: take the old line out of the list in System Settings first.
set -e
cd "$(dirname "$0")"
target="${CARGO_TARGET_DIR:-$(cd .. && pwd)/target}"
cargo build --quiet -p hands-mac
app="$target/dry hands.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "$target/debug/hands" "$app/Contents/MacOS/hands"
cat > "$app/Contents/Info.plist" <<'P'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>dev.dry.experiment.hands</string>
<key>CFBundleName</key><string>dry hands</string>
<key>CFBundleExecutable</key><string>hands</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSMinimumSystemVersion</key><string>14.4</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
P
codesign --force --sign - "$app" 2>/dev/null
echo "$app"
