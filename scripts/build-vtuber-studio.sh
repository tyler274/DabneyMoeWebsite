#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
crate=crates/vtuber-studio
# Normalize panic locations in application, dependency and standard library code.
sysroot=$(rustc --print sysroot)
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$PWD=/studio --remap-path-prefix=$sysroot=/rust"
cargo build --manifest-path "$crate/Cargo.toml" --locked --release --target wasm32-unknown-unknown --target-dir "$crate/target"
wasm-bindgen "$crate/target/wasm32-unknown-unknown/release/vtuber_studio.wasm" --target web --no-typescript --out-dir public/vtuber/studio --out-name renderer
