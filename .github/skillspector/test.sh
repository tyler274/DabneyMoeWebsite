#!/usr/bin/env bash
set -euo pipefail
root=$(git rev-parse --show-toplevel)
cargo test --manifest-path "$root/Cargo.toml" --locked -p site-cli skillscan
