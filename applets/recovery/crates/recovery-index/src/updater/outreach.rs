//! Direct facility policy outreach planner and Gmail reply ingestion.
//!
//! Workflow:
//! 1. `outreach-plan`: selects residential/inpatient facilities with missing high-impact
//!    operational policies, discovers publicly listed admissions/intake/info email addresses from
//!    the facility's own cached website, skips facilities already tracked in
//!    `data/recovery/outreach_log.json`, and emits concise, zero-em-dash verification drafts
//!    tagged with `[Ref: <stable_id>]`.
//! 2. An operator reviews and approves Gmail drafts before anything is sent.
//! 3. `outreach-ingest`: reads exported Gmail replies matching `[Ref: <stable_id>]`, strips
//!    quoted original prompt text so questions never trigger false matches, extracts confirmed
//!    policies strictly from the facility's unquoted reply, writes verified TOML overrides into
//!    `data/recovery/overrides/<ST>.toml`, updates `data/recovery/outreach_log.json`, and rebuilds
//!    affected state shards + `public/recovery/index.json`.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::schema::{Facility, PolicyTopic, Setting};
use crate::updater::cache::{today_utc_iso, CacheMode, DiskCache};
use crate::updater::overrides::{load_state_overrides, save_state_overrides, FacilityOverride};
use crate::updater::website::{extract_signals_from_text, WebsiteSignals};
use crate::updater::{
    build_http_client, load_existing_shards, run_rebuild, PathsConfig, UpdaterError,
};

