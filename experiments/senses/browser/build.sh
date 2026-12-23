#!/bin/sh
# Builds the page into browser/dist. Open it from this computer's own address, not as a file: a browser
# gives a camera only to a page it trusts, and `localhost` is one.
#   sh build.sh && python3 -m http.server -d dist --bind 127.0.0.1 8791
set -e
cd "$(dirname "$0")"
target="${CARGO_TARGET_DIR:-../target}"
cargo build --quiet --target wasm32-unknown-unknown -p senses-browser
rm -rf dist
wasm-bindgen --target web --no-typescript --out-dir dist "$target/wasm32-unknown-unknown/debug/senses_browser.wasm"
cp index.html dist/
