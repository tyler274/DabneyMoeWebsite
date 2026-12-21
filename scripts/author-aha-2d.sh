#!/usr/bin/env bash
# CARGO_BUILD_JOBS=4 nix develop --command bash scripts/author-aha-2d.sh fixture
# Reuse the printed private directory: ... scripts/author-aha-2d.sh aha /tmp/aha-studio-art-XXXXX
set -euo pipefail
umask 077
export CARGO_BUILD_JOBS=4
root=$(cd "$(dirname "$0")/.." && pwd -P)
tools=$root/tools/aha-2d
mode=${1:?choose build, fixture, aha, rerig or export}
work=${2:-$(mktemp -d /tmp/aha-studio-art-XXXXXXXX)}
[[ $(realpath "$work") =~ ^/tmp/aha-studio-art-[a-zA-Z0-9]+$ && -O $work && $(stat -c %a "$work") = 700 ]] || exit 2
work=$(realpath "$work")
printf 'Private authoring directory: %s\n' "$work"
cd "$work"
# Ayatsuri2D v0.6.5. Only build MIT libraries, not the GUI or release binaries.
rev=5ef9c55468ca54007ed93486efeac482aba7d3ab
if [[ ! -f $rev.ready ]]; then
  gh api "repos/Ayatsuri2D/ayatsuri_2d/tarball/$rev" | tar -xz --strip-components=1 --no-same-owner --wildcards \
    '*/Cargo.toml' '*/Cargo.lock' '*/LICENSE' '*/crates/format/*' '*/crates/core/*' '*/crates/import/*' '*/crates/openmoc3/*' '*/crates/cmo3/*'
  touch "$rev.ready"
fi
mkdir -p bridge
cp "$tools/Cargo.toml.in" bridge/Cargo.toml
cp "$tools/author.rs" bridge/
if [[ ! -f bridge/Cargo.lock ]]; then cp Cargo.lock bridge/; fi
export CARGO_TARGET_DIR=$work/target
cargo build --manifest-path bridge/Cargo.toml
[[ $mode != build ]] || exit 0
exec python3 -B "$tools/project.py" "$mode" "$work" "${3:-}"
