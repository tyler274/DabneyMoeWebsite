//! Deterministic integrity gate and coverage summary CLI for `public/recovery/*.json`.
//!
//! Replaces `scripts/check_recovery_shards.py` with full parity on SHA-256 checks,
//! facility count checks, URL hygiene, licensed-bed validation, blackout-day bounds,
//! review rating bounds, and zero-em-dash checks.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

const EM_DASH: char = '\u{2014}';

const LIFESTYLE_KEYS: &[&str] = &[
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
];

#[derive(Debug, Parser)]
#[command(
    name = "recovery-cli",
    about = "Integrity gate and coverage summary CLI for public/recovery/*.json shards"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Verify shard SHA-256 digests, facility counts, schema bounds, URLs, and em-dash hygiene.
    Check(CheckArgs),
}

#[derive(Debug, Args, Clone)]
struct CheckArgs {
    /// Directory containing `index.json` and `<ST>.json` state shards.
    #[arg(long, default_value = "public/recovery")]
    dir: PathBuf,

    /// Minimum number of jurisdictions required in `index.json`.
    #[arg(long, default_value_t = 50)]
    min_states: usize,

    /// Emit machine-readable JSON instead of human-readable summary lines.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Default, Serialize, PartialEq, Eq)]
struct CheckReport {
    states: usize,
    facilities: usize,
    enriched: usize,
    web: usize,
    nppes: usize,
    staff_licenses: usize,
    state_licenses: usize,
    reviews: usize,
    cms_matched: usize,
    cms_hcahps: usize,
    cms_ipfqr: usize,
    schema_rating: usize,
    network_providers: usize,
    blackout_days: usize,
    lifestyle_counts: BTreeMap<String, usize>,
    sha_mismatch: usize,
    bad_ratings: usize,
    bad_blackout: usize,
    bad_urls: usize,
    zero_beds: usize,
    em_dashes: usize,
    errors: Vec<String>,
}

impl CheckReport {
    fn summary_line(&self) -> String {
        format!(
            "recovery shards checked: {} states, {} facilities ({} enriched, {} web, {} nppes, {} reviews, {} CMS, {} network)",
            self.states,
            self.facilities,
            self.enriched,
            self.web,
            self.nppes,
            self.reviews,
            self.cms_matched,
            self.network_providers
        )
    }

