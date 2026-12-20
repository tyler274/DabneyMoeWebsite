#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
crate=crates/vtuber-studio
# Panic locations in dependencies otherwise expose the builder's home directory.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$PWD=/studio"
cargo build --manifest-path "$crate/Cargo.toml" --locked --release --target wasm32-unknown-unknown --target-dir "$crate/target"
wasm-bindgen "$crate/target/wasm32-unknown-unknown/release/vtuber_studio.wasm" --target web --no-typescript --out-dir public/vtuber/studio --out-name renderer
