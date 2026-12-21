---
name: concise-pr-with-proof
description: Scope concise, single-concern pull requests and write mandatory, commit-pinned Proof of Functionality sections with verifiable commands, outputs, and honest gap reporting.
---

# Concise PR With Proof

Use this skill whenever preparing, opening, or updating a pull request in `tyler274/DabneyMoeWebsite`.

## 1. Keep Every PR Single-Concern

- Limit each PR to one cohesive objective (for example: one feature, one bug fix, one state-sync batch, or one docs/skills addition).
- Do not bundle unrelated refactors, formatting sweeps, or opportunistic cleanups into a feature PR.
- When changes depend on an unmerged branch, open a **stacked PR** targeting the parent branch (`gh pr create --base <parent-branch> --head <child-branch>`) and note the stack dependency in one line.
- Keep diffs readable and commit history clean.

## 2. Pre-PR Verification Checklist

Run the checks that match the touched paths inside `nix develop --command ...`:

1. **Zero em dashes (`U+2014`)** across all modified/added files, commit messages, and the PR body.
2. **Formatting**: `nix run .#format-check`.
3. **Rust lints and tests** (for touched crates, using their real Leptos/CLI feature flags):
   - `cargo clippy -p <crate> --features <feat> --all-targets -- -D warnings`
   - `cargo test -p <crate> --features <feat>`
4. **WASM32 client check** (whenever `crates/ui`, `applets/recovery`, `applets/curie/crates/clinical-workspace`, `crates/web`, or `crates/tauri-ui` changes):
   - `cargo clippy -p <crate> --target wasm32-unknown-unknown -- -D warnings`
   - `cargo check -p web --no-default-features --features hydrate --target wasm32-unknown-unknown`
5. **UI / SSR / browser proof** (when UI routes, styling, or client hydration change):
   - Run `cargo test -p ui --features ssr` and `cargo test -p web --features ssr`.
   - When interactive behavior or layout changes, verify the rendered page in a local server or headless browser and record the route, viewport/check, and observed result.
6. **SkillSpector scan** (when adding or editing `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`, `.cursor/rules/*.mdc`, or any `SKILL.md`):
   - `bash .github/skillspector/skillscan.sh` must exit `0` (`PASS_STATIC`).

## 3. Required PR Structure

Keep the PR body tight, factual, scannable, and free of em dashes (`U+2014`).

```markdown
## Summary
- 2 to 5 concrete bullets stating what changed and why.

## Proof of Functionality
Commit: `<exact HEAD commit SHA>`

### Checks Run
| Check | Command | Observed Result |
| --- | --- | --- |
| Format | `nix run .#format-check` | PASS (nixpkgs-fmt, rustfmt, yamlfmt) |
| Unit / SSR tests | `cargo test -p <crate> --features <feat>` | PASS (X passed, 0 failed) |
| WASM32 build | `cargo check -p web --no-default-features --features hydrate --target wasm32-unknown-unknown` | PASS |

### Behavioral Evidence
- Include real before/after metrics, CLI/query outputs, shard counts, or rendered UI checks observed on `<exact HEAD commit SHA>`.

### Known Gaps / Not Verified
- Explicitly list anything not run locally (or state `None` if all applicable gates ran).
```

## 4. Proof Integrity Rules

- **Pin to HEAD**: every command and result in `## Proof of Functionality` must be run against the pushed HEAD commit (or re-run and updated after any follow-up fix commit).
- **Show real counts and outputs**: write `42 passed, 0 failed` or exact CLI/metric output, never vague claims like "tests pass" or "verified locally".
- **Be honest about gaps**: never claim a check ran if it was skipped or blocked by missing credentials, network access, or runtime tools. Report the gap explicitly.
- **Keep summaries tight**: omit narrative filler, changelogs of intermediate dead ends, and em dashes.
