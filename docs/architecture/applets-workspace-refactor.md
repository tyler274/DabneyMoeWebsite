# Multi-Workspace Applet and Rust CLI Refactor

Tracking epic: `DAB-685` (`P-DAB-3`). Phase 1 pilot: `DAB-686` (`applets/portfolio/`).

## Goals

- Isolate each self-contained product applet into its own nested Cargo workspace under `applets/<name>/` with clean `*-core` (pure Rust domain logic), `*-ui` (Leptos SSR/hydrate/CSR component crate with zero circular dependency back to `crates/ui`), and `*-cli` (`clap` terminal interface).
- Keep the root `dabney.moe` workspace as a thin host shell composing applet UI crates via path dependencies while preserving all existing routes, SSR/hydration parity, and Tauri/Android builds.
- Progressively migrate standalone shell/Python helper scripts into typed, tested Rust CLIs under `crates/site-cli/` and per-applet `*-cli` crates.

## Seven-Phase Plan

| Phase | Ticket | Applet / Crate | Core / UI / CLI Split | Status |
| --- | --- | --- | --- | --- |
| 1 | `DAB-686` | `applets/portfolio/` | `portfolio-core`, `portfolio-ui`, `portfolio-cli` | Merged (`#110`) |
| 2 | `DAB-687` | `applets/recovery/` | `recovery-index`, `recovery-ui`, `recovery-cli` | Merged (`#111`) |
| 3 | `DAB-688` | `applets/curie/` | `clinical-workspace`, `ui-cgm`, `ui-byok-llm`, `curie-cli` | Merged (`#112`) |
| 4 | `DAB-689` | `applets/voice-lab/` | `voice-lab-core`, `voice-lab-ui`, `voice-lab-cli` | Merged (`#113`) |
| 5 | `DAB-690` | `applets/forge/` | `forge`, `forge-linear-sync`, `forge-cli` | In progress |
| 6 | `DAB-691` | `applets/vtuber/` | `vtuber-studio` workspace consolidation | Planned |
| 7 | `DAB-692` | `crates/site-cli/` | Unified Rust CLI replacing ad-hoc build/deploy/CI scripts | Planned |

## Script Migration Table

| Legacy Script | Target Rust Crate / Subcommand | Phase |
| --- | --- | --- |
| Portfolio CSV math (browser-only) | `applets/portfolio/crates/portfolio-cli` (`analyze`, `buy`, `sell`, `rebalance`) | 1 (`DAB-686`) |
| `scripts/check_recovery_shards.py` | `applets/recovery/crates/recovery-cli` (`check`) | 2 (`DAB-687`) |
| `scripts/gen-sample-lingo.py`, `validate-cgm` | `applets/curie/crates/curie-cli` (`gen-sample-lingo`, `validate-cgm`) | 3 (`DAB-688`) |
| `crates/web/runner/{stage,rebuild,test_stage}.py` | `applets/voice-lab/crates/voice-lab-cli` (`check-runtime`, `stage`, `rebuild`, `snapshot-summary`) | 4 (`DAB-689`) |
| Forge & Linear sync config/key/queue admin | `applets/forge/crates/forge-cli` (`validate-sync-config`, `check-repo-name`, `match-keys`, `verify-webhook`, `inspect-queue`, `example-config`) | 5 (`DAB-690`) |
| `scripts/ci_scope.py` | `crates/site-cli scope` | 7 (`DAB-692`) |
| `scripts/deploy.sh` | `crates/site-cli deploy` | 7 (`DAB-692`) |
| `scripts/android-*.sh`, `scripts/ios-personal.sh` | `crates/site-cli mobile` | 7 (`DAB-692`) |
| `scripts/sync-ayagami-demo.sh` | `applets/vtuber` sync command | 6 (`DAB-691`) |

## Workspace Coupling Rules

1. Applet `*-core` crates carry zero Leptos or web-sys dependencies and compile cleanly on host targets.
2. Applet `*-ui` crates expose mutually exclusive `csr`, `hydrate`, and `ssr` features and never depend on `crates/ui` or `crates/web`.
3. Root `crates/ui` wraps applet views with site chrome (`<NavBar />`, `<Footer />`, metadata, routes, and `TOOLS_LINKS`).
4. All third-party dependencies used by applet crates loaded from the root workspace should match versions already present in root `Cargo.lock` so offline Nix/Crane vendoring stays reproducible.
5. `craneLib.vendorCargoDeps` reads the root `Cargo.lock`; `nix/web-server.nix` strips dummy build artifacts for every path-dep crate referenced by `crates/ui` (`portfolio_core`, `portfolio_ui`, etc.).
