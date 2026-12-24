#!/usr/bin/env bash
# The size guard: how much does a person fetch to get the app? It measures
# what is already built and builds nothing, unless asked (--build).
#
#   target/release/dry, dry-agent   each as built, and packed as a download (zip -9)
#   dist/ without dist/unkernel/    the browser's first load: the page, its
#                                   loader and the app's .wasm, each packed
#                                   the way a web server sends it (gzip -9)
#   dist/unkernel/                  what the first command in a kernel can
#                                   make the browser fetch, at most: every
#                                   file there but Bun's disk, each packed
#                                   with gzip -9
#   dist/unkernel/…/instance-bun.*  Bun's disk, which is fetched only when a
#                                   command first uses Bun (unkernel/bun.mjs)
#
# Each must pack to 20 MiB or less, and Bun's disk to 60. One line each, with
# PASS or FAIL; any FAIL, or anything not built, ends with exit code 1.
#
#   scripts/size.sh                     the programs and the browser build
#   scripts/size.sh native              only the programs
#   scripts/size.sh web                 only the browser build
#   scripts/size.sh --build             build first (release), then measure
#   scripts/size.sh --native DIR        the programs are in DIR, not target/release
#   scripts/size.sh --dist DIR          the browser build is in DIR, not dist
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
# The most a packed download may be, in bytes: 20 MiB.
most=$((20 * 1024 * 1024))
# And Bun's disk: the program alone packs to about 50.
most_bun=$((60 * 1024 * 1024))
native="$root/target/release"
dist="$root/dist"
build=no
parts=""

while [ $# -gt 0 ]; do
  case "$1" in
    --build) build=yes ;;
    --native) native="${2:?--native needs a folder}"; shift ;;
    --dist) dist="${2:?--dist needs a folder}"; shift ;;
    native | web) parts="$parts $1" ;;
    *)
      echo "size: not understood: $1 (see the top of scripts/size.sh)" >&2
      exit 2
      ;;
  esac
  shift
done
[ -n "$parts" ] || parts="native web"

if [ "$build" = yes ]; then
  case "$parts" in *native*) (cd "$root" && cargo build --release -p dry -p dry-agent) ;; esac
  case "$parts" in *web*) (cd "$root" && trunk build --release --dist "$dist") ;; esac
fi

# A number of bytes as MiB, two places.
mib() { awk -v bytes="$1" 'BEGIN { printf "%.2f", bytes / 1048576 }'; }

# The size of one file, and of the same file packed.
size_of() { wc -c < "$1" | tr -d ' '; }
zipped() { zip -9 -q -j - "$1" | wc -c | tr -d ' '; }
gzipped() { gzip -9 -c "$1" | wc -c | tr -d ' '; }

failed=0

# One line of the table: a name, bytes as built, bytes packed, the most they may be.
line() {
  local verdict=PASS
  if [ "$3" -gt "${4:-$most}" ]; then
    verdict=FAIL
    failed=1
  fi
  printf '%-34s %10s MiB %10s MiB   %s\n' "$1" "$(mib "$2")" "$(mib "$3")" "$verdict"
}

# The line of something that is not there to measure.
missing() {
  failed=1
  printf '%-34s %14s %14s   %s\n' "$1" "-" "-" "FAIL: not built ($2)"
}

# A program: as built, and as a zip.
program() {
  if [ -f "$native/$1" ]; then
    line "$1, zip -9" "$(size_of "$native/$1")" "$(zipped "$native/$1")"
  else
    missing "$1, zip -9" "cargo build --release -p $1"
  fi
}

# Files of the browser build, named on standard input: all of them as
# built, and the sum of each packed alone (a server sends them one by one),
# against the most given after the name.
files() {
  local name="$1" at_most="${2:-$most}" raw=0 packed=0 file
  while IFS= read -r file; do
    raw=$((raw + $(size_of "$file")))
    packed=$((packed + $(gzipped "$file")))
  done
  if [ "$raw" -eq 0 ]; then
    missing "$name" "trunk build --release"
  else
    line "$name" "$raw" "$packed" "$at_most"
  fi
}

printf '%-34s %14s %14s   %s\n' "" "as built" "packed" "20 MiB at most, Bun 60"
for part in $parts; do
  case "$part" in
    native)
      program dry
      program dry-agent
      ;;
    web)
      # Process substitution, not a pipe: a pipe would run `files` in a
      # shell of its own, and a FAIL there would be forgotten.
      files "browser first load, gzip -9" < <([ -d "$dist" ] && find "$dist" -type f -not -path "$dist/unkernel/*" | sort)
      files "kernel at first use, gzip -9" < <([ -d "$dist/unkernel" ] && find "$dist/unkernel" -type f -not -name 'instance-bun.*' | sort)
      files "Bun at its first use, gzip -9" "$most_bun" < <([ -d "$dist/unkernel" ] && find "$dist/unkernel" -type f -name 'instance-bun.*' | sort)
      ;;
  esac
done

if [ "$failed" -ne 0 ]; then
  echo "size: FAIL"
  exit 1
fi
echo "size: PASS"
