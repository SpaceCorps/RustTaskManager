#!/bin/sh
# Builds the web view into a folder: rtm_web.js and rtm_web_bg.wasm, which a page
# loads as crates/rtm-web describes. Needs the wasm32-unknown-unknown target and
# the version of wasm-bindgen that Cargo.lock holds:
#
#   rustup target add wasm32-unknown-unknown
#   cargo install --locked wasm-bindgen-cli --version <version in Cargo.lock>
#   packaging/web/build.sh out
set -eu
out=${1:?usage: build.sh <folder>}
cd "$(dirname "$0")/../.."
cargo build --locked --profile web --target wasm32-unknown-unknown -p rtm-web
target=$(cargo metadata --no-deps --format-version 1 | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')
cd - >/dev/null
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section \
    --out-dir "$out" "$target/wasm32-unknown-unknown/web/rtm_web.wasm"
