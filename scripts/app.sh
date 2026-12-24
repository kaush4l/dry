#!/usr/bin/env bash
# Make the Mac app as one folder a person can drag to Applications:
#
#   target/app/dry.app/Contents/MacOS/dry             the program, built for release
#                              /Resources/unkernel/   the Linux machine's files (kernel, glue, disk image)
#                              /Info.plist            what macOS reads about it
#   target/app/dry.dmg                                the download: a disk image holding the app
#   target/app/dry.zip                                the same app zipped, for where a disk image will not do
#
# The Linux machine's files are packed with the app (the owner's decision,
# 2026-12-17): a session in the embedded mode then starts with no network
# and nothing to fetch. They are the ones `scripts/kernel-web.sh` gathers,
# which is exactly what a page loads, so a browser and a Mac run the same.
# The program finds them in `Contents/Resources/unkernel` (`kernel_host/files.rs`).
#
#   scripts/app.sh              build for release, then pack
#   scripts/app.sh --no-build   pack the program already in target/release
#
# The app is not signed: on another Mac, macOS asks before it opens it.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

if [ "${1:-}" != "--no-build" ]; then
  cargo build --release -p dry
fi
program="$root/target/release/dry"
[ -x "$program" ] || { echo "no program at $program: build it first (cargo build --release -p dry)" >&2; exit 1; }

"$root/scripts/kernel-web.sh" > /dev/null
kernel="$root/unkernel-web"
[ -f "$kernel/tools.js" ] || { echo "the Linux machine's files were not gathered into $kernel" >&2; exit 1; }

# (The workspace's version: the first `version = "…"` line of the root Cargo.toml.)
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"

app="$root/target/app/dry.app"
# A fresh folder each time, so a file dropped from the kernel's set is not kept.
if [ -d "$root/target/app" ]; then
  find "$root/target/app" -mindepth 1 -delete
fi
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$program" "$app/Contents/MacOS/dry"
cp -R "$kernel" "$app/Contents/Resources/unkernel"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>dry</string>
  <key>CFBundleDisplayName</key><string>dry</string>
  <key>CFBundleIdentifier</key><string>app.dry.mac</string>
  <key>CFBundleExecutable</key><string>dry</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>CFBundleVersion</key><string>${version}</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSLocalNetworkUsageDescription</key><string>dry can be a server on your home network, for a device you pair with it.</string>
  <key>NSMicrophoneUsageDescription</key><string>To hear you while you dictate, or while you have it always listen. Nothing of the sound is kept or leaves this Mac.</string>
  <key>NSSpeechRecognitionUsageDescription</key><string>To turn what you say into words, on this Mac alone. The chat's model, which may run on another computer, is given the words you dictate, to mend them before you send them (Settings turn this off), and what you say after the wake word.</string>
</dict>
</plist>
PLIST

# (`ditto -c -k --keepParent`: a zip that keeps the app as one folder and
# its program runnable, as Finder's own "Compress" does.)
ditto -c -k --keepParent "$app" "$root/target/app/dry.zip"
# The download is a disk image, as Mac apps usually come: packed with LZMA
# (`ULMO`, read by macOS 10.15 and later) it is about a fifth smaller than
# the zip, which leaves room under the 20 MiB the app may weigh.
hdiutil create -quiet -volname dry -srcfolder "$app" -format ULMO -o "$root/target/app/dry.dmg"

# (`wc -c`: a file's size in bytes with any `stat` there is; this Mac's is
# not always Apple's.)
size() { wc -c < "$1" | tr -d ' '; }
folder_size() { find "$1" -type f -exec cat {} + | wc -c | tr -d ' '; }
mib() { awk -v n="$1" 'BEGIN { printf "%.2f MiB", n / 1048576 }'; }
image="$(size "$root/target/app/dry.dmg")"
echo "dry.app: $(mib "$(folder_size "$app")") on disk (program $(mib "$(size "$app/Contents/MacOS/dry")"), Linux machine's files $(mib "$(folder_size "$app/Contents/Resources/unkernel")"))"
echo "dry.dmg: $(mib "$image"), the download"
echo "dry.zip: $(mib "$(size "$root/target/app/dry.zip")")"
limit=$((20 * 1048576))
if [ "$image" -le "$limit" ]; then
  echo "PASS: the download is under 20 MiB by $(mib $((limit - image)))"
else
  echo "FAIL: the download is over 20 MiB by $(mib $((image - limit)))"
  exit 1
fi
