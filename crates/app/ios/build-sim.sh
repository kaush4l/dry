#!/usr/bin/env bash
# Builds dry for the iPhone simulator and puts it in an app bundle:
#   target/ios-sim/dry.app/   (the program, Info.plist, an ad-hoc signature)
# Safe to run again: the bundle is made afresh each time, and only under target/.
# Install and start it:  xcrun simctl install booted target/ios-sim/dry.app
#                        xcrun simctl launch booted local.dry.app
set -euo pipefail

# The workspace is three folders up from this script.
here="$(cd "$(dirname "$0")" && pwd)"
workspace="$(cd "$here/../../.." && pwd)"
target="${CARGO_TARGET_DIR:-$workspace/target}"
bundle="$target/ios-sim/dry.app"

# The oldest iOS that GPUI's iPhone part builds its code for; Info.plist says the same.
export IPHONEOS_DEPLOYMENT_TARGET=15.0

cd "$workspace"
cargo build -p dry --target aarch64-apple-ios-sim --release

# The bundle is a folder: the program and its Info.plist side by side.
# GPUI compiles its Metal shaders when the app starts (the `runtime_shaders`
# feature in the root Cargo.toml), and the pages, themes and font are inside
# the program, so nothing else goes beside it.
rm -rf "$bundle"
mkdir -p "$bundle"
cp "$target/aarch64-apple-ios-sim/release/dry" "$bundle/dry"
cp "$here/Info.plist" "$bundle/Info.plist"

# The simulator runs only signed code; "-" signs with no identity (ad hoc),
# which the simulator accepts and a real phone does not.
codesign --force --sign - --timestamp=none "$bundle"

echo "Built $bundle"
