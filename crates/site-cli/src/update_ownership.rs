//! Deterministic, zero-extra-dependency Git blame ownership report generator.
//!
//! 1:1 Rust port of the legacy `scripts/update-ownership.py` tool.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

use serde::{Deserialize, Serialize};
use serde_json::Value;

const SCHEMA_VERSION: u32 = 1;
const EMPTY_TREE_SHA: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
const DEFAULT_OUTPUT_REL: &str = "crates/ui/data/ownership-metrics.json";

const EXCLUDED_UPSTREAM_PREFIXES: &[&str] = &["crates/mobile-wire/", "crates/duet-wire/"];

const RECLAIMED_CLEAN_ROOM_AREAS: &[&str] = &[
    "crates/boundaries",
    "crates/agent-skills",
    "crates/extension-popup",
    "crates/ui",
    "crates/ui-gallery",
    "crates/harness",
    "crates/clinical-library",
    "crates/patient-bank",
    "crates/public-site",
    "crates/gmail",
    "patients/",
    "intent/",
    "verification/",
    "nix/",
];

const PRE_RECLAMATION_DEV_SOURCE_LINES: u64 = 122_840;
const PRE_RECLAMATION_ELIJAH_SOURCE_LINES: u64 = 14_865;

const FORBIDDEN_OUTPUT_TOKENS: &[(&str, &str)] = &[
    ("co", "da"),
    ("du", "et"),
    ("cho", "rds"),
    ("hoyo", "verse"),
];

