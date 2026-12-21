# How Aha's hair rests on the coat

A bone tip can touch the collar while the visible lock still floats. Aha's long front lock forks, and each vertex blends up to four moving bones. The middle can bow away from the body, leaving a strip of background between the coat and the hair. Measuring only the last joint misses both that strip and the thin split.

![The lock beside the collar in two oblique views, with opposite head tilts](vtuber-hair/aha-front.webp)

Left: yaw 30°, pitch -18°, roll 23°. Right: yaw -30°, pitch -18°, roll -23°. The test rotates the camera by 0.95 radians, not the collision geometry. Both views show the same side of the coat.

## Contact at the front

[The contact solver](../applets/vtuber/crates/vtuber-studio/src/hair/contact.rs) reads the stationary `Body` triangles from the [GLB](../public/vtuber/studio/aha/aha.glb), excluding ornaments weighted to rear hair. It samples the outermost front and rear depths on separate 1 mm grids. A front ray that misses at a seam or shoulder would otherwise drop through to the back of the coat. A flood fill extends nearby valid front depths across those holes.

The head moves the roots. The lower links slide across the shoulder, then the solver skins hair samples with the same joint indices and weights as [the shader](../applets/vtuber/crates/vtuber-studio/src/studio/skin.wgsl). It rotates links about their parent pivots, including the shared pivot above a fork. Early passes gently pull lifted sections toward the coat. All passes push penetrations outward. The final passes check nearby triangles directly where the grid can blur an edge. Rotations keep links attached and preserve their lengths; the renderer never shifts individual pixels to hide a gap.

## Gravity at the back

![Aha from behind, showing the full cascade at opposite 27 degree rolls](vtuber-hair/aha-rear.webp)

Left: roll 27°. Right: roll -27°. The rear camera turns 180° and zooms out to include the tips.

[The chain simulation](../applets/vtuber/crates/vtuber-studio/src/hair.rs) approximates gravity by keeping each lower link close to its authored direction in world space. Upper links follow the skull more closely. Below 1.32 m in model space only 4% of the head rotation carries into the rest direction. Damped springs step at 120 Hz, so the tips trail a turn before settling. A timestamp gap over 100 ms resets the springs instead of simulating a large impulse.

Rear contact only pushes out. It does not pin the cascade to the back. Across the shoulder edge, depth tapers by at most 1.5 mm per millimetre along either grid axis. That avoids a sudden snap when a sample moves on or off the mesh.

## What the checks measure

At 1280 × 720, [the browser test](../scripts/test-vtuber-hair.cjs) projects the actual joint palette and [counts canvas background](../scripts/aha-hair-gap.cjs) from the coat silhouette to the nearer edge of the lock or split. Space between strands does not count. The test requires middle, tip and split coverage. It fails if a gap **wider than 3 pixels persists for 10 consecutive rows** in chest rows 360 through 469.

On Chromium 159, WebGL2, RTX 4090, the left pose peaked at **4 pixels**, with **1 row** over the threshold. The opposite pose peaked at **0 pixels**. Across yaw ±27°, ±30° and ±33°, the widest gap was **6 pixels** and the longest run over threshold was **2 rows**, both at +27°. Each pose was checked after a reset and after an 18-frame approach and 120-frame hold at 60 Hz. A reset alone does not test settling.

The rear sheets check lower-cascade coverage on both sides in six poses. Separate [native tests](../applets/vtuber/crates/vtuber-studio/src/hair_tests.rs) check attachment, length, face and garment penetration against independent triangles at 15 and 60 Hz, rapid reversals, and rear motion. A slow shoulder roll must move rear tips less than 10 mm per frame at 60 Hz. After a turn the lower chains must swing more than 10 mm and settle within 1 mm of the static pose.

These are sampled checks for this rig and stationary torso, not a general cloth solver. The image test measures the visible far lock in one camera direction, not every possible silhouette. Small transient gaps, self-intersections and collisions outside the sampled region can still occur.

## Reproduce the views

Run from the repository root. The standalone crate has its own lockfile. Use the flake's Rust and `wasm-bindgen` tools, Chromium with a working sandbox and GPU, and Playwright Core (tested with 1.66.1). The browser test serves the local renderer and GLB in memory. It needs neither a studio server nor device permissions.

```sh
nix develop
export CARGO_BUILD_JOBS=5
bash scripts/build-vtuber-studio.sh
(cd public/vtuber/studio/aha && sha256sum -c SHA256SUMS)
(cd applets/vtuber/crates/vtuber-studio && cargo test --locked && cargo test --locked --release -- --ignored --nocapture)
proof=$(mktemp -d)
npm install --prefix "$proof" --ignore-scripts playwright-core@1.66.1
export NODE_PATH="$proof/node_modules"
export CHROMIUM="$(command -v chromium)"
HAIR_BACKEND=webgl2 HAIR_PROOF="$proof/front.png" HAIR_REAR_PROOF="$proof/rear.png" \
  HAIR_ILLUSTRATIONS="$proof" node scripts/test-vtuber-hair.cjs
```

`front.png` and `rear.png` are full contact sheets. The two WebP crops illustrate this guide. Set `HAIR_BACKEND=webgpu` for an explicit WebGPU run and check the reported adapter for software fallback. Omit `HAIR_BACKEND` for normal browser selection. `HAIR_SKIP_BENCH=1` skips only the five one-second frame-submission samples and their 30 FPS floor. Submitted frames are not a display or recording benchmark.

## Rig and material limits

The [exporter](../scripts/export-aha.py) reads each material's `_MainTex`, removes packed shader channels and uses the primary UV set. Hair is opaque. Glasses and translucent clothing use a fixed 0.45 alpha factor. Stencil and effect passes, the additive eye highlight and the alternate expression overlay are omitted so they do not obscure the rigged eyes and lips. This is an unlit base-color conversion, not a reproduction of the source shaders.

With an authorized local archive, Blender 5.2.3 and `7z`, the following command **regenerates** the GLB, rig and checksums in place. Keep the archive and comparison renders outside the checkout.

```sh
blender -b --factory-startup --python-exit-code 1 -P scripts/export-aha.py -- "$AHA_ARCHIVE" "$proof/rig"
git diff --exit-code -- public/vtuber/studio/aha
```

[The validator](../scripts/validate-aha.py) compares the prepared FBX and reimported GLB for neutral, mouth open, smile, blink, brow raise and a 25° turn. It checks joint hierarchy, weighted joints, normalized weights, posed face vertices and unlit RGB renders, plus a full-body view. The 11,861,216-byte GLB is below the 35 MiB budget. Maximum nearest-vertex error was under 0.001 mm and the largest mean RGB error was below 0.000023 on a 0 to 1 scale. That comparison excludes lighting, transparency and discarded effects. See [credits](../public/vtuber/studio/aha/credits.txt).
