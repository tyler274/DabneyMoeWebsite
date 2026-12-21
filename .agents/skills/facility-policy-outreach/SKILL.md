---
name: facility-policy-outreach
description: Identify treatment facilities with unstated or unclear policies, draft concise clarifying emails from tp@dabney.moe with tracking tags, wait for operator approval before sending, and ingest email replies into verified TOML overrides.
---

# Facility Policy Outreach and Reply Ingestion

Use this skill when a facility's public website leaves critical patient/family policies unclear or unstated (electronic devices, blackout days, visitation, off-site passes, MAT, pets, food/dining, or outside items) and you want to verify them directly with the facility by email.

## 1. Safety and Consent Rules

- **Human-in-the-loop confirmation before sending external email.** Always generate drafts first (`gmail mutate create-draft`), show the recipient list, subject lines, and sample text, and wait for explicit operator confirmation before sending (`gmail mutate send-draft` or `gmail mutate send`).
- **Send from the project account**: prefix Gmail CLI commands with `AGY_ACCOUNT=tp@dabney.moe`.
- **Keep outreach respectful, low-volume, and non-spammy**:
  - Target only publicly listed admissions/intake/info email addresses published on the facility's own website (never scrape personal emails or send to `privacy@`, `noreply@`, `press@`, or generic form relays).
  - Never contact the same facility twice within 90 days (deduplicate against `data/recovery/outreach_log.json` and Sent mail).
  - Cap batches to small curated sets (5 to 15 facilities per review batch).
- **Zero em dashes (`U+2014`)** in subject lines, email bodies, TOML notes, and PR descriptions.
- **No PHI**: never include any personal patient details in outreach emails; every inquiry is a general public-directory policy verification request for `dabney.moe/tools/recovery`.

## 2. Step A: Generate Outreach Candidates and Drafts

1. Run the planner against cached facility pages (prioritizing residential/inpatient centers with missing high-impact policies):

```bash
nix develop --command cargo run --release --manifest-path applets/recovery/Cargo.toml -p recovery-index --features cli -- \
  outreach-plan --states CO,CA,TX --limit 10 --out-json /tmp/outreach_batch.json
```

2. Review every candidate's `stable_id`, `email`, and `missing_policies`.
3. Every email subject must carry a deterministic tracking tag so replies map cleanly back to the exact facility record:

```text
Quick policy verification for <Facility Name> on dabney.moe [Ref: <stable_id>]
```

4. Keep the email body under 120 words, asking ONLY numbered 1-line questions for the policies missing from the facility's public site (e.g., phone/laptop policy, initial blackout length in days, family visitation, MAT support, pets/service animals, food/dining).
5. Create Gmail drafts only (require explicit operator confirmation before any send action):

```bash
AGY_ACCOUNT=tp@dabney.moe gmail mutate create-draft \
  --to "admissions@example.org" \
  --subject "Quick policy verification for Example Center on dabney.moe [Ref: co-80202-example]" \
  --body-file /tmp/draft_body.txt
```

6. Present the draft summary table (facility, recipient email, missing policies, draft ID) to the operator and wait for explicit approval before sending.

## 3. Step B: Pull Answers from Gmail and Ingest Verified Overrides

1. Search the `tp@dabney.moe` inbox for facility replies matching our reference tag:

```bash
AGY_ACCOUNT=tp@dabney.moe gmail readonly read "subject:[Ref: -in:drafts -from:tp@dabney.moe" --max 20
```

2. Verify each reply came from an official facility domain or the contacted admissions address (never ingest spoofed/unrelated replies).
3. Save the extracted reply payloads (JSON with `facility_id`, `sender_email`, `received_date`, `reply_text`) and run `outreach-ingest`:

```bash
nix develop --command cargo run --release --manifest-path applets/recovery/Cargo.toml -p recovery-index --features cli -- \
  outreach-ingest --input /tmp/outreach_replies.json
```

4. `outreach-ingest` updates `data/recovery/overrides/<ST>.toml` with `verified = true`, `verified_at`, and concise factual notes (strictly grounded in the facility's reply, with zero guessing and zero em dashes), then rebuilds affected shards and `public/recovery/index.json`.
5. Run verification before opening a concise PR:
   - `nix develop --command cargo run --manifest-path applets/recovery/Cargo.toml -p recovery-cli -- check`
   - `nix run .#format-check`
   - `nix develop --command cargo test --manifest-path applets/recovery/Cargo.toml -p recovery-index --features cli`
   - `nix develop --command cargo test --manifest-path applets/recovery/Cargo.toml -p recovery-cli`
   - Include exact facility IDs updated and the check outputs in `## Proof of Functionality`.