#[derive(Debug, clap::Args)]
pub struct Args {
    /// Path to the website Git repository (default: current Git repo root).
    #[arg(long)]
    pub repo: Option<PathBuf>,
    /// Website Git revision to audit.
    #[arg(long, default_value = "HEAD")]
    pub rev: String,
    /// Output JSON file path.
    #[arg(long, default_value = DEFAULT_OUTPUT_REL)]
    pub output: PathBuf,
    /// Local path to the standalone dabney-moe Git repository (read-only).
    #[arg(long)]
    pub upstream_repo: Option<PathBuf>,
    /// Upstream Git revision to audit.
    #[arg(long, default_value = "HEAD")]
    pub upstream_rev: String,
    /// Remote Git URL for upstream workspace (default: OWNERSHIP_UPSTREAM_REPO_URL env var).
    #[arg(long)]
    pub upstream_url: Option<String>,
    /// Keep cached upstream metrics from existing output JSON if upstream is not reachable.
    #[arg(long)]
    pub allow_offline: bool,
    /// Verify output JSON is up to date without modifying it (exit 1 on drift).
    #[arg(long)]
    pub check: bool,
    /// Thread pool size for parallel git blame.
    #[arg(long)]
    pub workers: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OwnershipReport {
    pub schema_version: u32,
    pub generated_at: String,
    pub website: WebsiteSection,
    pub upstream: UpstreamSection,
    pub before_after: Vec<BeforeAfterRow>,
    pub replacement_ledger: Vec<Value>,
    pub total_bundles: u64,
    pub rea_evidence: Vec<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebsiteSection {
    pub repo: String,
    pub revision: String,
    pub short_revision: String,
    pub commit_timestamp: String,
    pub total_files: usize,
    pub total_lines: u64,
    pub tyler_lines: u64,
    pub tyler_pct: f64,
    pub external_lines: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthorBar {
    pub author: String,
    pub label: String,
    pub detail: String,
    pub source_lines: u64,
    pub patients_lines: u64,
    pub combined_lines: u64,
    pub pct: f64,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TierRow {
    pub key: String,
    pub label: String,
    pub count: usize,
    pub examples: String,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpstreamSection {
    pub name: String,
    pub revision: String,
    pub short_revision: String,
    pub commit_timestamp: String,
    pub source_files: usize,
    pub source_lines: u64,
    pub source_tyler_lines: u64,
    pub source_tyler_pct: f64,
    pub source_provenance_adjusted_pct: f64,
    pub patients_files: usize,
    pub patients_lines: u64,
    pub patients_tyler_lines: u64,
    pub combined_files: usize,
    pub combined_lines: u64,
    pub combined_tyler_lines: u64,
    pub combined_tyler_pct: f64,
    pub authors: Vec<AuthorBar>,
    pub tiers: Vec<TierRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeforeAfterRow {
    pub label: String,
    pub before_pct: f64,
    pub after_pct: f64,
    pub note: String,
}

#[derive(Debug, Clone, Copy, Default)]
struct AuthorCounts {
    tyler: u64,
    dev: u64,
    elijah: u64,
    other: u64,
}

impl AuthorCounts {
    fn add_author(&mut self, author: Author) {
        match author {
            Author::Tyler => self.tyler += 1,
            Author::Dev => self.dev += 1,
            Author::Elijah => self.elijah += 1,
            Author::Other => self.other += 1,
        }
    }

    fn merge(&mut self, other: &AuthorCounts) {
        self.tyler += other.tyler;
        self.dev += other.dev;
        self.elijah += other.elijah;
        self.other += other.other;
    }

    fn total(&self) -> u64 {
        self.tyler + self.dev + self.elijah + self.other
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Author {
    Tyler,
    Dev,
    Elijah,
    Other,
}

fn default_replacement_ledger() -> Vec<Value> {
    vec![
        serde_json::json!({
            "category": "Embedded clinical API",
            "removed": "Imported 7-crate vendor slice (36.3% external lines, incl. 78.4% in harness)",
            "replacement": "Clean-room applets/curie/crates/clinical-workspace + crates/web/src/clinical_proxy.rs",
            "owner": "100% @tyler274 (MIT)"
        }),
        serde_json::json!({
            "category": "Static clinical demo & synthetic data",
            "removed": "Pre-built static export & imported synthetic patient fixtures",
            "replacement": "Clean-room Leptos /clinical & /clinical/physician + 4 freshly authored synthetic patients",
            "owner": "100% @tyler274 (MIT)"
        }),
    ]
}

fn run_git(repo: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .map_err(|e| format!("failed to spawn git: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(format!(
            "git {} failed in {}: {err}",
            args.join(" "),
            repo.display()
        ));
    }
    Ok(out.stdout)
}

fn detect_repo_root() -> PathBuf {
    Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| PathBuf::from(s.trim()))
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

/// Convert Unix epoch seconds to UTC RFC3339 `%Y-%m-%dT%H:%M:%SZ` (Hinnant algorithm).
pub fn format_utc_timestamp(unix_ts: i64) -> String {
    let days = unix_ts.div_euclid(86_400);
    let secs_of_day = unix_ts.rem_euclid(86_400);
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Parse UTC RFC3339 `%Y-%m-%dT%H:%M:%SZ` back into Unix epoch seconds.
pub fn parse_utc_timestamp(value: &str) -> Option<i64> {
    let s = value.strip_suffix('Z')?;
    let (date, time) = s.split_once('T')?;
    let mut dp = date.split('-');
    let year: i64 = dp.next()?.parse().ok()?;
    let month: u32 = dp.next()?.parse().ok()?;
    let day: u32 = dp.next()?.parse().ok()?;
    if dp.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut tp = time.split(':');
    let hour: i64 = tp.next()?.parse().ok()?;
    let min: i64 = tp.next()?.parse().ok()?;
    let sec: i64 = tp.next()?.parse().ok()?;
    if tp.next().is_some() || hour >= 24 || min >= 60 || sec >= 60 {
        return None;
    }
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if month > 2 {
        i64::from(month) - 3
    } else {
        i64::from(month) + 9
    };
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hour * 3_600 + min * 60 + sec)
}

fn format_with_commas(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len + len / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

fn round_pct(numerator: u64, denominator: u64) -> f64 {
    if denominator == 0 {
        return 0.0;
    }
    let pct = ((100.0 * numerator as f64) / denominator as f64).clamp(0.0, 100.0);
    (pct * 10.0).round() / 10.0
}

fn classify_author(name: &str, email: &str) -> Author {
    let norm_name = name.trim().to_ascii_lowercase();
    let norm_email = email
        .trim()
        .to_ascii_lowercase()
        .trim_matches(|c| c == '<' || c == '>')
        .to_owned();
    if norm_name.contains("tyler")
        || norm_email.contains("tyler274")
        || norm_email.contains("tyler")
    {
        return Author::Tyler;
    }
    if norm_name.contains("dev patale") || norm_email.contains("republicd25") {
        return Author::Dev;
    }
    if norm_name.contains("elijah")
        || norm_name.contains("gwynn")
        || norm_email.contains("egwynn")
        || norm_email.starts_with("eli@")
    {
        return Author::Elijah;
    }
    Author::Other
}

fn area_for_path(path: &str) -> String {
    let mut parts = path.split('/');
    let first = parts.next().unwrap_or("");
    if first == "crates" {
        if let Some(second) = parts.next() {
            return format!("crates/{second}");
        }
    }
    if !path.contains('/') {
        return "<root>".to_owned();
    }
    format!("{first}/")
}

fn format_area_label(area: &str) -> String {
    if let Some(rest) = area.strip_prefix("crates/") {
        rest.to_owned()
    } else if area == "<root>" {
        "root configs".to_owned()
    } else {
        area.to_owned()
    }
}

fn summarize_tier_examples(areas: &[(String, u64)], max_items: usize) -> String {
    if areas.is_empty() {
        return "None".to_owned();
    }
    let mut ordered = areas.to_vec();
    ordered.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let shown: Vec<String> = ordered
        .iter()
        .take(max_items)
        .map(|(a, _)| format_area_label(a))
        .collect();
    let remaining = ordered.len().saturating_sub(shown.len());
    if remaining > 0 {
        format!("{}, +{remaining} more", shown.join(", "))
    } else {
        shown.join(", ")
    }
}

fn git_commit_metadata(repo: &Path, rev: &str) -> Result<(String, String, i64), String> {
    let target = format!("{rev}^{{commit}}");
    let full = String::from_utf8_lossy(&run_git(repo, &["rev-parse", &target])?)
        .trim()
        .to_owned();
    let short = String::from_utf8_lossy(&run_git(repo, &["rev-parse", "--short", &full])?)
        .trim()
        .to_owned();
    let ts_str = String::from_utf8_lossy(&run_git(repo, &["show", "-s", "--format=%ct", &full])?)
        .trim()
        .to_owned();
    let ts = ts_str
        .parse::<i64>()
        .map_err(|_| format!("invalid commit timestamp {ts_str:?}"))?;
    Ok((full, short, ts))
}

fn resolve_effective_website_rev(
    repo: &Path,
    requested_rev: &str,
    exclude_relpath: Option<&str>,
) -> Result<String, String> {
    let target = format!("{requested_rev}^{{commit}}");
    let full = String::from_utf8_lossy(&run_git(repo, &["rev-parse", &target])?)
        .trim()
        .to_owned();
    let Some(excl) = exclude_relpath else {
        return Ok(full);
    };
    let excl_spec = format!(":(exclude){excl}");
    let out = run_git(
        repo,
        &[
            "log",
            "-n",
            "1",
            "--format=%H",
            &full,
            "--",
            ".",
            &excl_spec,
        ],
    )?;
    let resolved = String::from_utf8_lossy(&out).trim().to_owned();
    Ok(if resolved.is_empty() { full } else { resolved })
}

fn list_text_files(repo: &Path, rev: &str) -> Result<Vec<String>, String> {
    let tree = run_git(repo, &["ls-tree", "-r", "-z", rev])?;
    let mut blobs = BTreeSet::new();
    for entry in tree.split(|&b| b == 0) {
        if entry.is_empty() {
            continue;
        }
        let Some(tab) = entry.iter().position(|&b| b == b'\t') else {
            continue;
        };
        let meta = &entry[..tab];
        let mode = meta.split(|&b| b == b' ').next().unwrap_or(&[]);
        if mode == b"160000" {
            continue;
        }
        blobs.insert(String::from_utf8_lossy(&entry[tab + 1..]).into_owned());
    }

    let numstat = run_git(repo, &["diff", "--numstat", "-z", EMPTY_TREE_SHA, rev])?;
    let mut files = Vec::new();
    for entry in numstat.split(|&b| b == 0) {
        if entry.is_empty() {
            continue;
        }
        let mut parts = entry.splitn(3, |&b| b == b'\t');
        let (Some(added), Some(deleted), Some(path_bytes)) =
            (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if added == b"-" && deleted == b"-" {
            continue;
        }
        let path = String::from_utf8_lossy(path_bytes).into_owned();
        if blobs.contains(&path) {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn blame_file(repo: &Path, rev: &str, path: &str) -> Result<AuthorCounts, String> {
    let out = run_git(repo, &["blame", "--line-porcelain", rev, "--", path])?;
    let mut counts = AuthorCounts::default();
    let mut cur_author = String::new();
    let mut cur_email = String::new();
    for line in out.split(|&b| b == b'\n') {
        if let Some(rest) = line.strip_prefix(b"author ") {
            cur_author = String::from_utf8_lossy(rest).into_owned();
        } else if let Some(rest) = line.strip_prefix(b"author-mail ") {
            cur_email = String::from_utf8_lossy(rest).into_owned();
        } else if line.starts_with(b"\t") {
            counts.add_author(classify_author(&cur_author, &cur_email));
        }
    }
    Ok(counts)
}

type BlameAudit = (
    usize,
    BTreeMap<String, AuthorCounts>,
    BTreeMap<String, usize>,
);

fn audit_repo_blame(
    repo: &Path,
    rev: &str,
    workers: usize,
    exclude_paths: &BTreeSet<String>,
    exclude_prefixes: &[&str],
) -> Result<BlameAudit, String> {
    let files: Vec<String> = list_text_files(repo, rev)?
        .into_iter()
        .filter(|p| {
            !exclude_paths.contains(p) && !exclude_prefixes.iter().any(|pref| p.starts_with(pref))
        })
        .collect();

    let n_workers = workers.max(1).min(files.len().max(1));
    let chunk_size = files.len().div_ceil(n_workers);

    let mut per_area_counts: BTreeMap<String, AuthorCounts> = BTreeMap::new();
    let mut per_area_files: BTreeMap<String, usize> = BTreeMap::new();

    if !files.is_empty() {
        let partial: Vec<Result<Vec<(String, AuthorCounts)>, String>> = thread::scope(|s| {
            let handles: Vec<_> = files
                .chunks(chunk_size)
                .map(|chunk| {
                    s.spawn(move || {
                        let mut local = Vec::with_capacity(chunk.len());
                        for path in chunk {
                            let c = blame_file(repo, rev, path)?;
                            local.push((area_for_path(path), c));
                        }
                        Ok(local)
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        for res in partial {
            for (area, counts) in res? {
                per_area_counts
                    .entry(area.clone())
                    .or_default()
                    .merge(&counts);
                *per_area_files.entry(area).or_default() += 1;
            }
        }
    }

    Ok((files.len(), per_area_counts, per_area_files))
}

fn build_website_section(
    repo: &Path,
    requested_rev: &str,
    exclude_relpath: Option<&str>,
    workers: usize,
) -> Result<(WebsiteSection, i64), String> {
    let effective_rev = resolve_effective_website_rev(repo, requested_rev, exclude_relpath)?;
    let (full_rev, short_rev, commit_ts) = git_commit_metadata(repo, &effective_rev)?;
    let mut exclude_paths = BTreeSet::new();
    if let Some(rel) = exclude_relpath {
        exclude_paths.insert(rel.to_owned());
    }
    let (total_files, area_counts, _) =
        audit_repo_blame(repo, &full_rev, workers, &exclude_paths, &[])?;
    let mut totals = AuthorCounts::default();
    for c in area_counts.values() {
        totals.merge(c);
    }
    let total_lines = totals.total();
    let tyler_lines = totals.tyler;
    let external_lines = total_lines.saturating_sub(tyler_lines);
    let tyler_pct = if total_lines > 0 {
        round_pct(tyler_lines, total_lines)
    } else {
        100.0
    };
    Ok((
        WebsiteSection {
            repo: "DabneyMoeWebsite".to_owned(),
            revision: full_rev,
            short_revision: short_rev,
            commit_timestamp: format_utc_timestamp(commit_ts),
            total_files,
            total_lines,
            tyler_lines,
            tyler_pct,
            external_lines,
        },
        commit_ts,
    ))
}

fn build_upstream_section(
    repo: &Path,
    rev: &str,
    workers: usize,
) -> Result<(UpstreamSection, i64), String> {
    let (full_rev, short_rev, commit_ts) = git_commit_metadata(repo, rev)?;
    let empty_excl = BTreeSet::new();
    let (_, area_counts, area_file_counts) = audit_repo_blame(
        repo,
        &full_rev,
        workers,
        &empty_excl,
        EXCLUDED_UPSTREAM_PREFIXES,
    )?;

    let mut source_totals = AuthorCounts::default();
    let mut patients_totals = AuthorCounts::default();
    let mut source_files = 0usize;
    let mut patients_files = 0usize;

    for (area, counts) in &area_counts {
        if area == "patients/" {
            patients_totals.merge(counts);
            patients_files += area_file_counts.get(area).copied().unwrap_or(0);
        } else {
            source_totals.merge(counts);
            source_files += area_file_counts.get(area).copied().unwrap_or(0);
        }
    }

    let source_lines = source_totals.total();
    let source_tyler_lines = source_totals.tyler;
    let source_tyler_pct = round_pct(source_tyler_lines, source_lines);
    let patients_lines = patients_totals.total();
    let patients_tyler_lines = patients_totals.tyler;

    let mut combined = source_totals;
    combined.merge(&patients_totals);
    let combined_files = source_files + patients_files;
    let combined_lines = combined.total();
    let combined_tyler_lines = combined.tyler;
    let combined_tyler_pct = round_pct(combined_tyler_lines, combined_lines);

    let reclaimed_coincidental: u64 = area_counts
        .iter()
        .filter(|(a, _)| {
            a.as_str() != "patients/" && RECLAIMED_CLEAN_ROOM_AREAS.contains(&a.as_str())
        })
        .map(|(_, c)| c.total().saturating_sub(c.tyler))
        .sum();
    let source_provenance_adjusted_pct = source_tyler_pct.max(round_pct(
        source_tyler_lines + reclaimed_coincidental,
        source_lines,
    ));

    let tyler_detail = if patients_lines > 0 {
        format!(
            "{} source lines ({source_tyler_pct:.1}%) + {} clean-room patient lines ({} combined; {source_provenance_adjusted_pct:.1}% provenance-adjusted source)",
            format_with_commas(source_tyler_lines),
            format_with_commas(patients_tyler_lines),
            format_with_commas(combined_tyler_lines),
        )
    } else {
        format!(
            "{} source lines ({source_tyler_pct:.1}%)",
            format_with_commas(source_tyler_lines)
        )
    };

    let mut authors = vec![AuthorBar {
        author: "Tyler Port".to_owned(),
        label: format!("Tyler Port - Combined Surviving Lines ({short_rev})"),
        detail: tyler_detail,
        source_lines: source_tyler_lines,
        patients_lines: patients_tyler_lines,
        combined_lines: combined_tyler_lines,
        pct: combined_tyler_pct,
        color: "#22d3ee".to_owned(),
    }];

    if combined.dev > 0 {
        let dev_detail = if patients_lines > 0
            && source_totals.dev < PRE_RECLAMATION_DEV_SOURCE_LINES
        {
            let red = 100.0 * (PRE_RECLAMATION_DEV_SOURCE_LINES - source_totals.dev) as f64
                / PRE_RECLAMATION_DEV_SOURCE_LINES as f64;
            format!(
                "{} source lines . down from {} (-{red:.1}%) + {} coincidental patient JSON matches (3.04M legacy patients purged)",
                format_with_commas(source_totals.dev),
                format_with_commas(PRE_RECLAMATION_DEV_SOURCE_LINES),
                format_with_commas(patients_totals.dev),
            )
        } else {
            format!(
                "{} source lines ({} combined)",
                format_with_commas(source_totals.dev),
                format_with_commas(combined.dev)
            )
        };
        authors.push(AuthorBar {
            author: "Dev Patale".to_owned(),
            label: "Dev Patale (remaining mixed/docs & diff tokens)".to_owned(),
            detail: dev_detail,
            source_lines: source_totals.dev,
            patients_lines: patients_totals.dev,
            combined_lines: combined.dev,
            pct: round_pct(combined.dev, combined_lines),
            color: "#f59e0b".to_owned(),
        });
    }

    if combined.elijah > 0 {
        let elijah_detail = if patients_lines > 0
            && source_totals.elijah < PRE_RECLAMATION_ELIJAH_SOURCE_LINES
        {
            let red = 100.0 * (PRE_RECLAMATION_ELIJAH_SOURCE_LINES - source_totals.elijah) as f64
                / PRE_RECLAMATION_ELIJAH_SOURCE_LINES as f64;
            format!(
                "{} source lines . down from {} (-{red:.1}%)",
                format_with_commas(source_totals.elijah),
                format_with_commas(PRE_RECLAMATION_ELIJAH_SOURCE_LINES),
            )
        } else {
            format!(
                "{} source lines ({} combined)",
                format_with_commas(source_totals.elijah),
                format_with_commas(combined.elijah)
            )
        };
        authors.push(AuthorBar {
            author: "Elijah Gwynn".to_owned(),
            label: "Elijah Gwynn (remaining mixed/diff tokens)".to_owned(),
            detail: elijah_detail,
            source_lines: source_totals.elijah,
            patients_lines: patients_totals.elijah,
            combined_lines: combined.elijah,
            pct: round_pct(combined.elijah, combined_lines),
            color: "#a78bfa".to_owned(),
        });
    }

    if combined.other > 0 {
        authors.push(AuthorBar {
            author: "Other".to_owned(),
            label: "Other / Automated Dependency Updates".to_owned(),
            detail: format!(
                "{} lines (automated lockfile & dependency bot updates)",
                format_with_commas(combined.other)
            ),
            source_lines: source_totals.other,
            patients_lines: patients_totals.other,
            combined_lines: combined.other,
            pct: round_pct(combined.other, combined_lines),
            color: "#64748b".to_owned(),
        });
    }

    let mut reclaimed = Vec::new();
    let mut tier1_2 = Vec::new();
    let mut tier3 = Vec::new();
    let mut tier4 = Vec::new();

    for (area, counts) in &area_counts {
        let total = counts.total();
        if total == 0 {
            continue;
        }
        let tyler_area_pct = (100.0 * counts.tyler as f64) / total as f64;
        if RECLAIMED_CLEAN_ROOM_AREAS.contains(&area.as_str()) && tyler_area_pct >= 50.0 {
            reclaimed.push((area.clone(), total));
        } else if tyler_area_pct >= 90.0 {
            tier1_2.push((area.clone(), total));
        } else if tyler_area_pct >= 50.0 {
            tier3.push((area.clone(), total));
        } else {
            tier4.push((area.clone(), total));
        }
    }

    let tier4_runtime = tier4
        .iter()
        .filter(|(a, _)| a.starts_with("crates/"))
        .count();

    let tiers = vec![
        TierRow {
            key: "reclaimed".to_owned(),
            label: "Reclaimed Clean-Room · REA reimplemented crates, docs & patients/".to_owned(),
            count: reclaimed.len(),
            examples: summarize_tier_examples(&reclaimed, 14),
            color: "#22d3ee".to_owned(),
        },
        TierRow {
            key: "tier1_2".to_owned(),
            label: "Tier 1 & 2 · >=90% Tyler-authored crates & ops".to_owned(),
            count: tier1_2.len(),
            examples: summarize_tier_examples(&tier1_2, 12),
            color: "#34d399".to_owned(),
        },
        TierRow {
            key: "tier3".to_owned(),
            label: "Tier 3 · 50–89.9% mixed multi-contributor areas".to_owned(),
            count: tier3.len(),
            examples: summarize_tier_examples(&tier3, 12),
            color: "#fbbf24".to_owned(),
        },
        TierRow {
            key: "tier4".to_owned(),
            label: if tier4_runtime == 0 {
                "Tier 4 · <50% remaining config/doc areas (0 runtime crates)".to_owned()
            } else {
                format!("Tier 4 · <50% remaining areas ({tier4_runtime} runtime crates)")
            },
            count: tier4.len(),
            examples: summarize_tier_examples(&tier4, 12),
            color: "#fb7185".to_owned(),
        },
    ];

    Ok((
        UpstreamSection {
            name: "dabney-moe".to_owned(),
            revision: full_rev,
            short_revision: short_rev,
            commit_timestamp: format_utc_timestamp(commit_ts),
            source_files,
            source_lines,
            source_tyler_lines,
            source_tyler_pct,
            source_provenance_adjusted_pct,
            patients_files,
            patients_lines,
            patients_tyler_lines,
            combined_files,
            combined_lines,
            combined_tyler_lines,
            combined_tyler_pct,
            authors,
            tiers,
        },
        commit_ts,
    ))
}

fn build_before_after(website: &WebsiteSection, upstream: &UpstreamSection) -> Vec<BeforeAfterRow> {
    let reclaimed_count = upstream
        .tiers
        .iter()
        .find(|t| t.key == "reclaimed")
        .map(|t| t.count)
        .unwrap_or(0);
    vec![
        BeforeAfterRow {
            label: "Core dabney.moe app crates (ui, web, tauri-ui, nix, terraform)".to_owned(),
            before_pct: 100.0,
            after_pct: website.tyler_pct,
            note: "100% @tyler274 since initial commit (June 5, 2026)".to_owned(),
        },
        BeforeAfterRow {
            label: "Embedded clinical workspace & API (dabney.moe)".to_owned(),
            before_pct: 63.7,
            after_pct: website.tyler_pct,
            note: "Removed imported 7-crate slice (-68,131 lines); rebuilt clean-room from REA specs".to_owned(),
        },
        BeforeAfterRow {
            label: "Hosted site icons, illustrations & gallery assets (dabney.moe)".to_owned(),
            before_pct: 55.0,
            after_pct: 100.0,
            note: "Replaced third-party icon, vendor logos & artist binaries with original @tyler274 assets".to_owned(),
        },
        BeforeAfterRow {
            label: "Standalone dabney-moe workspace (combined source + patients/)".to_owned(),
            before_pct: 14.4,
            after_pct: upstream.combined_tyler_pct,
            note: format!(
                "Chinese-wall REA clean-room rewrites across {reclaimed_count} areas + {} patient files ({:.1}% combined; {:.1}% raw / {:.1}% provenance-adjusted source)",
                upstream.patients_files,
                upstream.combined_tyler_pct,
                upstream.source_tyler_pct,
                upstream.source_provenance_adjusted_pct,
            ),
        },
    ]
}

fn validate_no_forbidden_tokens(rendered: &str) -> Result<(), String> {
    let lowered = rendered.to_ascii_lowercase();
    for (a, b) in FORBIDDEN_OUTPUT_TOKENS {
        let token = format!("{a}{b}");
        if lowered.contains(&token) {
            return Err(format!(
                "refusing to emit ownership metrics containing forbidden legacy token ({} chars)",
                token.len()
            ));
        }
    }
    Ok(())
}

fn load_existing_report(path: &Path) -> Option<OwnershipReport> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn clone_upstream_bare(url: &str, dest: &Path) -> Result<(), String> {
    let out = Command::new("git")
        .args(["clone", "--bare", "--quiet", url])
        .arg(dest)
        .output()
        .map_err(|e| format!("failed to spawn git clone: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(format!("failed to clone upstream repository: {err}"));
    }
    Ok(())
}

fn resolve_upstream(
    args: &Args,
    existing: Option<&OwnershipReport>,
    workers: usize,
) -> Result<(UpstreamSection, Option<i64>), String> {
    if let Some(ref repo_path) = args.upstream_repo {
        if !repo_path.exists() {
            return Err(format!(
                "--upstream-repo path does not exist: {}",
                repo_path.display()
            ));
        }
        let (u, ts) = build_upstream_section(repo_path, &args.upstream_rev, workers)?;
        return Ok((u, Some(ts)));
    }

    let upstream_url = args
        .upstream_url
        .clone()
        .or_else(|| env::var("OWNERSHIP_UPSTREAM_REPO_URL").ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    if let Some(url) = upstream_url {
        let pid = std::process::id();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = env::temp_dir().join(format!("dabney-ownership-upstream-{pid}-{nanos}"));
        let bare = tmp.join("upstream.git");
        let res = (|| {
            fs::create_dir_all(&tmp).map_err(|e| format!("create tmpdir: {e}"))?;
            clone_upstream_bare(&url, &bare)?;
            build_upstream_section(&bare, &args.upstream_rev, workers)
        })();
        let _ = fs::remove_dir_all(&tmp);
        match res {
            Ok((u, ts)) => return Ok((u, Some(ts))),
            Err(err) => {
                if args.allow_offline {
                    if let Some(prev) = existing {
                        eprintln!(
                            "warning: upstream clone unavailable ({err}); keeping cached upstream metrics"
                        );
                        let ts = parse_utc_timestamp(&prev.upstream.commit_timestamp)
                            .or_else(|| parse_utc_timestamp(&prev.generated_at));
                        return Ok((prev.upstream.clone(), ts));
                    }
                }
                return Err(err);
            }
        }
    }

    if args.allow_offline {
        if let Some(prev) = existing {
            let ts = parse_utc_timestamp(&prev.upstream.commit_timestamp)
                .or_else(|| parse_utc_timestamp(&prev.generated_at));
            return Ok((prev.upstream.clone(), ts));
        }
    }

    Err(
        "no upstream repository configured; pass --upstream-repo, --upstream-url, set OWNERSHIP_UPSTREAM_REPO_URL, or pass --allow-offline with an existing metrics file"
            .to_owned(),
    )
}

pub fn generate_report(args: &Args) -> Result<(OwnershipReport, PathBuf), String> {
    let repo_root = args
        .repo
        .clone()
        .unwrap_or_else(detect_repo_root)
        .canonicalize()
        .map_err(|e| format!("invalid repo root: {e}"))?;
    let output_path = if args.output.is_absolute() {
        args.output.clone()
    } else {
        repo_root.join(&args.output)
    };
    let exclude_rel = output_path
        .strip_prefix(&repo_root)
        .ok()
        .map(|p| p.to_string_lossy().replace('\\', "/"));

    let default_workers = thread::available_parallelism()
        .map(|n| (n.get() * 2).min(16))
        .unwrap_or(8);
    let workers = args.workers.unwrap_or(default_workers);

    let existing = load_existing_report(&output_path);
    let (website, website_ts) =
        build_website_section(&repo_root, &args.rev, exclude_rel.as_deref(), workers)?;
    let (upstream, upstream_ts) = resolve_upstream(args, existing.as_ref(), workers)?;

    let latest_ts = upstream_ts.map_or(website_ts, |u| website_ts.max(u));
    let generated_at = format_utc_timestamp(latest_ts);

    let replacement_ledger = existing
        .as_ref()
        .filter(|e| !e.replacement_ledger.is_empty())
        .map(|e| e.replacement_ledger.clone())
        .unwrap_or_else(default_replacement_ledger);
    let rea_evidence = existing
        .as_ref()
        .filter(|e| !e.rea_evidence.is_empty())
        .map(|e| e.rea_evidence.clone())
        .unwrap_or_default();
    let total_bundles = rea_evidence
        .iter()
        .map(|v| v.get("bundles").and_then(Value::as_u64).unwrap_or(1))
        .sum();
    let before_after = build_before_after(&website, &upstream);

    Ok((
        OwnershipReport {
            schema_version: SCHEMA_VERSION,
            generated_at,
            website,
            upstream,
            before_after,
            replacement_ledger,
            total_bundles,
            rea_evidence,
        },
        output_path,
    ))
}

pub fn serialize_report(report: &OwnershipReport) -> Result<String, String> {
    let mut rendered =
        serde_json::to_string_pretty(report).map_err(|e| format!("json serialize: {e}"))?;
    rendered.push('\n');
    validate_no_forbidden_tokens(&rendered)?;
    Ok(rendered)
}

pub fn run(args: Args) -> i32 {
    let (report, output_path) = match generate_report(&args) {
        Ok(v) => v,
        Err(err) => {
            eprintln!("error: {err}");
            return 1;
        }
    };
    let rendered = match serialize_report(&report) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("error: {err}");
            return 1;
        }
    };

    if args.check {
        let Ok(current) = fs::read_to_string(&output_path) else {
            eprintln!(
                "ownership metrics out of date: missing {}",
                output_path.display()
            );
            return 1;
        };
        if current == rendered {
            println!(
                "ownership metrics up to date: website={} ({:.1}%) upstream={} ({:.1}%)",
                report.website.short_revision,
                report.website.tyler_pct,
                report.upstream.short_revision,
                report.upstream.combined_tyler_pct
            );
            return 0;
        }
        eprintln!("ownership metrics out of date: {}", output_path.display());
        return 1;
    }

    if let Some(parent) = output_path.parent() {
        if let Err(err) = fs::create_dir_all(parent) {
            eprintln!("error: create output dir: {err}");
            return 1;
        }
    }
    if let Err(err) = fs::write(&output_path, &rendered) {
        eprintln!("error: write {}: {err}", output_path.display());
        return 1;
    }
    println!(
        "wrote {}: website={} ({} files, {} lines, {:.1}% Tyler) | upstream={}@{} ({} files, {} lines, {:.1}% combined / {:.1}% source / {:.1}% adj)",
        output_path.display(),
        report.website.short_revision,
        report.website.total_files,
        format_with_commas(report.website.total_lines),
        report.website.tyler_pct,
        report.upstream.name,
        report.upstream.short_revision,
        report.upstream.combined_files,
        format_with_commas(report.upstream.combined_lines),
        report.upstream.combined_tyler_pct,
        report.upstream.source_tyler_pct,
        report.upstream.source_provenance_adjusted_pct
    );
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn git_commit(repo: &Path, file: &str, content: &str, author: &str, email: &str, ts: &str) {
        let target = repo.join(file);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).expect("mkdir");
        }
        fs::write(&target, content).expect("write");
        let add = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(["add", file])
            .status()
            .expect("git add");
        assert!(add.success());
        let commit = Command::new("git")
            .arg("-C")
            .arg(repo)
            .env("GIT_AUTHOR_NAME", author)
            .env("GIT_AUTHOR_EMAIL", email)
            .env("GIT_AUTHOR_DATE", ts)
            .env("GIT_COMMITTER_NAME", author)
            .env("GIT_COMMITTER_EMAIL", email)
            .env("GIT_COMMITTER_DATE", ts)
            .args(["commit", "-q", "-m", "test commit"])
            .status()
            .expect("git commit");
        assert!(commit.success());
    }

    fn init_repo(dir: &Path) {
        let st = Command::new("git")
            .args(["init", "-q", "-b", "main"])
            .arg(dir)
            .status()
            .expect("git init");
        assert!(st.success());
    }

    #[test]
    fn utc_timestamp_roundtrip() {
        for ts in [0i64, 1_700_000_000, 1_795_754_387] {
            let formatted = format_utc_timestamp(ts);
            assert_eq!(parse_utc_timestamp(&formatted), Some(ts), "{formatted}");
        }
    }

    #[test]
    fn multi_author_blame_tiers_and_determinism() {
        let tmp = TempDir::new().expect("tmp");
        let site = tmp.path().join("site");
        let up = tmp.path().join("up");
        init_repo(&site);
        init_repo(&up);

        git_commit(
            &site,
            "src/lib.rs",
            "fn a() {}\nfn b() {}\n",
            "Tyler Port",
            "tyler@example.com",
            "2026-11-01T00:00:00Z",
        );
        git_commit(
            &up,
            "crates/ui/src/lib.rs",
            "pub fn ui() {}\npub fn ok() {}\n",
            "Tyler Port",
            "tyler@example.com",
            "2026-11-02T00:00:00Z",
        );
        git_commit(
            &up,
            "crates/legacy/src/lib.rs",
            "fn old1() {}\nfn old2() {}\nfn old3() {}\n",
            "Dev Patale",
            "republicd25@example.com",
            "2026-11-03T00:00:00Z",
        );
        git_commit(
            &up,
            "crates/mobile-wire/gen.rs",
            "fn ignored() {}\n",
            "Other Bot",
            "bot@example.com",
            "2026-11-04T00:00:00Z",
        );

        let out_file = site.join(DEFAULT_OUTPUT_REL);
        let args = Args {
            repo: Some(site.clone()),
            rev: "HEAD".to_owned(),
            output: out_file.clone(),
            upstream_repo: Some(up.clone()),
            upstream_rev: "HEAD".to_owned(),
            upstream_url: None,
            allow_offline: false,
            check: false,
            workers: Some(2),
        };
        assert_eq!(run(args), 0);
        let first = fs::read_to_string(&out_file).expect("first json");

        let parsed: OwnershipReport = serde_json::from_str(&first).expect("parse");
        assert_eq!(parsed.schema_version, 1);
        assert_eq!(parsed.website.total_lines, 2);
        assert_eq!(parsed.website.tyler_lines, 2);
        assert_eq!(parsed.upstream.source_lines, 5);
        assert_eq!(parsed.upstream.source_tyler_lines, 2);
        assert!(!first.contains('\u{2014}'));
        assert!(first.contains("applets/curie/crates/clinical-workspace"));

        let args2 = Args {
            repo: Some(site),
            rev: "HEAD".to_owned(),
            output: out_file.clone(),
            upstream_repo: Some(up),
            upstream_rev: "HEAD".to_owned(),
            upstream_url: None,
            allow_offline: false,
            check: false,
            workers: Some(2),
        };
        assert_eq!(run(args2), 0);
        assert_eq!(fs::read_to_string(&out_file).expect("second json"), first);
    }

    #[test]
    fn check_fails_on_drift_without_modifying_file() {
        let tmp = TempDir::new().expect("tmp");
        let site = tmp.path().join("site");
        let up = tmp.path().join("up");
        init_repo(&site);
        init_repo(&up);
        git_commit(
            &site,
            "a.txt",
            "hi\n",
            "Tyler Port",
            "tyler@example.com",
            "2026-11-01T00:00:00Z",
        );
        git_commit(
            &up,
            "b.txt",
            "ok\n",
            "Tyler Port",
            "tyler@example.com",
            "2026-11-01T00:00:00Z",
        );
        let out_file = site.join(DEFAULT_OUTPUT_REL);
        fs::create_dir_all(out_file.parent().expect("parent")).expect("mkdir");
        fs::write(&out_file, "{}\n").expect("seed");
        let check_args = Args {
            repo: Some(site),
            rev: "HEAD".to_owned(),
            output: out_file.clone(),
            upstream_repo: Some(up),
            upstream_rev: "HEAD".to_owned(),
            upstream_url: None,
            allow_offline: false,
            check: true,
            workers: Some(1),
        };
        assert_eq!(run(check_args), 1);
        assert_eq!(fs::read_to_string(&out_file).expect("unchanged"), "{}\n");
    }

    #[test]
    fn allow_offline_fallback_uses_cached_upstream() {
        let tmp = TempDir::new().expect("tmp");
        let site = tmp.path().join("site");
        let up = tmp.path().join("up");
        init_repo(&site);
        init_repo(&up);
        git_commit(
            &site,
            "a.txt",
            "hi\n",
            "Tyler Port",
            "tyler@example.com",
            "2026-11-01T00:00:00Z",
        );
        git_commit(
            &up,
            "b.txt",
            "ok\n",
            "Tyler Port",
            "tyler@example.com",
            "2026-11-01T00:00:00Z",
        );
        let out_file = site.join(DEFAULT_OUTPUT_REL);
        assert_eq!(
            run(Args {
                repo: Some(site.clone()),
                rev: "HEAD".to_owned(),
                output: out_file.clone(),
                upstream_repo: Some(up),
                upstream_rev: "HEAD".to_owned(),
                upstream_url: None,
                allow_offline: false,
                check: false,
                workers: Some(1),
            }),
            0
        );
        assert_eq!(
            run(Args {
                repo: Some(site),
                rev: "HEAD".to_owned(),
                output: out_file,
                upstream_repo: None,
                upstream_rev: "HEAD".to_owned(),
                upstream_url: None,
                allow_offline: true,
                check: false,
                workers: Some(1),
            }),
            0
        );
    }

    #[test]
    fn committed_ownership_metrics_json_schema_and_hygiene() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("crates")
            .parent()
            .expect("root")
            .to_path_buf();
        let path = root.join(DEFAULT_OUTPUT_REL);
        let raw = fs::read_to_string(&path).expect("read committed json");
        validate_no_forbidden_tokens(&raw).expect("no forbidden tokens");
        assert!(!raw.contains('\u{2014}'), "no em dash");
        let parsed: OwnershipReport = serde_json::from_str(&raw).expect("schema");
        assert_eq!(parsed.schema_version, 1);
        assert_eq!(parsed.website.repo, "DabneyMoeWebsite");
        assert!(!parsed.upstream.tiers.is_empty());
        assert!(!parsed.replacement_ledger.is_empty());
    }
}
