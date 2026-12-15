#!/usr/bin/env bash
# Fast local Leptos 0.8 dev loop: enables `--cfg=erase_components` on both SSR
# and WASM hydrate targets (plus `mold` on Linux) so deep Tachys view trees
# compile and link in seconds while `--release` builds stay fully static.
set -euo pipefail

export CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS="${CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS:-} --cfg=erase_components"
if [[ "$(uname -s)" == "Linux" ]] && command -v mold >/dev/null 2>&1; then
  export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS="${CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS:-} --cfg=erase_components -C link-arg=-fuse-ld=mold"
else
  export RUSTFLAGS="${RUSTFLAGS:-} --cfg=erase_components"
fi

exec cargo leptos watch "$@"
