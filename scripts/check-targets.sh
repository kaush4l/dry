#!/usr/bin/env bash
# Every target this Mac can say something about, one after the other, and a
# table at the end: does it compile, and do its tests pass where they can run.
#
#   scripts/check-targets.sh                     all of them (from nothing: half an hour or more)
#   scripts/check-targets.sh linux-x64 windows   only these
#
# | target      | compiled by          | tests run in                                |
# |-------------|----------------------|---------------------------------------------|
# | mac-arm64   | this Mac             | this Mac: all of them                       |
# | mac-x64     | this Mac             | Rosetta: what a Mac is expected to do       |
# | iphone      | Xcode's SDK          | nowhere: that needs a phone and a signature |
# | simulator   | Xcode's SDK          | the iPhone simulator                        |
# | browser     | this Mac             | headless Chrome                             |
# | wasi        | this Mac             | wasmtime: the core only                     |
# | linux-x64, linux-arm64, windows | zig for the C parts | nowhere here: check.yml does |
# | android     | this Mac             | nowhere: GPUI has no part for it            |
#
# What each is expected to do is a table too: crates/app/src/targets.rs.
#
# `cargo` is the one of the PATH (RUSTUP_TOOLCHAIN picks another). What a
# target said is kept in target/check-targets/. A target only compiled here
# has its build folder removed again (CHECK_KEEP=1 keeps it): each is about
# a gigabyte.
#
# | exit code | what it means                                                     |
# |-----------|-------------------------------------------------------------------|
# | 0         | each target asked for was tried as far as a Mac can, and all of it passed |
# | 1         | something failed; tests of which none ran count as failed         |
# | 3         | nothing failed, but a target or its tests were not tried (not installed, no simulator): the last line names them |
#
# crates/app/tests/check_targets.rs holds the script to this.
set -uo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root" || exit 2
logs="$root/target/check-targets"
mkdir -p "$logs"
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
# The oldest iOS that GPUI's iPhone part builds its code for (crates/app/ios).
export IPHONEOS_DEPLOYMENT_TARGET=15.0

# Our crates without the window: they compile where GPUI does not.
libraries=(-p dry-core -p dry-instance -p engine -p chat -p dry-client -p dry-agent -p dry-server)
# (A phone is never a server, so that crate is not part of its app.)
phones=(-p dry-core -p dry-instance -p engine -p chat -p dry-client -p dry-agent)
rows=()
failed=0
untried=()
started_simulator=""

# Said in a cell: why this target has no compiler here, when it has none.
missing() {
  local folder
  folder="$(rustc --print target-libdir --target "$1" 2>/dev/null)"
  [ -d "$folder" ] || { echo "not tried (rustup target add $1)"; return; }
  case "$1" in
    *linux-gnu | *windows-gnu) command -v zig > /dev/null || echo "not tried (zig is not installed)" ;;
  esac
}

# Runs a command, keeps what it says as $1.log, and says how it went.
tried() {
  local name="$1" log="$logs/$1.log"
  shift
  if "$@" > "$log" 2>&1; then
    echo "yes"
  else
    echo "NO ($(grep -m1 -E '^error' "$log" | cut -c1-70), see target/check-targets/$name.log)"
  fi
}

# The same for tests: how many passed. None at all is a failure: a filter
# that matches nothing any more would else read as a target that is fine.
tested() {
  local name="$1" said passed
  said="$(tried "$@")"
  case "$said" in
    yes)
      passed="$(awk '/^test result: ok/ { sum += $4 } END { print sum + 0 }' "$logs/$name.log")"
      if [ "$passed" -gt 0 ]; then echo "$passed passed"; else echo "NO (no test ran, see target/check-targets/$name.log)"; fi
      ;;
    *) echo "$said" ;;
  esac
}

# One line of the table: the target, our crates, the app, the tests.
row() {
  rows+=("$1|$2|$3|$4")
  case "$2$3$4" in *NO\ \(*) failed=1 ;; esac
  case "$2$3$4" in *not\ tried*) untried+=("$1") ;; esac
  printf '%-12s crates: %s · app: %s · tests: %s\n' "$1" "$2" "$3" "$4"
}

# The C parts (ring, SQLite, FreeType) and the Windows manifest, by zig.
# (Fontconfig is found when the app starts, not when it is linked: this Mac
# has no Linux library to link to. check.yml links it as a package's build would.)
use_zig() {
  local spelled="${1//-/_}"
  export ZIG_TARGET="$2" RUST_FONTCONFIG_DLOPEN=1
  export "CC_$spelled=$root/scripts/zig-cc.sh" "CXX_$spelled=$root/scripts/zig-cc.sh" "AR_$spelled=$root/scripts/zig-ar.sh" "RC_$spelled=$root/scripts/zig-rc.sh"
}

# A target that is compiled here and run nowhere here.
compiled_only() {
  local name="$1" target="$2" why_no_tests="$3" absent
  absent="$(missing "$target")"
  if [ -n "$absent" ]; then row "$name" "$absent" "-" "-"; return; fi
  row "$name" "$(tried "$name-crates" cargo check "${libraries[@]}" --target "$target")" "$(tried "$name-app" cargo check -p dry --target "$target")" "$why_no_tests"
  forget "$target"
}

forget() {
  # (Not `cargo clean --target`: with no package named it empties all of target/.)
  [ -n "${CHECK_KEEP:-}" ] || rm -rf "$root/target/${1:?}"
}

mac_arm64() {
  row mac-arm64 "$(tried mac-arm64-crates cargo check "${libraries[@]}")" "$(tried mac-arm64-app cargo check -p dry)" "$(tested mac-arm64 cargo test --workspace)"
}

