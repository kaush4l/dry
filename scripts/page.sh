#!/usr/bin/env bash
# The program and its page for a browser, both from this very code, with no
# download: `dry serve` then answers with that page (crates/app/src/serve/web.rs).
#
#   scripts/page.sh            both, optimised:  target/release/dry, target/release/web/
#   scripts/page.sh DIR        the page alone, put in DIR/web: beside a program that is there
#
#   trunk ──► a build ──► web.json (scripts/web-list.sh) ──► each file packed ──► web/, in place at once
#
# The page and the program speak one protocol: build both again after a change.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
[ -z "${1:-}" ] || beside="$(cd "$1" && pwd)"
cd "$root"
target="${CARGO_TARGET_DIR:-target}"
if [ -z "${1:-}" ]; then
  cargo build --release -p dry
  beside="$target/release"
fi

made="$target/page"
next="$beside/web.next"
rm -rf "$made" "$next"
trap 'rm -rf "$next"' EXIT
trunk build --release --public-url ./ --dist "$made"
scripts/web-list.sh "$made"
mkdir -p "$next"
# (Kept as a fetch keeps it: every file packed, and only what the list names.)
sed -n 's/.*{ "path": "\([^"]*\)".*/\1/p' "$made/web.json" | while IFS= read -r path; do
  mkdir -p "$next/$(dirname "$path")"
  gzip -9 -n -c "$made/$path" > "$next/$path.gz"
done
# (Bun's disk is too large for a fetch, so the list leaves it out. It is here already.)
for path in "$made"/unkernel/vendor/instance-bun.*; do
  gzip -9 -n -c "$path" > "$next/unkernel/vendor/$(basename "$path").gz"
done
cp "$made/web.json" "$next/web.json"
rm -rf "$beside/web"
mv "$next" "$beside/web"
echo "page: $beside/web is what a dry in $beside serves."
