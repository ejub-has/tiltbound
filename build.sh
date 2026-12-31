#!/usr/bin/env bash
# Builds the playable site into dist/.
set -euo pipefail
cd "$(dirname "$0")"
target="${CARGO_TARGET_DIR:-target}"
cargo build --locked --release --lib --target wasm32-unknown-unknown
mkdir -p dist
cp web/* dist/
cp "$target/wasm32-unknown-unknown/release/tiltbound.wasm" dist/
# Pages would otherwise run the files through Jekyll.
touch dist/.nojekyll
ls -l dist
