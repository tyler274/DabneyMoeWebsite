#!/usr/bin/env bash
# Run in the pinned dev shell. Rebuild in an isolated source tree so a
# mismatch cannot overwrite the evidence or accidentally ship new output.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-4} CARGO_PROFILE_DEV_DEBUG=0
export VT_SEED=${VT_SEED:-513} VT_CASES=${VT_CASES:-256}
mkdir -p target/failures
printf 'VT_SEED=%s VT_CASES=%s\n' "$VT_SEED" "$VT_CASES" | tee target/failures/replay.txt
(cd public/vtuber/studio/aha && sha256sum --strict -c SHA256SUMS)
python3 - <<'PY'
from pathlib import Path

studio = Path('public/vtuber/studio')
for path in [studio / 'renderer.js', studio / 'renderer_bg.wasm', *(studio / 'aha').iterdir()]:
    data = path.read_bytes()
    for prefix in (b'/home/', b'/Users/', b'/root/', b'/nix/store/', b'/tmp/', b'\\Users\\', bytes(Path.cwd())):
        if prefix in data:
            raise SystemExit(f'Local path in {path}: {prefix!r}')
PY
cargo test --offline -p site-cli ci_scope
bash scripts/run-verus.sh
(
  cd applets/vtuber/crates/vtuber-studio
  cargo fmt --check
  cargo clippy --all-targets --locked -- -D warnings
  cargo clippy --target wasm32-unknown-unknown --locked -- -D warnings
  timeout 900 cargo test --locked --lib --release -- --include-ignored | tee ../../../../target/failures/native.log
  for name in pose_controls_and_budget seeded_attachment_with_irregular_frame_times bounded_model_and_rig_mutations; do
    grep -F "::$name ... ok" ../../../../target/failures/native.log
  done
)
work=$(mktemp -d "$PWD/target/rebuild.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
studio=public/vtuber/studio
mkdir -p "$work/$studio" "$work/applets/vtuber/crates/vtuber-studio" "$work/scripts"
cp -R "$studio/aha" "$work/$studio/"
cp -R applets/vtuber/crates/vtuber-studio/{src,Cargo.toml,Cargo.lock} "$work/applets/vtuber/crates/vtuber-studio/"
cp scripts/build-vtuber-studio.sh "$work/scripts/"
bash "$work/scripts/build-vtuber-studio.sh"
for asset in renderer.js renderer_bg.wasm; do
  cmp "$work/$studio/$asset" "$studio/$asset"
done
