#!/bin/sh
# Builds the page into browser/dist. It asks the local model at 127.0.0.1:8873.
#   sh build.sh && python3 -m http.server -d dist --bind 127.0.0.1 8792
set -e
cd "$(dirname "$0")"
target="${CARGO_TARGET_DIR:-../target}"
cargo build --quiet --target wasm32-unknown-unknown -p hands-browser
rm -rf dist
wasm-bindgen --target web --no-typescript --out-dir dist "$target/wasm32-unknown-unknown/debug/hands_browser.wasm"
cp index.html sample.html dist/
