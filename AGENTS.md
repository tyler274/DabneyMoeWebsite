# Dabney.moe Operating Contract

This repository is the Rust workspace for `dabney.moe` (Leptos SSR web app, Tauri v2 desktop/mobile app, synthetic clinical workspace, and `/tools/recovery` facility directory).

## Workspace Layout

- `crates/ui`: shared Leptos components and `App` root (mutually exclusive features: `ssr`, `hydrate`, `csr`).
- `crates/web`: `cargo-leptos` Axum SSR binary (`ssr`) and WASM hydration library (`hydrate`).
- `crates/recovery-index`: typed `/tools/recovery` schema, search engine, and `cli` updater/enrichment binary.
- `applets/curie/crates/clinical-workspace`: zero-PHI synthetic clinical charts, citation Q&A, and optional Axum API.
- `crates/tauri-ui` & `src-tauri`: Trunk CSR frontend and Tauri v2 desktop/Android/iOS shell.
- `public/recovery`: state facility JSON shards (`<ST>.json`) and SHA-256 manifest (`index.json`).

## Dev Shell and Quality Gates

Always run Rust, Nix, and formatting commands inside the Nix flake shell:

- Dev shell commands: `nix develop --command <cmd>`
- Fast format gate: `nix run .#format-check` (`nixpkgs-fmt`, `cargo fmt --all --check`, `yamlfmt`)
- Full CI gate: `nix run .#ci` (`format`, `cargo-deny`, `clippy -D warnings`, and crate tests)
- Skill/instruction security scan: `bash .github/skillspector/skillscan.sh` (required whenever adding or editing `AGENTS.md`, `CLAUDE.md`, `GEMINI.md`, `.cursor/rules/*.mdc`, or any `SKILL.md`)

Do not run a bare `cargo build --workspace` or `cargo test --workspace`: `crates/ui`, `crates/web`, and `crates/tauri-ui` enable mutually exclusive Leptos features (`ssr`, `hydrate`, `csr`). Test each crate with its matching feature set and check `wasm32-unknown-unknown` targets when touching shared client code.

## Pull Requests and Proofs

Keep pull requests concise and single-concern. When work has dependent stages, stack focused PRs instead of bundling unrelated code, data refreshes, and documentation together.

Every PR must include a `## Proof of Functionality` section tied to the exact commit SHA. Follow the `concise-pr-with-proof` repository skill before opening or updating any PR.

## Style and Copy Rules

- **Zero em dashes (`U+2014`)**: never use the Unicode em dash character anywhere in source code, comments, UI strings, Markdown docs, skill files, data shards, commit messages, or PR descriptions. Use commas, colons, parentheses, semicolons, or plain ASCII hyphens instead.
- Keep docs, skills, and PR descriptions short, factual, and scannable. State current truth rather than changelogs.

## Clinical and Public-Data Rules

- **Strict credential separation**: never conflate clinical licenses or degrees in schemas, extractors, queries, or UI copy:
  - `MD` != `DO`
  - `Psychiatrist` (MD/DO physician) != `PMHNP` / `NP` / `PA` (advanced practice)
  - `PhD` != `PsyD`
  - Keep master's licenses distinct (`LCSW`, `LPC/LMHC`, `LMFT`) and separate from RN/LPN/counselor roles.
- **Zero PHI in demo surfaces**: `dabney.moe` clinical demos and mobile demo builds (`moe.dabney.demo`) use strictly synthetic data.
- **Ethical public-data collection**: collect only official open APIs, public registries, and polite cached facility web pages. Never bypass CAPTCHAs, Cloudflare Turnstile, login walls, or anti-bot gates. Fail closed, leave blocked sources unautomated, and document gaps honestly.

## Repository Skills

Use the relevant in-repo skill when executing its workflow:

- `linear-delivery` and `pr-with-evidence`: link Linear issues, branch names, commits, review and merge evidence. Import both from [agent-skills](https://github.com/tyler274/agent-skills) at the revision in `.agents/agent-skills.lock`. Update the lock and skills together through a PR, not by editing the imported copies.
- `concise-pr-with-proof`: apply the website-specific gates and commit-pinned Proof of Functionality format in addition to the shared workflow.
- `recovery-indexing`: operating `recovery-index`, enriching facility policies/CMS metrics/state licenses, and verifying shard integrity.
- `facility-policy-outreach`: drafting operator-approved policy clarification emails from `tp@dabney.moe` and ingesting replies into verified overrides.