    fn ok_line(&self) -> String {
        format!(
            "OK: sha_mismatch={} bad_ratings={} bad_blackout={} bad_urls={} zero_beds={} em_dashes={}",
            self.sha_mismatch,
            self.bad_ratings,
            self.bad_blackout,
            self.bad_urls,
            self.zero_beds,
            self.em_dashes
        )
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn is_valid_http_url(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://")) && !url.contains('{')
}

fn json_truthy(val: &Value) -> bool {
    match val {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|v| v != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn json_as_usize(val: Option<&Value>) -> usize {
    val.and_then(Value::as_u64).unwrap_or(0) as usize
}

fn check_shards(dir: &Path, min_states: usize) -> Result<CheckReport, String> {
    let index_path = dir.join("index.json");
    if !index_path.exists() {
        return Err(format!("missing {}", index_path.display()));
    }

    let index_text = fs::read_to_string(&index_path)
        .map_err(|err| format!("failed to read {}: {err}", index_path.display()))?;
    let idx: Value = serde_json::from_str(&index_text)
        .map_err(|err| format!("invalid JSON in {}: {err}", index_path.display()))?;

    let states = idx
        .get("states")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("missing `states` array in {}", index_path.display()))?;

    if states.len() < min_states {
        return Err(format!(
            "expected >= {min_states} jurisdictions, found {}",
            states.len()
        ));
    }

    let mut report = CheckReport::default();

    for entry in states {
        let Some(st) = entry.get("state").and_then(Value::as_str) else {
            report
                .errors
                .push("index entry missing `state`".to_string());
            continue;
        };

        let shard_path = dir.join(format!("{st}.json"));
        if !shard_path.exists() {
            report
                .errors
                .push(format!("{st}: missing shard file {}", shard_path.display()));
            continue;
        }

        let raw = fs::read(&shard_path)
            .map_err(|err| format!("failed to read {}: {err}", shard_path.display()))?;
        let digest = sha256_hex(&raw);
        let expected_sha = entry.get("sha256").and_then(Value::as_str);
        if expected_sha != Some(digest.as_str()) {
            report.sha_mismatch += 1;
            report.errors.push(format!(
                "{st}: sha256 mismatch (index={} disk={digest})",
                expected_sha.unwrap_or("<missing>")
            ));
        }

        let cat: Value = serde_json::from_slice(&raw)
            .map_err(|err| format!("invalid JSON in {}: {err}", shard_path.display()))?;
        let facs = cat
            .get("facilities")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        let expected_count = entry.get("facilities").and_then(Value::as_u64);
        if expected_count != Some(facs.len() as u64) {
            report.errors.push(format!(
                "{st}: facility count mismatch (index={} disk={})",
                expected_count.map_or_else(|| "<missing>".to_string(), |v| v.to_string()),
                facs.len()
            ));
        }

        report.states += 1;
        report.facilities += facs.len();
        report.enriched += json_as_usize(entry.get("enriched_facilities"));
        report.network_providers += cat
            .get("staff_network")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);

        for fac in facs {
            let fid = fac
                .get("id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .or_else(|| fac.get("name").and_then(Value::as_str))
                .unwrap_or("unknown");

            if let Some(srcs) = fac
                .get("enrichment")
                .and_then(|e| e.get("sources"))
                .and_then(Value::as_array)
            {
                if srcs.iter().any(|s| s.as_str() == Some("website")) {
                    report.web += 1;
                }
                if srcs.iter().any(|s| s.as_str() == Some("nppes")) {
                    report.nppes += 1;
                }
            }

            if fac.get("staff_licenses").is_some_and(json_truthy) {
                report.staff_licenses += 1;
            }

            if let Some(state_lics) = fac.get("state_licenses").and_then(Value::as_array) {
                if !state_lics.is_empty() {
                    report.state_licenses += 1;
                    for lic in state_lics {
                        if lic.get("licensed_beds").and_then(Value::as_u64) == Some(0) {
                            report.zero_beds += 1;
                            report
                                .errors
                                .push(format!("{st}/{fid}: zero licensed_beds"));
                        }
                        if let Some(vurl) = lic
                            .get("verification_url")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                        {
                            if !is_valid_http_url(vurl) {
                                report.bad_urls += 1;
                                report
                                    .errors
                                    .push(format!("{st}/{fid}: invalid verification_url {vurl}"));
                            }
                        }
                    }
                }
            }

            if let Some(ls) = fac.get("lifestyle").and_then(Value::as_object) {
                for key in LIFESTYLE_KEYS {
                    if ls.get(*key).is_some_and(json_truthy) {
                        *report
                            .lifestyle_counts
                            .entry((*key).to_string())
                            .or_insert(0) += 1;
                    }
                }

                if let Some(bdays) = ls.get("blackout_days").filter(|v| !v.is_null()) {
                    report.blackout_days += 1;
                    match bdays.as_i64().or_else(|| bdays.as_f64().map(|f| f as i64)) {
                        Some(v) if (1..=60).contains(&v) => {}
                        _ => {
                            report.bad_blackout += 1;
                            report
                                .errors
                                .push(format!("{st}/{fid}: out-of-range blackout_days={bdays}"));
                        }
                    }
                }

                if ls
                    .get("notes")
                    .and_then(Value::as_str)
                    .is_some_and(|s| s.contains(EM_DASH))
                {
                    report.em_dashes += 1;
                    report
                        .errors
                        .push(format!("{st}/{fid}: em dash in lifestyle.notes"));
                }
            }

            if let Some(rev) = fac.get("reviews").and_then(Value::as_object) {
                report.reviews += 1;
                if rev.get("cms_facility_id").is_some_and(json_truthy) {
                    report.cms_matched += 1;
                }
                if rev
                    .get("cms_patient_survey_stars")
                    .is_some_and(|v| !v.is_null())
                {
                    report.cms_hcahps += 1;
                }
                if rev
                    .get("ipfqr_followup_30d_pct")
                    .is_some_and(|v| !v.is_null())
                    || rev
                        .get("ipfqr_restraint_rate")
                        .is_some_and(|v| !v.is_null())
                {
                    report.cms_ipfqr += 1;
                }

                if let Some(rating) = rev.get("rating").filter(|v| !v.is_null()) {
                    report.schema_rating += 1;
                    match rating.as_f64() {
                        Some(r) if (1.0..=5.0).contains(&r) => {}
                        _ => {
                            report.bad_ratings += 1;
                            report
                                .errors
                                .push(format!("{st}/{fid}: invalid review rating={rating}"));
                        }
                    }
                }

                if rev
                    .get("summary")
                    .and_then(Value::as_str)
                    .is_some_and(|s| s.contains(EM_DASH))
                {
                    report.em_dashes += 1;
                    report
                        .errors
                        .push(format!("{st}/{fid}: em dash in reviews.summary"));
                }

                if let Some(sources) = rev.get("sources").and_then(Value::as_array) {
                    for src in sources {
                        if let Some(u) = src
                            .get("url")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                        {
                            if !is_valid_http_url(u) {
                                report.bad_urls += 1;
                                report
                                    .errors
                                    .push(format!("{st}/{fid}: invalid review url {u}"));
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(report)
}

fn run_check(args: CheckArgs) -> ExitCode {
    let report = match check_shards(&args.dir, args.min_states) {
        Ok(report) => report,
        Err(err) => {
            eprintln!("ERROR: {err}");
            return ExitCode::FAILURE;
        }
    };

    if args.json {
        match serde_json::to_string_pretty(&report) {
            Ok(text) => println!("{text}"),
            Err(err) => {
                eprintln!("ERROR: failed to serialize JSON report: {err}");
                return ExitCode::FAILURE;
            }
        }
        return if report.errors.is_empty() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }

    println!("{}", report.summary_line());
    if !report.errors.is_empty() {
        for err in report.errors.iter().take(25) {
            eprintln!("ERROR: {err}");
        }
        eprintln!("FAILED with {} integrity error(s).", report.errors.len());
        return ExitCode::FAILURE;
    }

    println!("{}", report.ok_line());
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let args = match cli.command {
        Some(Commands::Check(args)) => args,
        None => CheckArgs {
            dir: PathBuf::from("public/recovery"),
            min_states: 50,
            json: false,
        },
    };
    run_check(args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "recovery-cli-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        path
    }

    fn write_fixture(dir: &Path, state: &str, shard: &Value, override_sha: Option<&str>) {
        let bytes = serde_json::to_vec(shard).expect("serialize shard");
        let digest = sha256_hex(&bytes);
        fs::write(dir.join(format!("{state}.json")), &bytes).expect("write shard");
        let count = shard["facilities"].as_array().map_or(0, Vec::len);
        let idx = json!({
            "states": [{
                "state": state,
                "sha256": override_sha.unwrap_or(&digest),
                "facilities": count,
                "enriched_facilities": count,
            }]
        });
        fs::write(
            dir.join("index.json"),
            serde_json::to_vec(&idx).expect("serialize index"),
        )
        .expect("write index");
    }

    #[test]
    fn cli_parses_check_subcommand_flags() {
        let cli = Cli::try_parse_from([
            "recovery-cli",
            "check",
            "--dir",
            "/tmp/shards",
            "--min-states",
            "1",
            "--json",
        ])
        .expect("parse");
        match cli.command {
            Some(Commands::Check(args)) => {
                assert_eq!(args.dir, PathBuf::from("/tmp/shards"));
                assert_eq!(args.min_states, 1);
                assert!(args.json);
            }
            None => panic!("expected Check subcommand"),
        }
    }

    #[test]
    fn valid_shard_passes_all_checks() {
        let dir = temp_dir("valid");
        let shard = json!({
            "state": "CO",
            "facilities": [{
                "id": "co-1",
                "name": "Example Center",
                "enrichment": {"sources": ["website", "nppes"]},
                "staff_licenses": ["md-psychiatrist"],
                "state_licenses": [{"licensed_beds": 24, "verification_url": "https://example.org/license"}],
                "lifestyle": {"amenities": ["pool"], "blackout_days": 7, "notes": "Clean note without forbidden dash."},
                "reviews": {
                    "cms_facility_id": "123456",
                    "cms_patient_survey_stars": 4,
                    "ipfqr_followup_30d_pct": 62.5,
                    "rating": 4.5,
                    "summary": "Positive feedback.",
                    "sources": [{"url": "https://example.org/reviews"}]
                }
            }],
            "staff_network": [{"id": "net-1"}]
        });
        write_fixture(&dir, "CO", &shard, None);

        let report = check_shards(&dir, 1).expect("check ok");
        assert!(report.errors.is_empty());
        assert_eq!(report.states, 1);
        assert_eq!(report.facilities, 1);
        assert_eq!(report.enriched, 1);
        assert_eq!(report.web, 1);
        assert_eq!(report.nppes, 1);
        assert_eq!(report.staff_licenses, 1);
        assert_eq!(report.state_licenses, 1);
        assert_eq!(report.reviews, 1);
        assert_eq!(report.cms_matched, 1);
        assert_eq!(report.cms_hcahps, 1);
        assert_eq!(report.cms_ipfqr, 1);
        assert_eq!(report.schema_rating, 1);
        assert_eq!(report.network_providers, 1);
        assert_eq!(report.blackout_days, 1);
        assert_eq!(report.lifestyle_counts.get("amenities"), Some(&1));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_sha_beds_url_blackout_rating_and_em_dash_errors() {
        let dir = temp_dir("errors");
        let bad_note = format!("bad {EM_DASH} note");
        let bad_summary = format!("bad {EM_DASH} summary");
        let shard = json!({
            "state": "AZ",
            "facilities": [{
                "id": "az-1",
                "name": "Bad Center",
                "state_licenses": [{"licensed_beds": 0, "verification_url": "https://example.org/{id}"}],
                "lifestyle": {"blackout_days": 90, "notes": bad_note},
                "reviews": {
                    "rating": 5.5,
                    "summary": bad_summary,
                    "sources": [{"url": "ftp://example.org/bad"}]
                }
            }],
            "staff_network": []
        });
        write_fixture(&dir, "AZ", &shard, Some("deadbeef"));

        let report = check_shards(&dir, 1).expect("report produced");
        assert_eq!(report.sha_mismatch, 1);
        assert_eq!(report.zero_beds, 1);
        assert_eq!(report.bad_urls, 2);
        assert_eq!(report.bad_blackout, 1);
        assert_eq!(report.bad_ratings, 1);
        assert_eq!(report.em_dashes, 2);
        assert_eq!(report.errors.len(), 8);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn enforces_min_states_and_missing_shard() {
        let dir = temp_dir("min");
        let idx = json!({
            "states": [{"state": "CO", "sha256": "abc", "facilities": 0}]
        });
        fs::write(
            dir.join("index.json"),
            serde_json::to_vec(&idx).expect("serialize"),
        )
        .expect("write");

        assert!(check_shards(&dir, 50).is_err());
        let report = check_shards(&dir, 1).expect("report");
        assert_eq!(report.errors.len(), 1);
        assert!(report.errors[0].contains("missing shard file"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn validates_repo_public_recovery_shards() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../public/recovery");
        let report = check_shards(&dir, 50).expect("repo recovery shards valid");
        assert!(
            report.errors.is_empty(),
            "unexpected shard errors: {:?}",
            report.errors
        );
        assert!(report.states >= 50);
    }
}