const CONTACT_CACHE_TTL: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const MAX_CONTACT_HTML_BYTES: usize = 256 * 1024;
const MAX_QUESTIONS_PER_EMAIL: usize = 6;
const DEFAULT_LOG_PATH: &str = "data/recovery/outreach_log.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OutreachStatus {
    Planned,
    Drafted,
    Sent,
    Replied,
    Ingested,
    Declined,
    Bounced,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutreachLogEntry {
    pub facility_id: String,
    pub state: String,
    pub facility_name: String,
    pub recipient_email: String,
    pub subject: String,
    pub status: OutreachStatus,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_topics: Vec<PolicyTopic>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutreachLogFile {
    #[serde(default)]
    pub entries: Vec<OutreachLogEntry>,
}

impl OutreachLogFile {
    pub fn load(path: &Path) -> Result<Self, UpdaterError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path).map_err(|source| UpdaterError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        serde_json::from_str(&raw).map_err(|source| UpdaterError::ParseShard {
            path: path.to_path_buf(),
            source,
        })
    }

    pub fn save(&self, path: &Path) -> Result<(), UpdaterError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|source| UpdaterError::Write {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let mut sorted = self.clone();
        sorted
            .entries
            .sort_by(|a, b| a.facility_id.cmp(&b.facility_id));
        let mut json = serde_json::to_string_pretty(&sorted).map_err(UpdaterError::Serialize)?;
        json.push('\n');
        fs::write(path, json.as_bytes()).map_err(|source| UpdaterError::Write {
            path: path.to_path_buf(),
            source,
        })
    }

    pub fn has_facility(&self, facility_id: &str) -> bool {
        self.entries.iter().any(|e| e.facility_id == facility_id)
    }

    pub fn upsert(&mut self, entry: OutreachLogEntry) {
        if let Some(existing) = self
            .entries
            .iter_mut()
            .find(|e| e.facility_id == entry.facility_id)
        {
            *existing = entry;
        } else {
            self.entries.push(entry);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutreachPlanItem {
    pub facility_id: String,
    pub state: String,
    pub facility_name: String,
    pub city: String,
    pub website: String,
    pub recipient_email: String,
    pub email_source_url: String,
    pub is_residential_or_inpatient: bool,
    pub disclosed_policies: u8,
    pub total_policies: u8,
    pub missing_topics: Vec<PolicyTopic>,
    pub subject: String,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutreachReplyInput {
    #[serde(default)]
    pub facility_id: Option<String>,
    pub sender_email: String,
    #[serde(default)]
    pub received_date: Option<String>,
    pub subject: String,
    pub body: String,
    #[serde(default)]
    pub message_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct OutreachPlanOptions {
    pub paths: PathsConfig,
    pub states: Vec<String>,
    pub limit: usize,
    pub min_missing: usize,
    pub residential_only: bool,
    pub out_json: Option<PathBuf>,
    pub log_file: PathBuf,
    pub cache_mode: CacheMode,
}

impl Default for OutreachPlanOptions {
    fn default() -> Self {
        Self {
            paths: PathsConfig::default(),
            states: Vec::new(),
            limit: 10,
            min_missing: 3,
            residential_only: true,
            out_json: None,
            log_file: PathBuf::from(DEFAULT_LOG_PATH),
            cache_mode: CacheMode::Normal,
        }
    }
}

#[derive(Clone, Debug)]
pub struct OutreachIngestOptions {
    pub paths: PathsConfig,
    pub input_file: PathBuf,
    pub log_file: PathBuf,
    pub dry_run: bool,
}

impl Default for OutreachIngestOptions {
    fn default() -> Self {
        Self {
            paths: PathsConfig::default(),
            input_file: PathBuf::new(),
            log_file: PathBuf::from(DEFAULT_LOG_PATH),
            dry_run: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CachedContactDiscovery {
    emails: Vec<String>,
    source_url: Option<String>,
}

/// Builds a deterministic, zero-em-dash subject line carrying `[Ref: <stable_id>]`.
pub fn build_outreach_subject(facility_name: &str, facility_id: &str) -> String {
    let clean_name = sanitize_no_em_dash(facility_name);
    format!("Quick policy verification for {clean_name} on dabney.moe [Ref: {facility_id}]")
}

/// Builds a concise, respectful plain-text outreach email asking ONLY for missing policies.
pub fn build_outreach_body(facility: &Facility, missing: &[PolicyTopic]) -> String {
    let clean_name = sanitize_no_em_dash(&facility.name);
    let questions: Vec<String> = missing
        .iter()
        .take(MAX_QUESTIONS_PER_EMAIL)
        .enumerate()
        .map(|(idx, topic)| format!("{}. {}", idx + 1, topic.outreach_question()))
        .collect();

    format!(
        "Hello {clean_name} team,\n\n\
We maintain a free, non-commercial recovery and mental health directory at https://dabney.moe/tools/recovery to help patients and families compare programs directly with zero ads or lead brokers.\n\n\
Could you briefly confirm a few everyday policies we could not find on your public website? Short answers (or \"N/A\" if outpatient-only) are great:\n\n\
{}\n\n\
Just hit reply with your answers and we will mark your listing as directly verified. No personal or patient information is ever requested.\n\n\
Thank you,\n\
Tyler Dabney\n\
dabney.moe/tools/recovery",
        questions.join("\n")
    )
}

/// Extracts `<stable_id>` from a subject containing `[Ref: <stable_id>]`.
pub fn extract_ref_id(subject: &str) -> Option<String> {
    static REF_RE: OnceLock<Regex> = OnceLock::new();
    let re = REF_RE.get_or_init(|| {
        Regex::new(r"(?i)\[\s*ref\s*:\s*([a-z0-9][a-z0-9_-]{3,120})\s*\]").expect("valid ref regex")
    });
    re.captures(subject)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_ascii_lowercase())
}

/// Extracts and ranks public contact emails (admissions/intake/info) from HTML or plain text.
pub fn extract_public_contact_emails(raw: &str, facility_host: Option<&str>) -> Vec<String> {
    static EMAIL_RE: OnceLock<Regex> = OnceLock::new();
    let re = EMAIL_RE.get_or_init(|| {
        Regex::new(r"(?i)\b([a-z0-9._%+-]{1,64})@([a-z0-9.-]{2,120}\.[a-z]{2,16})\b")
            .expect("valid email regex")
    });

    let normalized_host = facility_host.map(registrable_domain);
    let mut seen = BTreeSet::new();
    let mut scored: Vec<(i32, String)> = Vec::new();

    for cap in re.captures_iter(raw) {
        let local = cap[1].to_ascii_lowercase();
        let domain = cap[2].trim_end_matches('.').to_ascii_lowercase();
        let email = format!("{local}@{domain}");
        if !is_acceptable_outreach_email(&local, &domain, normalized_host.as_deref()) {
            continue;
        }
        if !seen.insert(email.clone()) {
            continue;
        }
        let score = score_outreach_email(&local, &domain, normalized_host.as_deref());
        scored.push((score, email));
    }

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, email)| email).collect()
}

fn registrable_domain(host: &str) -> String {
    let host = host.trim().to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() >= 2 {
        format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1])
    } else {
        host.to_string()
    }
}

fn is_acceptable_outreach_email(
    local: &str,
    domain: &str,
    facility_reg_domain: Option<&str>,
) -> bool {
    if local.is_empty() || domain.is_empty() || local.starts_with('.') || local.ends_with('.') {
        return false;
    }
    // Require exact registrable-domain match with the facility's own website when known
    // so third-party web-agency credits (e.g. designer@agency.com) are never contacted.
    if let Some(target) = facility_reg_domain {
        if registrable_domain(domain) != target {
            return false;
        }
    }
    // Require a public organizational role inbox (admissions/intake/info/contact/etc.),
    // never individual personal staff email addresses.
    if !is_org_role_local(local) {
        return false;
    }
    const BLOCKED_LOCALS: &[&str] = &[
        "noreply",
        "no-reply",
        "donotreply",
        "do-not-reply",
        "privacy",
        "hipaa",
        "legal",
        "dmca",
        "compliance",
        "press",
        "media",
        "careers",
        "jobs",
        "hr",
        "recruiting",
        "webmaster",
        "postmaster",
        "hostmaster",
        "abuse",
        "security",
        "billing",
        "accounts",
        "finance",
        "unsubscribe",
        "bounce",
        "mailer-daemon",
        "root",
        "spam",
        "test",
        "example",
        "sentry",
        "accessibility",
        "copyright",
    ];
    if BLOCKED_LOCALS
        .iter()
        .any(|b| local == *b || local.starts_with(&format!("{b}+")) || local.contains("noreply"))
    {
        return false;
    }

    const BLOCKED_DOMAIN_FRAGMENTS: &[&str] = &[
        "example.com",
        "example.org",
        "example.net",
        "sentry.io",
        "wixpress.com",
        "squarespace.com",
        "wordpress.com",
        "wordpress.org",
        "googleapis.com",
        "google.com",
        "facebook.com",
        "instagram.com",
        "twitter.com",
        "linkedin.com",
        "godaddy.com",
        "cloudflare.com",
        "schema.org",
        "w3.org",
        "gravatar.com",
        "mailchimp.com",
        "hubspot.com",
        "constantcontact.com",
        "jotform.com",
        "typeform.com",
        "callrail.com",
        "yoursite.com",
        "yourdomain.com",
        "domain.com",
        "email.com",
    ];
    if BLOCKED_DOMAIN_FRAGMENTS
        .iter()
        .any(|frag| domain == *frag || domain.ends_with(&format!(".{frag}")))
    {
        return false;
    }

    // Reject retina/asset filenames mistaken for domains (e.g. logo@2x.png)
    const ASSET_TLDS: &[&str] = &[
        ".png", ".jpg", ".jpeg", ".gif", ".svg", ".webp", ".ico", ".css", ".js", ".woff", ".woff2",
        ".pdf",
    ];
    if ASSET_TLDS.iter().any(|ext| domain.ends_with(ext)) {
        return false;
    }

    true
}

fn is_org_role_local(local: &str) -> bool {
    const ALLOWED_ROLE_TOKENS: &[&str] = &[
        "admissions",
        "admission",
        "intake",
        "referrals",
        "referral",
        "inquiries",
        "inquiry",
        "info",
        "information",
        "contact",
        "contactus",
        "help",
        "hello",
        "welcome",
        "care",
        "office",
        "recovery",
        "connect",
        "questions",
        "general",
        "administration",
        "treatment",
        "programs",
        "services",
        "clientservices",
        "patientservices",
    ];
    ALLOWED_ROLE_TOKENS.iter().any(|role| {
        local == *role
            || local.starts_with(&format!("{role}-"))
            || local.starts_with(&format!("{role}_"))
            || local.starts_with(&format!("{role}."))
            || local.ends_with(&format!("-{role}"))
            || local.ends_with(&format!("_{role}"))
            || local.ends_with(&format!(".{role}"))
    })
}

fn score_outreach_email(local: &str, domain: &str, facility_reg_domain: Option<&str>) -> i32 {
    let mut score = 0i32;
    let email_reg = registrable_domain(domain);
    if let Some(target) = facility_reg_domain {
        if email_reg == target {
            score += 100;
        }
    }

    const HIGH_PRIORITY_LOCALS: &[&str] = &[
        "admissions",
        "admission",
        "intake",
        "referrals",
        "referral",
        "inquiries",
        "inquiry",
    ];
    const MEDIUM_PRIORITY_LOCALS: &[&str] = &[
        "info",
        "contact",
        "help",
        "hello",
        "welcome",
        "care",
        "office",
        "recovery",
        "connect",
        "questions",
        "general",
    ];
    if HIGH_PRIORITY_LOCALS
        .iter()
        .any(|p| local == *p || local.starts_with(p))
    {
        score += 70;
    } else if MEDIUM_PRIORITY_LOCALS
        .iter()
        .any(|p| local == *p || local.starts_with(p))
    {
        score += 45;
    }

    const CONSUMER_DOMAINS: &[&str] = &[
        "gmail.com",
        "yahoo.com",
        "hotmail.com",
        "outlook.com",
        "aol.com",
        "icloud.com",
    ];
    if CONSUMER_DOMAINS.contains(&email_reg.as_str()) {
        score -= 20;
    }

    score
}

/// Strips quoted reply chains and email footers so our original questions never trigger
/// false policy detections when ingesting a facility's reply.
pub fn strip_quoted_reply(raw: &str) -> String {
    let mut kept = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('>') {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("-----original message-----")
            || lower.starts_with("________________________________")
            || (lower.starts_with("on ") && lower.ends_with(" wrote:"))
            || lower.starts_with("from: tyler dabney")
            || lower.starts_with("from: tp@dabney.moe")
            || lower.starts_with("sent from my iphone")
            || lower.starts_with("sent from my ipad")
        {
            break;
        }
        kept.push(line);
    }
    kept.join("\n").trim().to_string()
}

/// Returns `true` if a message looks like an automated bounce or out-of-office reply.
pub fn is_autoresponder_or_bounce(sender: &str, subject: &str, body: &str) -> bool {
    let sender_l = sender.to_ascii_lowercase();
    let subj_l = subject.to_ascii_lowercase();
    let body_l = body.to_ascii_lowercase();

    sender_l.contains("mailer-daemon")
        || sender_l.contains("postmaster@")
        || sender_l.contains("noreply")
        || sender_l.contains("no-reply")
        || subj_l.contains("automatic reply")
        || subj_l.contains("auto-reply")
        || subj_l.contains("out of office")
        || subj_l.contains("delivery status notification")
        || subj_l.contains("undeliverable")
        || body_l.contains("delivery has failed to these recipients")
        || body_l.contains("this is an automated response")
        || body_l.contains("i am currently out of the office")
}

/// Parses an unquoted facility reply into verified [`WebsiteSignals`] + optional concise note.
pub fn extract_signals_from_reply(raw_reply: &str) -> WebsiteSignals {
    let cleaned = strip_quoted_reply(raw_reply);
    let mut signals = extract_signals_from_text(&cleaned);

    // Handle explicit "no blackout" confirmations cleanly (0-day blackout).
    let lower = cleaned.to_ascii_lowercase();
    if signals.blackout_days.is_none()
        && (lower.contains("no blackout")
            || lower.contains("no communication blackout")
            || lower.contains("zero blackout")
            || lower.contains("0 day blackout")
            || lower.contains("0-day blackout"))
    {
        signals.blackout_days = Some(0);
    }
    signals
}

fn sanitize_no_em_dash(text: &str) -> String {
    text.replace('\u{2014}', " - ")
        .replace('\u{2013}', "-")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn build_verified_note(sender: &str, received_date: &str, signals: &WebsiteSignals) -> String {
    let mut confirmed = Vec::new();
    if let Some(el) = signals.electronics {
        confirmed.push(format!("electronics: {}", el.short_label()));
    }
    if let Some(days) = signals.blackout_days {
        if days == 0 {
            confirmed.push("blackout: none (0 days)".to_string());
        } else {
            confirmed.push(format!("blackout: {days} days"));
        }
    }
    if let Some(v) = signals.visitation {
        confirmed.push(format!("visitation: {}", v.short_label()));
    }
    if let Some(p) = signals.offsite_passes {
        confirmed.push(format!("passes: {}", p.short_label()));
    }
    if let Some(m) = signals.mat_policy {
        confirmed.push(format!("MAT: {}", m.short_label()));
    }
    if let Some(p) = signals.pet_policy {
        confirmed.push(format!("pets: {}", p.short_label()));
    }
    if let Some(a) = signals.admission_policy {
        confirmed.push(format!("admissions: {}", a.short_label()));
    }
    if let Some(o) = signals.outside_items {
        confirmed.push(format!("outside items: {}", o.short_label()));
    }
    if let Some(f) = signals.food {
        confirmed.push(format!("dining: {}", f.short_label()));
    }
    let domain = sender
        .split('@')
        .nth(1)
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .unwrap_or("facility email");
    sanitize_no_em_dash(&format!(
        "Confirmed via email reply from {domain} on {received_date}: {}.",
        confirmed.join("; ")
    ))
}

async fn discover_contact_email(
    client: &reqwest::Client,
    cache: &DiskCache,
    home_url: &str,
) -> Option<(String, String)> {
    let parsed_home = Url::parse(home_url).ok()?;
    let host = parsed_home.host_str().map(str::to_string);
    let cache_key = format!("contact::{}", parsed_home.as_str());

    if let Some(envelope) =
        cache.get::<CachedContactDiscovery>("outreach-contact", &cache_key, CONTACT_CACHE_TTL)
    {
        let email = envelope.value.emails.into_iter().next()?;
        let src = envelope
            .value
            .source_url
            .unwrap_or_else(|| home_url.to_string());
        return Some((email, src));
    }

    if cache.mode() == CacheMode::Offline {
        return None;
    }

    let mut urls_to_try = vec![parsed_home.clone()];
    for path in ["/contact", "/contact-us", "/admissions"] {
        if let Ok(u) = parsed_home.join(path) {
            if !urls_to_try.contains(&u) {
                urls_to_try.push(u);
            }
        }
    }

    let mut best_emails = Vec::new();
    let mut source_url = None;
    for url in urls_to_try {
        let Ok(resp) = client
            .get(url.as_str())
            .timeout(Duration::from_secs(12))
            .send()
            .await
        else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let final_url = resp.url().to_string();
        let Ok(bytes) = resp.bytes().await else {
            continue;
        };
        let slice = &bytes[..bytes.len().min(MAX_CONTACT_HTML_BYTES)];
        let html = String::from_utf8_lossy(slice);
        let found = extract_public_contact_emails(&html, host.as_deref());
        if !found.is_empty() {
            best_emails = found;
            source_url = Some(final_url);
            break;
        }
    }

    let record = CachedContactDiscovery {
        emails: best_emails.clone(),
        source_url: source_url.clone(),
    };
    let _ = cache.put("outreach-contact", &cache_key, &record, None, None);

    let email = best_emails.into_iter().next()?;
    let src = source_url.unwrap_or_else(|| home_url.to_string());
    Some((email, src))
}

fn has_residential_or_inpatient(facility: &Facility) -> bool {
    facility
        .settings
        .iter()
        .copied()
        .any(Setting::is_residential_or_inpatient)
}

/// Plans a curated batch of facility policy outreach drafts without sending anything.
pub async fn run_outreach_plan(
    opts: OutreachPlanOptions,
) -> Result<Vec<OutreachPlanItem>, UpdaterError> {
    let shards = load_existing_shards(&opts.paths.out_dir)?;
    let log = OutreachLogFile::load(&opts.log_file)?;
    let cache = DiskCache::new(opts.paths.cache_dir.clone(), opts.cache_mode);
    let client = build_http_client()?;

    let wanted_states: HashSet<String> = opts
        .states
        .iter()
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty())
        .collect();

    let mut candidates: Vec<(usize, bool, String, Facility)> = Vec::new();
    for (state, catalog) in shards {
        if !wanted_states.is_empty() && !wanted_states.contains(&state) {
            continue;
        }
        for facility in catalog.facilities {
            let Some(website) = facility.safe_website() else {
                continue;
            };
            if website.is_empty() {
                continue;
            }
            let is_res = has_residential_or_inpatient(&facility);
            if opts.residential_only && !is_res {
                continue;
            }
            let fid = facility.stable_id();
            if log.has_facility(&fid) {
                continue;
            }
            let missing = facility.lifestyle.missing_policy_topics();
            if missing.len() < opts.min_missing {
                continue;
            }
            candidates.push((missing.len(), is_res, state.clone(), facility));
        }
    }

    // Prioritize residential/inpatient facilities with the most missing policies, deterministic tie-break.
    candidates.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.0.cmp(&a.0))
            .then_with(|| a.3.stable_id().cmp(&b.3.stable_id()))
    });

    let mut items = Vec::new();
    let mut seen_emails = HashSet::new();
    let max_scan = (opts.limit * 8).max(40);

    for (_missing_count, is_res, state, facility) in candidates.into_iter().take(max_scan) {
        if items.len() >= opts.limit {
            break;
        }
        let Some(home_url) = facility.safe_website() else {
            continue;
        };
        let Some((email, email_source_url)) =
            discover_contact_email(&client, &cache, home_url).await
        else {
            continue;
        };
        // Avoid emailing the exact same admissions inbox multiple times in one batch.
        if !seen_emails.insert(email.clone()) {
            continue;
        }

        let facility_id = facility.stable_id();
        let (disclosed, total) = facility.lifestyle.policy_transparency();
        let missing_topics = facility.lifestyle.missing_policy_topics();
        let subject = build_outreach_subject(&facility.name, &facility_id);
        let body = build_outreach_body(&facility, &missing_topics);

        items.push(OutreachPlanItem {
            facility_id,
            state,
            facility_name: sanitize_no_em_dash(&facility.name),
            city: facility.address.city.clone(),
            website: home_url.to_string(),
            recipient_email: email,
            email_source_url,
            is_residential_or_inpatient: is_res,
            disclosed_policies: disclosed,
            total_policies: total,
            missing_topics,
            subject,
            body,
        });
    }

    if let Some(out_json) = &opts.out_json {
        if let Some(parent) = out_json.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|source| UpdaterError::Write {
                    path: parent.to_path_buf(),
                    source,
                })?;
            }
        }
        let mut encoded = serde_json::to_string_pretty(&items).map_err(UpdaterError::Serialize)?;
        encoded.push('\n');
        fs::write(out_json, encoded.as_bytes()).map_err(|source| UpdaterError::Write {
            path: out_json.clone(),
            source,
        })?;
    }

    println!(
        "outreach-plan: prepared {} draft candidate(s) (limit={})",
        items.len(),
        opts.limit
    );
    for (idx, item) in items.iter().enumerate() {
        let missing_codes: Vec<&str> = item.missing_topics.iter().map(|t| t.code()).collect();
        println!(
            "  {:>2}. [{}] {} ({}, {}) -> {} | disclosed {}/{} | missing: {}",
            idx + 1,
            item.facility_id,
            item.facility_name,
            item.city,
            item.state,
            item.recipient_email,
            item.disclosed_policies,
            item.total_policies,
            missing_codes.join(", ")
        );
    }

    Ok(items)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutreachIngestReport {
    pub replies_seen: usize,
    pub updated_facilities: Vec<String>,
    pub skipped_autoresponder: usize,
    pub skipped_unmatched: usize,
    pub skipped_no_signals: usize,
}

