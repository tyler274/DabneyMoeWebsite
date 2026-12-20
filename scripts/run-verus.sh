#!/usr/bin/env bash
# Run from a Nix dev shell with rustup toolchain 1.100.1 installed. CI and
# local runs extract a fresh verifier from the same authenticated archive.
set -euo pipefail
cd "$(dirname "$0")/.."
version=0.2026.12.13.c2ee748
archive="verus-$version-x86-linux.zip"
mkdir -p target/verus
if [[ ! -f target/verus/$archive ]]; then
  gh release download "release/$version" -R verus-lang/verus -p "$archive" -D target/verus
fi
printf '%s  %s\n' 89abcab3d7c28414c3f6b8a438e67a5d1f45d4432e67a6f565130be60d76e865 "target/verus/$archive" | sha256sum -c -
tmp=$(mktemp -d "$PWD/target/verus/run.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
python3 -m zipfile -e "target/verus/$archive" "$tmp"
chmod +x "$tmp"/verus-x86-linux/{verus,rust_verify,z3}
export RUSTUP_TOOLCHAIN=1.100.1
export LD_LIBRARY_PATH="$(dirname "$(rustup which rustc)")/../lib:$(dirname "$(cc -print-file-name=libstdc++.so.6)"):${LD_LIBRARY_PATH:-}"
# Negative controls deliberately emit compiler errors, never retain core dumps.
ulimit -c 0
verus=$tmp/verus-x86-linux/verus
timeout 30 "$verus" --version | grep -Fx "  Version: $version"
python3 scripts/verify-vtuber.py "$verus" "$tmp"
