#!/usr/bin/env python3
"""Deterministic integrity gate and coverage summary for public/recovery/*.json."""

from __future__ import annotations

import hashlib
import json
import sys
from collections import Counter
from pathlib import Path


def main() -> int:
    root = Path(__file__).resolve().parent.parent / "public" / "recovery"
    index_path = root / "index.json"
    if not index_path.exists():
        print(f"ERROR: missing {index_path}", file=sys.stderr)
        return 1

    idx = json.loads(index_path.read_text(encoding="utf-8"))
    states = idx.get("states", [])
    if len(states) < 50:
        print(f"ERROR: expected >= 50 jurisdictions, found {len(states)}", file=sys.stderr)
        return 1

    tot = Counter()
    errors: list[str] = []

    for entry in states:
        st = entry["state"]
        shard_path = root / f"{st}.json"
        if not shard_path.exists():
            errors.append(f"{st}: missing shard file {shard_path}")
            continue
        raw = shard_path.read_bytes()
        digest = hashlib.sha256(raw).hexdigest()
        if digest != entry.get("sha256"):
            errors.append(f"{st}: sha256 mismatch (index={entry.get('sha256')} disk={digest})")
        cat = json.loads(raw.decode("utf-8"))
        facs = cat.get("facilities", [])
        if len(facs) != entry.get("facilities"):
            errors.append(
                f"{st}: facility count mismatch (index={entry.get('facilities')} disk={len(facs)})"
            )

        tot["states"] += 1
        tot["facilities"] += len(facs)
        tot["enriched"] += entry.get("enriched_facilities", 0)
        tot["network_providers"] += len(cat.get("staff_network", []))

        for fac in facs:
            fid = fac.get("id") or fac.get("name", "unknown")
            srcs = (fac.get("enrichment") or {}).get("sources", [])
            if "website" in srcs:
                tot["web"] += 1
            if "nppes" in srcs:
                tot["nppes"] += 1
            if fac.get("staff_licenses"):
                tot["staff_licenses"] += 1
            if fac.get("state_licenses"):
                tot["state_licenses"] += 1
                for lic in fac["state_licenses"]:
                    if lic.get("licensed_beds") == 0:
                        errors.append(f"{st}/{fid}: zero licensed_beds")
                    vurl = lic.get("verification_url")
                    if vurl and (not vurl.startswith(("https://", "http://")) or "{" in vurl):
                        errors.append(f"{st}/{fid}: invalid verification_url {vurl}")

            ls = fac.get("lifestyle") or {}
            for key in (
                "amenities",
                "food",
                "dietary",
                "electronics",
                "smoking",
                "vaping",
                "visitation",
                "offsite_passes",
                "mat_policy",
                "pet_policy",
                "admission_policy",
                "outside_items",
                "accreditations",
            ):
                if ls.get(key):
                    tot[key] += 1

            bdays = ls.get("blackout_days")
            if bdays is not None:
                tot["blackout_days"] += 1
                if not (1 <= int(bdays) <= 60):
                    errors.append(f"{st}/{fid}: out-of-range blackout_days={bdays}")

            if "\u2014" in (ls.get("notes") or ""):
                errors.append(f"{st}/{fid}: em dash in lifestyle.notes")

            rev = fac.get("reviews")
            if rev:
                tot["reviews"] += 1
                if rev.get("cms_facility_id"):
                    tot["cms_matched"] += 1
                if rev.get("cms_patient_survey_stars") is not None:
                    tot["cms_hcahps"] += 1
                if (
                    rev.get("ipfqr_followup_30d_pct") is not None
                    or rev.get("ipfqr_restraint_rate") is not None
                ):
                    tot["cms_ipfqr"] += 1
                rating = rev.get("rating")
                if rating is not None:
                    tot["schema_rating"] += 1
                    if not (1.0 <= float(rating) <= 5.0):
                        errors.append(f"{st}/{fid}: invalid review rating={rating}")
                if "\u2014" in (rev.get("summary") or ""):
                    errors.append(f"{st}/{fid}: em dash in reviews.summary")
                for src in rev.get("sources", []):
                    u = src.get("url")
                    if u and (not u.startswith(("https://", "http://")) or "{" in u):
                        errors.append(f"{st}/{fid}: invalid review url {u}")

    print(
        f"recovery shards checked: {tot['states']} states, {tot['facilities']} facilities "
        f"({tot['enriched']} enriched, {tot['web']} web, {tot['nppes']} nppes, "
        f"{tot['reviews']} reviews, {tot['cms_matched']} CMS, {tot['network_providers']} network)"
    )
    if errors:
        for err in errors[:25]:
            print(f"ERROR: {err}", file=sys.stderr)
        print(f"FAILED with {len(errors)} integrity error(s).", file=sys.stderr)
        return 1

    print("OK: sha_mismatch=0 bad_ratings=0 bad_blackout=0 bad_urls=0 zero_beds=0 em_dashes=0")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