/// Ingests exported Gmail replies matching `[Ref: <stable_id>]` into verified TOML overrides,
/// updates `data/recovery/outreach_log.json`, and rebuilds affected state shards.
pub fn run_outreach_ingest(
    opts: OutreachIngestOptions,
) -> Result<OutreachIngestReport, UpdaterError> {
    let raw = fs::read_to_string(&opts.input_file).map_err(|source| UpdaterError::Read {
        path: opts.input_file.clone(),
        source,
    })?;
    let replies: Vec<OutreachReplyInput> =
        serde_json::from_str(&raw).map_err(|source| UpdaterError::ParseShard {
            path: opts.input_file.clone(),
            source,
        })?;

    let shards = load_existing_shards(&opts.paths.out_dir)?;
    let mut facility_lookup: BTreeMap<String, (String, Facility)> = BTreeMap::new();
    for (state, catalog) in &shards {
        for facility in &catalog.facilities {
            facility_lookup.insert(facility.stable_id(), (state.clone(), facility.clone()));
        }
    }

    let mut log = OutreachLogFile::load(&opts.log_file)?;
    let mut state_overrides_cache: BTreeMap<String, BTreeMap<String, FacilityOverride>> =
        BTreeMap::new();
    let mut affected_states = BTreeSet::new();
    let mut report = OutreachIngestReport {
        replies_seen: replies.len(),
        ..OutreachIngestReport::default()
    };

    let today = today_utc_iso();
    for reply in replies {
        if is_autoresponder_or_bounce(&reply.sender_email, &reply.subject, &reply.body) {
            report.skipped_autoresponder += 1;
            continue;
        }

        let facility_id = reply
            .facility_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase())
            .or_else(|| extract_ref_id(&reply.subject));

        let Some(fid) = facility_id else {
            report.skipped_unmatched += 1;
            continue;
        };
        let Some((state, facility)) = facility_lookup.get(&fid) else {
            report.skipped_unmatched += 1;
            continue;
        };

        let signals = extract_signals_from_reply(&reply.body);
        if signals.is_empty() {
            report.skipped_no_signals += 1;
            continue;
        }

        let received_date = reply
            .received_date
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&today)
            .to_string();

        let overrides = match state_overrides_cache.entry(state.clone()) {
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::btree_map::Entry::Vacant(e) => {
                let loaded = load_state_overrides(&opts.paths.overrides_dir, state)?;
                e.insert(loaded)
            }
        };

        let entry = overrides
            .entry(fid.clone())
            .or_insert_with(|| FacilityOverride {
                id: fid.clone(),
                name: Some(sanitize_no_em_dash(&facility.name)),
                ..FacilityOverride::default()
            });

        for a in &signals.amenities {
            if !entry.amenities.contains(a) {
                entry.amenities.push(*a);
            }
        }
        if let Some(food) = signals.food {
            entry.food = Some(food);
        }
        for d in &signals.dietary {
            if !entry.dietary.contains(d) {
                entry.dietary.push(*d);
            }
        }
        if let Some(el) = signals.electronics {
            entry.electronics = Some(el);
        }
        if let Some(sm) = signals.smoking {
            entry.smoking = Some(sm);
        }
        if let Some(vp) = signals.vaping {
            entry.vaping = Some(vp);
        }
        if let Some(vis) = signals.visitation {
            entry.visitation = Some(vis);
        }
        if let Some(passes) = signals.offsite_passes {
            entry.offsite_passes = Some(passes);
        }
        if let Some(mat) = signals.mat_policy {
            entry.mat_policy = Some(mat);
        }
        if let Some(pet) = signals.pet_policy {
            entry.pet_policy = Some(pet);
        }
        if let Some(adm) = signals.admission_policy {
            entry.admission_policy = Some(adm);
        }
        if let Some(items) = signals.outside_items {
            entry.outside_items = Some(items);
        }
        if let Some(days) = signals.blackout_days {
            entry.blackout_days = Some(days);
        }
        for acc in &signals.accreditations {
            if !entry.accreditations.contains(acc) {
                entry.accreditations.push(*acc);
            }
        }
        entry.verified_at = Some(received_date.clone());
        let verified_note = build_verified_note(&reply.sender_email, &received_date, &signals);
        entry.notes = Some(verified_note.clone());

        affected_states.insert(state.clone());
        report.updated_facilities.push(fid.clone());

        log.upsert(OutreachLogEntry {
            facility_id: fid,
            state: state.clone(),
            facility_name: sanitize_no_em_dash(&facility.name),
            recipient_email: reply.sender_email.clone(),
            subject: sanitize_no_em_dash(&reply.subject),
            status: OutreachStatus::Ingested,
            updated_at: received_date,
            missing_topics: Vec::new(),
            draft_id: None,
            message_id: reply.message_id.clone(),
            notes: Some(verified_note),
        });
    }

    if !opts.dry_run && !affected_states.is_empty() {
        for (state, overrides) in &state_overrides_cache {
            if affected_states.contains(state) {
                save_state_overrides(&opts.paths.overrides_dir, state, overrides)?;
            }
        }
        log.save(&opts.log_file)?;
        let states_vec: Vec<String> = affected_states.into_iter().collect();
        run_rebuild(&opts.paths, &states_vec)?;
    }

    println!(
        "outreach-ingest: replies={} updated={} skipped_autoresponder={} skipped_unmatched={} skipped_no_signals={}{}",
        report.replies_seen,
        report.updated_facilities.len(),
        report.skipped_autoresponder,
        report.skipped_unmatched,
        report.skipped_no_signals,
        if opts.dry_run { " (dry-run)" } else { "" }
    );

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{
        Address, ElectronicsPolicy, FacilityLifestyle, FoodSituation, MatPolicy, PetPolicy,
        StateCatalog, VisitationPolicy,
    };

    fn sample_facility() -> Facility {
        Facility {
            id: Some("co-80202-mountain-hope-1a2b".to_string()),
            name: "Mountain Hope Recovery".to_string(),
            site_name: None,
            address: Address {
                street: Some("100 Main St".to_string()),
                street2: None,
                city: "Denver".to_string(),
                state: "CO".to_string(),
                zip: "80202".to_string(),
            },
            phone: Some("(303) 555-0100".to_string()),
            website: Some("https://mountainhope.org".to_string()),
            location: None,
            care: Vec::new(),
            settings: vec![Setting::Residential],
            payments: Vec::new(),
            groups: Vec::new(),
            lifestyle: FacilityLifestyle::default(),
            staff_licenses: Vec::new(),
            modalities: Vec::new(),
            staffing_profile: None,
            state_licenses: Vec::new(),
            reviews: None,
            enrichment: None,
        }
    }

    #[test]
    fn extract_emails_filters_junk_and_prioritizes_admissions() {
        let html = r#"
            <a href="mailto:noreply@mountainhope.org">No Reply</a>
            <a href="mailto:privacy@mountainhope.org">Privacy</a>
            <a href="mailto:jane.doe@mountainhope.org">Personal Staff</a>
            <a href="mailto:tim@webdesignagency.com">Web Designer</a>
            <img src="logo@2x.png" />
            <a href="mailto:info@mountainhope.org">Info</a>
            <a href="mailto:admissions@mountainhope.org?subject=Intake">Admissions</a>
            <a href="mailto:help@gmail.com">Off-Domain</a>
            <a href="mailto:error@sentry.io">Sentry</a>
        "#;
        let emails = extract_public_contact_emails(html, Some("www.mountainhope.org"));
        assert_eq!(
            emails,
            vec![
                "admissions@mountainhope.org".to_string(),
                "info@mountainhope.org".to_string(),
            ]
        );
    }

    #[test]
    fn subject_and_ref_id_round_trip_with_zero_em_dashes() {
        let subject = build_outreach_subject(
            "Mountain Hope \u{2014} Denver",
            "co-80202-mountain-hope-1a2b",
        );
        assert!(!subject.contains('\u{2014}'));
        let reply_subject = format!("Re: {subject}");
        assert_eq!(
            extract_ref_id(&reply_subject).as_deref(),
            Some("co-80202-mountain-hope-1a2b")
        );
    }

    #[test]
    fn body_asks_only_for_missing_policies_with_zero_em_dashes() {
        let mut fac = sample_facility();
        fac.lifestyle.mat_policy = Some(MatPolicy::FullMat);
        fac.lifestyle.food = Some(FoodSituation::ChefPrepared);
        let missing = fac.lifestyle.missing_policy_topics();
        assert!(!missing.contains(&PolicyTopic::MatPolicy));
        assert!(!missing.contains(&PolicyTopic::Food));
        assert_eq!(fac.lifestyle.policy_transparency(), (2, 8));

        let body = build_outreach_body(&fac, &missing);
        assert!(!body.contains('\u{2014}'));
        assert!(body.contains("Phones & laptops"));
        assert!(!body.contains("MAT policy:"));
        assert!(!body.contains("Food & dining:"));
    }

    #[test]
    fn quoted_reply_stripping_prevents_false_matches_from_our_own_questions() {
        let raw_reply = "\
Hi Tyler,\n\
We allow cell phones during scheduled hours after a 7-day blackout period.\n\
We support Suboxone and Vivitrol (MAT), and ADA service animals only.\n\
Family visitation is on scheduled visiting hours.\n\
Meals are chef-prepared on-site.\n\
\n\
On Mon, Dec 14, 2026 at 2:00 PM Tyler Dabney <tp@dabney.moe> wrote:\n\
> 1. Outside items: Are sealed snacks, outside food, or family care packages permitted?\n\
> 2. Pets: Are personal pets allowed?\n";

        let signals = extract_signals_from_reply(raw_reply);
        assert_eq!(signals.electronics, Some(ElectronicsPolicy::Scheduled));
        assert_eq!(signals.blackout_days, Some(7));
        assert!(matches!(
            signals.mat_policy,
            Some(MatPolicy::FullMat | MatPolicy::PartialMat)
        ));
        assert_eq!(signals.pet_policy, Some(PetPolicy::ServiceAnimalsOnly));
        assert_eq!(signals.visitation, Some(VisitationPolicy::Scheduled));
        assert_eq!(signals.food, Some(FoodSituation::ChefPrepared));
        // Must NOT pick up outside_items from the quoted prompt!
        assert_eq!(signals.outside_items, None);
    }

    #[test]
    fn outreach_ingest_writes_verified_toml_override_and_rebuilds_shard() {
        let tmp = std::env::temp_dir().join(format!(
            "dabney-outreach-ingest-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        let out_dir = tmp.join("shards");
        let overrides_dir = tmp.join("overrides");
        let log_file = tmp.join("outreach_log.json");
        let replies_file = tmp.join("replies.json");
        fs::create_dir_all(&out_dir).expect("create out_dir");

        let catalog = StateCatalog {
            state: "CO".to_string(),
            retrieved: "2026-12-14".to_string(),
            facilities: vec![sample_facility()],
            staff_network: Vec::new(),
        };
        crate::updater::write_state_shard(&out_dir, &catalog).expect("write shard");

        let replies = vec![
            OutreachReplyInput {
                facility_id: None,
                sender_email: "admissions@mountainhope.org".to_string(),
                received_date: Some("2026-12-15".to_string()),
                subject:
                    "Re: Quick policy verification for Mountain Hope Recovery on dabney.moe [Ref: co-80202-mountain-hope-1a2b]"
                        .to_string(),
                body: "Thanks! Cell phones are allowed during scheduled hours with no blackout period. We offer MAT with Suboxone and Vivitrol, and chef-prepared meals."
                    .to_string(),
                message_id: Some("msg-123".to_string()),
            },
            OutreachReplyInput {
                facility_id: None,
                sender_email: "mailer-daemon@googlemail.com".to_string(),
                received_date: Some("2026-12-15".to_string()),
                subject: "Delivery Status Notification (Failure) [Ref: co-80202-mountain-hope-1a2b]"
                    .to_string(),
                body: "Delivery has failed to these recipients.".to_string(),
                message_id: Some("msg-bounce".to_string()),
            },
        ];
        fs::write(
            &replies_file,
            serde_json::to_string_pretty(&replies).expect("serialize replies"),
        )
        .expect("write replies");

        let report = run_outreach_ingest(OutreachIngestOptions {
            paths: PathsConfig {
                out_dir: out_dir.clone(),
                overrides_dir: overrides_dir.clone(),
                cache_dir: tmp.join("cache"),
            },
            input_file: replies_file,
            log_file: log_file.clone(),
            dry_run: false,
        })
        .expect("ingest succeeds");

        assert_eq!(report.replies_seen, 2);
        assert_eq!(report.skipped_autoresponder, 1);
        assert_eq!(
            report.updated_facilities,
            vec!["co-80202-mountain-hope-1a2b".to_string()]
        );

        let rebuilt: StateCatalog = serde_json::from_str(
            &fs::read_to_string(out_dir.join("CO.json")).expect("read rebuilt CO.json"),
        )
        .expect("parse rebuilt shard");
        let fac = &rebuilt.facilities[0];
        assert_eq!(
            fac.lifestyle.electronics,
            Some(ElectronicsPolicy::Scheduled)
        );
        assert_eq!(fac.lifestyle.blackout_days, Some(0));
        assert!(matches!(
            fac.lifestyle.mat_policy,
            Some(MatPolicy::FullMat | MatPolicy::PartialMat)
        ));
        assert_eq!(fac.lifestyle.food, Some(FoodSituation::ChefPrepared));
        assert!(fac
            .enrichment
            .as_ref()
            .is_some_and(|m| m.verified_at.as_deref() == Some("2026-12-15")));
        assert!(fac
            .lifestyle
            .notes
            .as_deref()
            .is_some_and(|n| !n.contains('\u{2014}') && n.contains("mountainhope.org")));

        let saved_log = OutreachLogFile::load(&log_file).expect("load log");
        assert_eq!(saved_log.entries.len(), 1);
        assert_eq!(saved_log.entries[0].status, OutreachStatus::Ingested);

        let _ = fs::remove_dir_all(&tmp);
    }
}
