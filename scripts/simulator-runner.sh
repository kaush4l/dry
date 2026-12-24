#!/usr/bin/env bash
# Runs a test built for the iPhone simulator in the simulator that is on:
# cargo hands it the test's program and its words (.cargo/config.toml).
#
# The program is copied to the temporary folder and started there. Started
# where cargo built it, in a checkout under Downloads, Documents or the
# Desktop, macOS asks the person whether the simulator may read that folder,
# and the test waits for the answer. For the same reason a test run here
# may read no file of the checkout: only what is compiled into it.
#
#   xcrun simctl boot "iPhone 17"
#   cargo test-phone
#
# It turns none on: scripts/check-targets.sh does, and off again after.
# With several on, DRY_SIMULATOR names the one to use.
set -euo pipefail

simulator="${DRY_SIMULATOR:-booted}"
if [ "$simulator" = booted ] && ! xcrun simctl list devices booted | grep -q '(Booted)'; then
  echo "No simulator is on. Turn one on first, such as: xcrun simctl boot \"iPhone 17\"" >&2
  exit 1
fi

folder="$(mktemp -d "${TMPDIR:-/tmp}/dry-simulator.XXXXXX")"
trap 'rm -rf "$folder"' EXIT
program="$folder/$(basename "$1")"
cp "$1" "$program"
shift
cd "$folder"
xcrun simctl spawn "$simulator" "$program" "$@"
