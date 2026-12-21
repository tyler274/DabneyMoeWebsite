#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
crate=applets/vtuber/crates/vtuber-studio
# wasm_split hashes CARGO_MANIFEST_PATH into the published binary.
# --remap-path-prefix does not rewrite that env value, so the cargo home
# path must be identical for every rebuild, including the isolated tree.
src_home="${CARGO_HOME:-$HOME/.cargo}"
fixed_home=/tmp/dabney-studio-cargo-home
if [ "$src_home" != "$fixed_home" ]; then
  mkdir -p "$fixed_home"
  for name in registry git .package-cache .package-cache-mutate .global-cache; do
    rm -f "$fixed_home/$name"
    if [ -e "$src_home/$name" ]; then
      ln -s "$src_home/$name" "$fixed_home/$name"
    fi
  done
fi
export CARGO_HOME="$fixed_home"
# Normalize panic locations in application, dependency and standard library code.
sysroot=$(rustc --print sysroot)
# rustc uses the last match. Cargo's cache may live inside the checkout.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$PWD=/studio --remap-path-prefix=$CARGO_HOME=/cargo --remap-path-prefix=$sysroot=/rust"
cargo build --manifest-path "$crate/Cargo.toml" --locked --release --target wasm32-unknown-unknown --target-dir "$crate/target"
wasm-bindgen "$crate/target/wasm32-unknown-unknown/release/vtuber_studio.wasm" --target web --no-typescript --out-dir public/vtuber/studio --out-name renderer