mac_x64() {
  local target=x86_64-apple-darwin absent
  absent="$(missing "$target")"
  if [ -n "$absent" ]; then row mac-x64 "$absent" "-" "-"; return; fi
  if ! arch -x86_64 /usr/bin/true 2> /dev/null; then compiled_only mac-x64 "$target" "not tried (Rosetta is not installed)"; return; fi
  row mac-x64 "$(tried mac-x64-crates cargo check "${libraries[@]}" --target "$target")" "$(tried mac-x64-app cargo check -p dry --target "$target")" "$(tested mac-x64 cargo test -p dry --bin dry --target "$target" targets)"
  forget "$target"
}

# The simulator to test in: one that is on, or the first iPhone, turned on
# now and off again at the end. One that was on is left as it was.
find_simulator() {
  local on first
  on="$(xcrun simctl list devices booted | grep -m1 iPhone | grep -oE '[0-9A-F-]{36}')"
  if [ -n "$on" ]; then export DRY_SIMULATOR="$on"; return 0; fi
  first="$(xcrun simctl list devices available | grep iPhone | tail -1 | grep -oE '[0-9A-F-]{36}')"
  [ -n "$first" ] || return 1
  # (Named before it is turned on: one that comes up too late, or a script
  # ended while it waits, must leave none on.)
  started_simulator="$first"
  xcrun simctl bootstatus "$first" -b > "$logs/simulator-start.log" 2>&1 || return 1
  export DRY_SIMULATOR="$first"
}

simulator_off() {
  [ -z "$started_simulator" ] || xcrun simctl shutdown "$started_simulator" 2>> "$logs/simulator-start.log"
  started_simulator=""
}
trap simulator_off EXIT

simulator() {
  local target=aarch64-apple-ios-sim absent tests
  absent="$(missing "$target")"
  if [ -n "$absent" ]; then row simulator "$absent" "-" "-"; return; fi
  if find_simulator; then
    # (Only crates whose tests read no file of this checkout: simulator-runner.sh says why.)
    tests="core and engine: $(tested simulator-crates cargo test -p dry-core -p engine --lib --target "$target"), the app: $(tested simulator cargo test-phone)"
  else
    tests="not tried (no iPhone simulator could be started)"
  fi
  simulator_off
  row simulator "$(tried simulator-check cargo check "${phones[@]}" --target "$target")" "$(tried simulator-app cargo check -p dry --target "$target")" "$tests"
}

browser() {
  local target=wasm32-unknown-unknown absent
  absent="$(missing "$target")"
  if [ -n "$absent" ]; then row browser "$absent" "-" "-"; return; fi
  row browser "$(tried browser-crates cargo check -p dry-core -p dry-instance -p engine -p chat --target "$target")" "$(tried browser-app cargo check-web)" "$(tested browser cargo test-browser)"
}

wasi() {
  local absent
  absent="$(missing wasm32-wasip1)"
  if [ -n "$absent" ]; then row wasi "$absent" "-" "-"; return; fi
  row wasi "the core: $(tried wasi-core cargo check -p dry-core --target wasm32-wasip1)" "-" "$(tested wasi cargo test-wasm)"
}

android() {
  local target=aarch64-linux-android absent
  absent="$(missing "$target")"
  if [ -n "$absent" ]; then row android "$absent" "-" "-"; return; fi
  row android "the core: $(tried android-crates cargo check -p dry-core -p dry-instance --target "$target")" "no: GPUI has no part for it" "nowhere"
  forget "$target"
}

iphone() {
  local target=aarch64-apple-ios absent
  absent="$(missing "$target")"
  if [ -n "$absent" ]; then row iphone "$absent" "-" "-"; return; fi
  row iphone "$(tried iphone-crates cargo check "${phones[@]}" --target "$target")" "$(tried iphone-app cargo check -p dry --target "$target")" "need a phone"
  forget "$target"
}

one() {
  case "$1" in
    mac-arm64) mac_arm64 ;;
    mac-x64) mac_x64 ;;
    iphone) iphone ;;
    simulator) simulator ;;
    browser) browser ;;
    wasi) wasi ;;
    linux-x64) use_zig x86_64-unknown-linux-gnu x86_64-linux-gnu; compiled_only linux-x64 x86_64-unknown-linux-gnu "need a Linux (check.yml)" ;;
    linux-arm64) use_zig aarch64-unknown-linux-gnu aarch64-linux-gnu; compiled_only linux-arm64 aarch64-unknown-linux-gnu "need a Linux (check.yml)" ;;
    windows) use_zig x86_64-pc-windows-gnu x86_64-windows-gnu; compiled_only windows x86_64-pc-windows-gnu "need a Windows (check.yml)" ;;
    android) android ;;
    *) echo "$1 is not a target of this script; the first lines of scripts/check-targets.sh name them." >&2; exit 2 ;;
  esac
}

wanted=("$@")
[ $# -gt 0 ] || wanted=(mac-arm64 mac-x64 browser wasi simulator iphone linux-x64 linux-arm64 windows android)
for name in "${wanted[@]}"; do
  one "$name"
done

echo
{
  echo "target|our crates compile|the app compiles|its tests"
  echo "------|------------------|----------------|---------"
  printf '%s\n' "${rows[@]}"
} | column -t -s '|'
[ "$failed" = 0 ] || exit 1
if [ "${#untried[@]}" -gt 0 ]; then
  echo "Not everything was tried: ${untried[*]}." >&2
  exit 3
fi
