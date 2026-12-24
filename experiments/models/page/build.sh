#!/bin/sh
# Builds the worker's .wasm into page/built. With `relaxed` it also uses the newer fast instructions
# (relaxed-simd), which not every browser has.
#   sh page/build.sh [relaxed]
set -e
cd "$(dirname "$0")/.."
[ "$1" = relaxed ] && export RUSTFLAGS="-C strip=debuginfo -C target-feature=+simd128,+relaxed-simd"
cargo build --quiet --lib --release --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-dir page/built "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/models.wasm"
wasm-opt -Os --all-features page/built/models_bg.wasm -o page/built/models_bg.wasm
echo "$(wc -c <page/built/models_bg.wasm) bytes, $(gzip -9 -c page/built/models_bg.wasm | wc -c) packed"
