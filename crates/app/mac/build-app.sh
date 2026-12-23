#!/usr/bin/env bash
# Builds dry as a Mac app, which macOS needs before it shows its notices:
#   target/mac/dry.app/Contents/   (MacOS/dry, Info.plist, an ad-hoc signature)
# Safe to run again: the bundle is made afresh each time, and only under target/.
#
# Two ways to start it:
#   target/mac/dry.app/Contents/MacOS/dry   keeps its state in ./state, as `cargo run` does
#   open target/mac/dry.app                 keeps it in ~/Library/Application Support/dry/state
set -euo pipefail

# The workspace is three folders up from this script.
here="$(cd "$(dirname "$0")" && pwd)"
workspace="$(cd "$here/../../.." && pwd)"
target="${CARGO_TARGET_DIR:-$workspace/target}"
bundle="$target/mac/dry.app"

cd "$workspace"
cargo build -p dry --release

rm -rf "$bundle"
mkdir -p "$bundle/Contents/MacOS"
cp "$target/release/dry" "$bundle/Contents/MacOS/dry"
cp "$here/Info.plist" "$bundle/Contents/Info.plist"

# "-" signs with no identity (ad hoc): enough for this Mac, not for others.
codesign --force --sign - --timestamp=none "$bundle"

echo "Built $bundle"
