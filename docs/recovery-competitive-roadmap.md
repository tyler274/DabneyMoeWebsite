# Recovery Search Competitive Analysis and Roadmap

This document benchmarks `dabney.moe/tools/recovery` against the leading U.S. addiction and mental health treatment directories and defines the roadmap to make it the most trustworthy, transparent, and useful search engine for patients and families.

## 1. Competitive Landscape

| Capability | dabney.moe (`/tools/recovery`) | FindTreatment.gov (SAMHSA) | Shatterproof ATLAS | Recovery.com | Psychology Today | StartYourRecovery.org |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **Coverage** | All 55 U.S. states & territories (`19,380` facilities) | Nationwide federal directory | Select partnered states | Global commercial directory | Large paid provider directory | Nationwide curated directory |
| **Zero Tracking / On-Device Search** | **Yes** (100% client-side WASM; zero search or GPS leaves device) | Server-side search | Server-side search | Commercial analytics | Commercial analytics | Web analytics |
| **Zero Lead-Gen Call Centers** | **Yes** (direct verified facility phone & website only) | Yes | Yes | Direct links (commercial tiers) | Direct therapist messaging | Educational hub |
| **Search Intelligence** | **Hybrid BM25 + 128-d Vector RRF** + typo tolerance (`< 3ms` in browser) | Basic keyword + filters | Guided survey + filters | Keyword + deep filters | Keyword + filters | Basic filters |
| **Clinical Licensure Precision** | **Strict separation** (`MD != DO`, `Psychiatrist != PMHNP/NP/PA`, `PhD != PsyD`) | Coarse service codes | Credentialed staff indicator | Self-reported bios | Self-reported bios | General summaries |
| **Shared / Visiting Staff Network** | **Yes** (`9,441` cross-facility clinicians mapped across 51 jurisdictions) | No | No | No | No | No |
| **CMS Quality & Psych Safety** | **Yes** (Care Compare Overall, HCAHPS, IPFQR restraint/seclusion/30d follow-up) | No | Insurance claims + surveys | No | No | No |
| **Day-to-Day Policies** | **Yes** (phones/laptops, blackout days, visitation, passes, MAT, pets, food, outside items) | Smoking/vaping only | MAT + core clinical principles | Selected amenities | Rare | General |
| **Side-by-Side Comparison** | **Planned / Building** (up to 4 facilities + Policy Transparency Score) | No | Yes (quality metrics) | Limited | No | No |
| **Direct Email Policy Verification** | **Planned / Building** (operator-reviewed outreach + reply ingestion into verified overrides) | Annual N-SUMHSS survey | Facility onboarding + claims | Internal research team | Self-edited | Pre-admission calls |

## 2. Biggest Patient Pain Points Competitors Miss

1. **Predatory lead-generation hotlines**: Many commercial directories route callers to call centers instead of the listed facility. `dabney.moe` surfaces only the direct facility phone number, address, and official state/CMS verification links.
2. **Hidden operational rules**: Patients and families frequently discover strict phone bans, multi-week communication blackouts, restricted visitation, or secret abstinence-only MAT bans only after admission.
3. **Credential and staffing opacity**: Marketing copy blurs "medical supervision" and "psychiatric care" without distinguishing an on-site MD/DO psychiatrist from a visiting PMHNP/NP/PA who rotates across six competing programs.
4. **Privacy anxiety during crisis**: Searching for detox or psychiatric care on ad-tech-heavy sites exposes sensitive medical intent. `dabney.moe` runs search, filtering, geolocation distance, and vector ranking strictly on-device.

## 3. Roadmap Priorities

### Priority 1 (Shipping Now)
- **Nationwide 55-jurisdiction enrichment**: complete SAMHSA, NPPES, CMS Care Compare / HCAHPS / IPFQR, state licensing, 8-subpage policy crawling, and shared-staff networks across all 50 states + DC + territories.
- **Policy Transparency Score & Side-by-Side Compare Drawer**: score each facility on disclosed operational policies (`0..8`) and let users compare up to 4 facilities side-by-side (policies, CMS quality, staffing model, licenses, direct phone).
- **Direct Facility Policy Outreach (`outreach-plan` / `outreach-ingest`)**: find residential/inpatient centers with unclear policies and public admissions emails, draft concise clarifying questions in `tp@dabney.moe` for operator review, and ingest verified replies into `data/recovery/overrides/<ST>.toml`.
- **Automated Weekly CI Refresh**: scheduled GitHub Actions workflow refreshing SAMHSA, CMS Care Compare / IPFQR, and Open Data state facility registries with automated integrity gating (`scripts/check_recovery_shards.py`).

### Priority 2 (Next)
- **Guided Needs & Care-Level Finder** (inspired by Shatterproof ATLAS / ASAM): a 30-second client-side questionnaire mapping acuity (detox, residential, PHP, IOP, outpatient, dual diagnosis, MAT) directly into pre-filled filters and hybrid search queries.
- **Insurance & Cost Transparency Badges**: distinguish Medicaid/Medicare/sliding-scale/free care clearly alongside verified out-of-network and cash-pay disclosures.
- **Automated Provider-Board Expansion**: expand live Open Data provider board syncs beyond the initial 8 states as states publish clean APIs or bulk CSVs (without bypassing CAPTCHAs).
