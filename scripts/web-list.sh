#!/usr/bin/env bash
# Lists a browser build: writes web.json, which says what the build is and
# names every file of it with its size and SHA-256. The published site
# carries it beside index.html (.github/workflows/pages.yml runs this after
# the build), and a Mac that fetches the page for phones reads it first:
# `dry web fetch` keeps a file only when its size and hash are the listed
# ones (crates/server/src/web_build.rs reads this file, and says what each
# field is).
#
#   dist/                                  web.json
#     index.html                      ──►    { "version": "0.1.0", "protocol": 1,
#     dry-<hash>.js                   ──►      "files": [ { "path": "index.html", "size": 11133,
#     dry-<hash>_bg.wasm              ──►                   "sha256": "<64 hex characters>" }, … ] }
#     snippets/…                      ──►
#     unkernel/…                      ──►      "machine": the same, of the Linux machine an agent runs its
#                                              commands in; without Bun's disk, larger than all the rest
#
# The version is the workspace's (Cargo.toml), and the protocol the one the
# server speaks (PROTOCOL in crates/core/src/remote/mod.rs): each is read
# from where it is written, so this file holds no copy of either.
#
# It refuses, with exit code 1 and nothing written:
#   - a build with no index.html;
#   - a path the app would refuse (the server's path rule: letters, digits,
#     . - _ and / only; hidden files are left out, as the server never
#     sends one);
#   - a page over 40 MiB, or a machine over as much: the most the app fetches;
#   - a build whose page names its files under a folder (/dry/dry-….js):
#     such a build runs only under that folder, and a Mac serves it at /.
#     Built with `trunk build --release --public-url ./` it runs anywhere.
#
#   scripts/web-list.sh             lists dist/, writes dist/web.json
#   scripts/web-list.sh DIR         lists DIR, writes DIR/web.json
#   scripts/web-list.sh DIR OUT     lists DIR, writes the file OUT: DIR is only read
#   scripts/web-list.sh DIR OUT --any-size
#                                   the same, for a build over 40 MiB (a development
#                                   build, to look at its list): the app will refuse
#                                   to fetch it, and this says so
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
dist="${1:-$root/dist}"
out="${2:-$dist/web.json}"
any_size="${3:-}"
[ -z "$any_size" ] || [ "$any_size" = "--any-size" ] || { echo "web-list: $any_size: the one word taken after the two paths is --any-size." >&2; exit 1; }
# The most a build may be, in bytes: 40 MiB (MOST_BYTES in web_build.rs).
most=$((40 * 1024 * 1024))

fail() {
  echo "web-list: $1" >&2
  exit 1
}

[ -f "$dist/index.html" ] || fail "$dist holds no index.html: build the page first (trunk build --release)."

version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -1)"
protocol="$(sed -n 's/^pub const PROTOCOL: u32 = \([0-9][0-9]*\);$/\1/p' "$root/crates/core/src/remote/mod.rs" | head -1)"
[ -n "$version" ] || fail "the version was not found in Cargo.toml."
[ -n "$protocol" ] || fail "PROTOCOL was not found in crates/core/src/remote/mod.rs."

# The page's loader names the app's two files. Each must be a file at the
# build's own root ('/name', './name' or 'name'): under a folder, the build
# would run only where that folder is.
elsewhere="$(grep -oE "(from|module_or_path:) '[^']*'" "$dist/index.html" | grep -vE "'(\./|/)?[A-Za-z0-9._-]+'" || true)"
[ -z "$elsewhere" ] || fail "index.html names its files under a folder ($(echo "$elsewhere" | head -1)): build with --public-url ./ so the page runs wherever it is put."

# SHA-256 of a file, as 64 hex characters: Linux has sha256sum, a Mac shasum.
if command -v sha256sum >/dev/null 2>&1; then
  hash_of() { sha256sum "$1" | cut -d' ' -f1; }
else
  hash_of() { shasum -a 256 "$1" | cut -d' ' -f1; }
fi

# Every plain file, by its path from the build's folder, in one order on
# every machine. Left out: hidden files, and the list itself.
every="$(cd "$dist" && find . -type f ! -path '*/.*' ! -path './web.json' | sed 's|^\./||' | LC_ALL=C sort)"
files="$(echo "$every" | grep -v '^unkernel/' || true)"
machine="$(echo "$every" | grep '^unkernel/' | grep -v '^unkernel/vendor/instance-bun\.' || true)"

next="$out.tmp"
# Whatever ends this script, no half-written list is left behind.
trap 'rm -f "$next"' EXIT
total=0
count=0
# The files named on stdin, as the inside of a JSON list. What they come to
# is held to the most the app takes, and added to the whole.
list_of() {
  local path size first=yes bytes=0
  while IFS= read -r path; do
    [ -n "$path" ] || continue
    # The server's path rule, so a name it would refuse stops the build
    # here and not on somebody's Mac. (No quote or backslash passes it, so
    # the path is written into the JSON as it is.)
    echo "$path" | grep -qE '^[A-Za-z0-9._-]+(/[A-Za-z0-9._-]+)*$' || fail "$path: not a path the app keeps (letters, digits, . - _ and / only)."
    size="$(wc -c < "$dist/$path" | tr -d ' ')"
    [ "$first" = yes ] || printf ','
    first=no
    printf '\n    { "path": "%s", "size": %s, "sha256": "%s" }' "$path" "$size" "$(hash_of "$dist/$path")"
    bytes=$((bytes + size))
    count=$((count + 1))
  done
  total=$((total + bytes))
  [ "$bytes" -gt "$most" ] || return 0
  [ -n "$any_size" ] || fail "the $1 is $bytes bytes, and the app fetches at most $most (40 MiB) of it."
  echo "web-list: the $1 is $bytes bytes, over the $most (40 MiB) the app fetches: no Mac will fetch this build." >&2
}
{
  printf '{\n  "version": "%s",\n  "protocol": %s,\n  "files": [' "$version" "$protocol"
  list_of page <<< "$files"
  printf '\n  ],\n  "machine": ['
  list_of "Linux machine" <<< "$machine"
  printf '\n  ]\n}\n'
} > "$next"

mv "$next" "$out"
echo "web-list: $out lists $count files, $total bytes, version $version, protocol $protocol."
