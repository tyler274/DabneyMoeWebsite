---
name: recovery-indexing
description: Run and verify the /tools/recovery indexing pipeline via recovery-index (import, enrich, reviews-sync, state-sync, outreach-plan, outreach-ingest, set, stats), CMS quality metrics, website crawling, cached LLM extraction, strict credential separation, and shard integrity checks.
---

# Recovery Directory Indexing

Use this skill when updating, enriching, debugging, or verifying the `/tools/recovery` facility directory (`applets/recovery/crates/recovery-index`, `applets/recovery/crates/recovery-cli`, `data/recovery/overrides/*.toml`, and `public/recovery/*.json`).

## 1. CLI Entry Point and Caching

Run all CLI commands inside the Nix shell from the repository root:

```bash
nix develop --command cargo run --manifest-path applets/recovery/Cargo.toml -p recovery-index --features cli -- --help
```

- Disk cache lives in `.cache/recovery-index/` (never commit cache files).
- Use `--offline` to replay cached HTTP/NPPES/LLM results deterministically with zero network traffic.
- Use `--refresh` only when intentionally re-fetching expired or stale upstream pages.
- Every mutating command rewrites affected `public/recovery/<ST>.json` shards and updates SHA-256 digests in `public/recovery/index.json`.

## 2. Core Subcommands

Check `--help` on the active branch for exact flag spellings:

- `import`: fetch/cache SAMHSA FindTreatment.gov facility records and write base state shards plus `index.json`.
  - Key flags: `--states CO,CA,TX`, `--from-file RAW.json`, `--retrieved YYYY-MM-DD`, `--offline | --refresh`.
- `enrich`: multi-layer facility enrichment across state shards:
  1. **CMS NPPES**: resolves exact clinical staff licenses (`MD`, `DO`, `Psychiatrist`, `PMHNP`, `NP`, `PA`, `PhD`, `PsyD`, `LCSW`, `LPC/LMHC`, `LMFT`).
  2. **Polite website crawling (up to 8 high-signal same-origin subpages)**: fetches homepage plus top policy/amenity/dining/team/FAQ/review/packing subpages with disk caching and ETag/Last-Modified revalidation. Extracts amenities, dining/dietary options, electronics/device rules, visitation, off-site passes, MAT, pet, admission/packing policies, and review signals with negation handling (e.g., "no cell phones" must never map to allowed).
  3. **Optional content-addressed cached LLM extraction**: `--llm codex|claude|openai|ollama` with `--llm-model`, `--llm-base-url`, `--llm-concurrency`. Cache keys include prompt version, backend, model, and content SHA-256 so unchanged pages never incur repeat calls.
  4. **Curated overrides**: reapplies `data/recovery/overrides/<ST>.toml`.
  - Key flags: `--states CA,CO,TX`, `--limit N`, `--residential-first`, `--skip-nppes`, `--skip-state-licensing`, `--skip-web`, `--offline | --refresh`.
- `reviews-sync`: syncs official CMS Care Compare hospital/facility quality data (HCAHPS patient-experience star ratings and IPFQR inpatient psychiatric facility quality metrics) and review metadata onto matching shards.
  - Keep official CMS quality metrics cleanly separated from consumer/user reviews; reject missing, NaN, out-of-range (`< 1.0` or `> 5.0`), or zero-count ratings.
- `state-sync` (plus `state-adapters` to inspect all 55 jurisdictions): syncs official state facility and provider licensing registries (ArcGIS, Socrata, CKAN, Open Data JSON/CSV, or `--import-file` bulk exports) onto shards and `staff_network`.
  - **Behavioral-health precision**: never use unfiltered `where_clause: "1=1"` on general multi-type healthcare layers that mix dialysis, hospice, mammography, ambulatory surgery, or nursing homes with behavioral health. Always filter explicitly to behavioral health, substance use, psychiatric, residential/PRTF, crisis, hospital, and FQHC types.
  - **Ethical access**: never bypass CAPTCHAs, Cloudflare Turnstile, login walls, or anti-bot challenges. Leave blocked jurisdictions as `PortalLookupOnly` / `BulkDownloadOnly`.
- **Nationwide pacing**: when running parallel regional waves across 50+ states, isolate `--out` and `--cache-dir` per wave and run CMS NPPES single-stream if the NPPES API returns `403` rate-limit responses; always run `rebuild` and `cargo run --manifest-path applets/recovery/Cargo.toml -p recovery-cli -- check` afterward.
- `outreach-plan` / `outreach-ingest`: identify high-priority facilities with missing policies and public admissions emails, generate operator-reviewed outreach batches, and ingest verified replies into `data/recovery/overrides/<ST>.toml`.
- `set` (and `add-provider`, `rebuild`, `find`, `network`, `codes`): write verified facility overrides to `data/recovery/overrides/<ST>.toml` with `--evidence-url` and `--verify`, then rebuild the state shard and `index.json`.
- `stats`: print per-state and national enrichment coverage counts (`[--state ST]`).

## 3. Strict Clinical Credential Rules

Never merge or approximate credentials in parsers, LLM schemas, state-license matchers, or UI labels:

- `MD` != `DO` (`md-psychiatrist` != `do-psychiatrist`, `md-physician` != `do-physician`, `md-addiction` != `do-addiction`).
- `Psychiatrist` (MD/DO) != `PMHNP` / `NP` / `PA` (advanced practice clinicians are not physicians).
- `PhD` != `PsyD` (`phd-psychologist` != `psyd-psychologist`).
- Keep `LCSW`, `LPC/LMHC`, `LMFT`, `RN`, `LPN`, `addiction-counselor`, and `peer-support` distinct.
- Require location-aware disambiguation (ZIP > city > single active candidate) before attaching state provider licenses; never attach an unconfirmed namesake `disciplinary_flag`.

## 4. Mandatory Shard Integrity and Build Verification

Before committing any `recovery-index` code or `public/recovery/*.json` shard changes, verify every invariant below and include exact counts in `## Proof of Functionality`:

1. **Shard integrity checks** across all modified shards (run `cargo run --manifest-path applets/recovery/Cargo.toml -p recovery-cli -- check`):
   - `bad_ratings=0`: every rating is finite within `[1.0, 5.0]` with positive review/survey count where applicable.
   - `bad_urls=0`: every website, evidence, and verification URL is a valid `http://` or `https://` URL with zero `{placeholder}` templates.
   - `em_dashes=0`: zero Unicode em dashes (`U+2014`) in any shard JSON, TOML override, or Rust file.
   - No `zero_beds` bogus capacity values, no trailing `.0` float license IDs, and all `public/recovery/index.json` SHA-256 digests match the shards on disk.
2. **Rust, WASM32, and SSR gates** (inside `nix develop --command ...`):
   - `nix run .#format-check`
   - `(cd applets/recovery && cargo clippy -p recovery-index --features cli --all-targets -- -D warnings)`
   - `(cd applets/recovery && cargo clippy -p recovery-index --target wasm32-unknown-unknown -- -D warnings)`
   - `(cd applets/recovery && cargo test -p recovery-index --features cli && cargo test -p recovery-cli)`
   - `cargo check -p web --no-default-features --features hydrate --target wasm32-unknown-unknown`
   - `cargo test -p ui --features ssr`
