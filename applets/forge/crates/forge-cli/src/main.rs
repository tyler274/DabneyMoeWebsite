//! `forge-cli`: offline administration, configuration validation, webhook
//! verification, issue-key matching, and read-only queue inspection for
//! `applets/forge/`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bytes::Bytes;
use clap::{Args, Parser, Subcommand};
use forge_linear_sync::domain::{Authority, Forge, IssueKeyMatcher, RepoPath, TeamKey};
use forge_linear_sync::verify::{auth_header, verify, Secret};
use http::{HeaderMap, HeaderName, HeaderValue};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Debug, Parser)]
#[command(
    name = "forge-cli",
    about = "Offline validation and inspection CLI for dabney-forge and forge-linear-sync"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Validate a `forge-linear-sync` JSON configuration file without reading secret values.
    ValidateSyncConfig(ValidateConfigArgs),
    /// Validate and normalize a `owner/name` repository path.
    CheckRepoName(CheckRepoArgs),
    /// Extract configured Linear issue keys from free text (branch name, PR title, or body).
    MatchKeys(MatchKeysArgs),
    /// Verify a stored webhook body against a signature or token using an env var secret.
    VerifyWebhook(VerifyWebhookArgs),
    /// Print read-only status counts from a `forge-linear-sync` SQLite queue database.
    InspectQueue(InspectQueueArgs),
    /// Emit a sanitized example `sync.json` referencing environment variable names only.
    ExampleConfig(ExampleConfigArgs),
}

#[derive(Debug, Args)]
struct ValidateConfigArgs {
    #[arg(long)]
    config: PathBuf,
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct CheckRepoArgs {
    #[arg(long)]
    name: String,
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct MatchKeysArgs {
    /// Comma-separated Linear team keys (for example: `DAB,COD,TYL`).
    #[arg(long)]
    teams: String,
    #[arg(long)]
    text: String,
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct VerifyWebhookArgs {
    #[arg(long)]
    forge: Forge,
    #[arg(long)]
    body_file: PathBuf,
    #[arg(long)]
    signature: String,
    #[arg(long, default_value = "FORGE_WEBHOOK_SECRET")]
    secret_env: String,
}

#[derive(Debug, Args)]
struct InspectQueueArgs {
    #[arg(long)]
    db: PathBuf,
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct ExampleConfigArgs {
    #[arg(long)]
    out: Option<PathBuf>,
}

#[derive(Debug, Deserialize)]
struct RawRepoConfig {
    forge: Forge,
    path: String,
    authority: Authority,
    default_branch: String,
    secret_envs: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct RawSyncConfig {
    teams: Vec<String>,
    repos: Vec<RawRepoConfig>,
    linear_endpoint: Url,
    linear_api_key_env: String,
    #[serde(default)]
    max_attempts: Option<u32>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
struct ConfigSummary {
    valid: bool,
    teams: Vec<String>,
    repo_count: usize,
    canonical_repo_count: usize,
    external_repo_count: usize,
    linear_endpoint: String,
    referenced_env_vars: Vec<String>,
    max_attempts: u32,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
struct QueueSummary {
    pending: u64,
    processing: u64,
    done: u64,
    dead: u64,
    deliveries: u64,
}

fn validate_env_name(name: &str) -> Result<(), String> {
    let valid = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        && !name.as_bytes()[0].is_ascii_digit();
    if valid {
        Ok(())
    } else {
        Err(format!(
            "invalid environment variable name {name:?}: expected uppercase ASCII letters, digits, or underscore"
        ))
    }
}

fn validate_sync_config(path: &Path) -> Result<ConfigSummary, String> {
    let text = fs::read_to_string(path)
        .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
    let raw: RawSyncConfig = serde_json::from_str(&text)
        .map_err(|err| format!("invalid JSON in {}: {err}", path.display()))?;

    if raw.teams.is_empty() {
        return Err("`teams` must contain at least one team key".to_string());
    }
    let mut teams = Vec::with_capacity(raw.teams.len());
    for key in &raw.teams {
        teams.push(
            TeamKey::parse(key)
                .map_err(|err| err.to_string())?
                .as_str()
                .to_owned(),
        );
    }

    if !matches!(raw.linear_endpoint.scheme(), "https" | "http") {
        return Err(format!(
            "invalid `linear_endpoint` scheme {:?}: expected http or https",
            raw.linear_endpoint.scheme()
        ));
    }
    validate_env_name(&raw.linear_api_key_env)?;

    let mut env_vars = BTreeSet::new();
    env_vars.insert(raw.linear_api_key_env.clone());

    let mut canonical_repo_count = 0usize;
    let mut external_repo_count = 0usize;
    let mut seen_repos = BTreeSet::new();

    for repo in &raw.repos {
        let normalized = RepoPath::parse(&repo.path).map_err(|err| err.to_string())?;
        if !seen_repos.insert((repo.forge, normalized.as_str().to_owned())) {
            return Err(format!(
                "duplicate repository entry for {}:{}",
                repo.forge,
                normalized.as_str()
            ));
        }
        if repo.default_branch.trim().is_empty() {
            return Err(format!(
                "empty `default_branch` for {}:{}",
                repo.forge,
                normalized.as_str()
            ));
        }
        if repo.secret_envs.is_empty() {
            return Err(format!(
                "empty `secret_envs` for {}:{}",
                repo.forge,
                normalized.as_str()
            ));
        }
        for env_name in &repo.secret_envs {
            validate_env_name(env_name)?;
            env_vars.insert(env_name.clone());
        }
        match repo.authority {
            Authority::Canonical => canonical_repo_count += 1,
            Authority::External => external_repo_count += 1,
        }
    }

    let max_attempts = raw.max_attempts.unwrap_or(8);
    if max_attempts == 0 {
        return Err("`max_attempts` must be >= 1".to_string());
    }

    Ok(ConfigSummary {
        valid: true,
        teams,
        repo_count: raw.repos.len(),
        canonical_repo_count,
        external_repo_count,
        linear_endpoint: raw.linear_endpoint.to_string(),
        referenced_env_vars: env_vars.into_iter().collect(),
        max_attempts,
    })
}

fn match_keys(teams_csv: &str, text: &str) -> Result<Vec<String>, String> {
    let mut teams = Vec::new();
    for raw in teams_csv.split(',') {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        teams.push(TeamKey::parse(trimmed).map_err(|err| err.to_string())?);
    }
    if teams.is_empty() {
        return Err("at least one team key is required in --teams".to_string());
    }
    let matcher = IssueKeyMatcher::new(teams);
    Ok(matcher
        .find_in(text)
        .into_iter()
        .map(|k| k.to_string())
        .collect())
}

fn inspect_queue(db_path: &Path) -> Result<QueueSummary, String> {
    if !db_path.exists() {
        return Err(format!("database file not found: {}", db_path.display()));
    }
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|err| format!("failed to open {} read-only: {err}", db_path.display()))?;

    let count_status = |status: &str| -> Result<u64, String> {
        conn.query_row(
            "SELECT COUNT(*) FROM events WHERE status = ?1",
            [status],
            |row| row.get::<_, i64>(0),
        )
        .map(|n| n.max(0) as u64)
        .map_err(|err| format!("failed to query events({status}): {err}"))
    };

    let deliveries = conn
        .query_row("SELECT COUNT(*) FROM deliveries", [], |row| {
            row.get::<_, i64>(0)
        })
        .map(|n| n.max(0) as u64)
        .map_err(|err| format!("failed to query deliveries: {err}"))?;

    Ok(QueueSummary {
        pending: count_status("pending")?,
        processing: count_status("processing")?,
        done: count_status("done")?,
        dead: count_status("dead")?,
        deliveries,
    })
}

fn example_config_json() -> String {
    serde_json::to_string_pretty(&serde_json::json!({
        "teams": ["DAB", "COD", "TYL"],
        "repos": [
            {
                "forge": "dabney",
                "path": "tyler274/dabney-moe-website",
                "authority": "canonical",
                "default_branch": "main",
                "secret_envs": ["DABNEY_FORGE_WEBHOOK_SECRET"]
            },
            {
                "forge": "forgejo",
                "path": "tyler274/example-mirror",
                "authority": "external",
                "default_branch": "main",
                "secret_envs": ["CODEBERG_WEBHOOK_SECRET"]
            }
        ],
        "linear_endpoint": "https://api.linear.app/graphql",
        "linear_api_key_env": "LINEAR_API_KEY",
        "max_attempts": 8
    }))
    .expect("serialize example config")
}

fn run(cli: Cli) -> Result<(), String> {
    match cli.command {
        Commands::ValidateSyncConfig(args) => {
            let summary = validate_sync_config(&args.config)?;
            if args.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&summary)
                        .map_err(|err| format!("serialize error: {err}"))?
                );
            } else {
                println!(
                    "OK: {} team(s), {} repo(s) ({} canonical, {} external), max_attempts={}, env_vars={}",
                    summary.teams.len(),
                    summary.repo_count,
                    summary.canonical_repo_count,
                    summary.external_repo_count,
                    summary.max_attempts,
                    summary.referenced_env_vars.join(",")
                );
            }
        }
        Commands::CheckRepoName(args) => {
            let parsed = RepoPath::parse(&args.name).map_err(|err| err.to_string())?;
            if args.json {
                println!(
                    "{}",
                    serde_json::json!({ "valid": true, "normalized": parsed.as_str() })
                );
            } else {
                println!("{}", parsed.as_str());
            }
        }
        Commands::MatchKeys(args) => {
            let keys = match_keys(&args.teams, &args.text)?;
            if args.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&keys)
                        .map_err(|err| format!("serialize error: {err}"))?
                );
            } else {
                for key in keys {
                    println!("{key}");
                }
            }
        }
        Commands::VerifyWebhook(args) => {
            let secret_val = std::env::var(&args.secret_env)
                .map_err(|_| format!("environment variable {} is not set", args.secret_env))?;
            let body =
                Bytes::from(fs::read(&args.body_file).map_err(|err| {
                    format!("failed to read {}: {err}", args.body_file.display())
                })?);
            let mut headers = HeaderMap::new();
            let header_name = HeaderName::from_static(auth_header(args.forge));
            let header_val = HeaderValue::from_str(&args.signature)
                .map_err(|err| format!("invalid signature header value: {err}"))?;
            headers.insert(header_name, header_val);
            let repo = RepoPath::parse("cli/offline-check").expect("valid synthetic repo path");
            let secrets = [Secret::new(secret_val)];
            let matched = verify(args.forge, &headers, body, [(&repo, secrets.as_slice())])
                .map_err(|err| format!("signature verification failed: {err}"))?;
            println!(
                "OK: verified {} bytes for {}",
                matched.body().len(),
                args.forge
            );
        }
        Commands::InspectQueue(args) => {
            let summary = inspect_queue(&args.db)?;
            if args.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&summary)
                        .map_err(|err| format!("serialize error: {err}"))?
                );
            } else {
                println!(
                    "queue: pending={} processing={} done={} dead={} deliveries={}",
                    summary.pending,
                    summary.processing,
                    summary.done,
                    summary.dead,
                    summary.deliveries
                );
            }
        }
        Commands::ExampleConfig(args) => {
            let text = format!("{}\n", example_config_json());
            if let Some(out) = args.out {
                fs::write(&out, &text)
                    .map_err(|err| format!("failed to write {}: {err}", out.display()))?;
                println!("wrote {}", out.display());
            } else {
                print!("{text}");
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_linear_sync::queue::EventStore;
    use forge_linear_sync::verify::sign_hex;

    #[test]
    fn cli_parses_subcommands() {
        let parsed = Cli::try_parse_from([
            "forge-cli",
            "validate-sync-config",
            "--config",
            "sync.json",
            "--json",
        ])
        .expect("parse validate-sync-config");
        assert!(matches!(parsed.command, Commands::ValidateSyncConfig(_)));

        let parsed = Cli::try_parse_from([
            "forge-cli",
            "match-keys",
            "--teams",
            "DAB,COD",
            "--text",
            "feat: dab-690 and SHA-256",
        ])
        .expect("parse match-keys");
        assert!(matches!(parsed.command, Commands::MatchKeys(_)));
    }

    #[test]
    fn validates_repo_example_sync_config_and_rejects_bad_configs() {
        let example = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../selfhost/serv00/sync.json.example");
        let summary = validate_sync_config(&example).expect("repo example valid");
        assert!(summary.valid);
        assert_eq!(summary.teams, vec!["COD", "TYL"]);
        assert!(summary.repo_count >= 1);

        let dir = tempfile::tempdir().expect("tempdir");
        let dup = dir.path().join("dup.json");
        fs::write(
            &dup,
            r#"{
              "teams": ["DAB"],
              "repos": [
                {"forge": "dabney", "path": "Tyler/Repo.git", "authority": "canonical", "default_branch": "main", "secret_envs": ["HOOK_A"]},
                {"forge": "dabney", "path": "tyler/repo", "authority": "external", "default_branch": "main", "secret_envs": ["HOOK_B"]}
              ],
              "linear_endpoint": "https://api.linear.app/graphql",
              "linear_api_key_env": "LINEAR_API_KEY"
            }"#,
        )
        .expect("write dup");
        assert!(validate_sync_config(&dup)
            .expect_err("duplicate must fail")
            .contains("duplicate repository"));

        let bad_env = dir.path().join("bad-env.json");
        fs::write(
            &bad_env,
            r#"{
              "teams": ["DAB"],
              "repos": [],
              "linear_endpoint": "https://api.linear.app/graphql",
              "linear_api_key_env": "not-an-env-name"
            }"#,
        )
        .expect("write bad env");
        assert!(validate_sync_config(&bad_env)
            .expect_err("bad env name must fail")
            .contains("invalid environment variable name"));
    }

    #[test]
    fn example_config_round_trips_through_validator() {
        let dir = tempfile::tempdir().expect("tempdir");
        let out = dir.path().join("sync.example.json");
        fs::write(&out, example_config_json()).expect("write example");
        let summary = validate_sync_config(&out).expect("example validates");
        assert_eq!(summary.canonical_repo_count, 1);
        assert_eq!(summary.external_repo_count, 1);
    }

    #[test]
    fn match_keys_ignores_non_team_tokens() {
        let keys =
            match_keys("DAB,COD", "Refs dab-690, COD-103, UTF-8, SHA-256").expect("match keys");
        assert_eq!(keys, vec!["COD-103", "DAB-690"]);
    }

    #[test]
    fn verify_webhook_round_trips_offline_hmac() {
        let body = Bytes::from_static(br#"{"action":"opened"}"#);
        let secret = Secret::new("fixture-only-not-a-real-secret".to_string());
        let sig = sign_hex(&secret, &body);
        let repo = RepoPath::parse("cli/offline-check").expect("valid synthetic repo path");
        let mut headers = HeaderMap::new();
        headers.insert(
            HeaderName::from_static(auth_header(Forge::Dabney)),
            HeaderValue::from_str(&sig).expect("header value"),
        );
        let secrets = [secret.clone()];
        let verified = verify(
            Forge::Dabney,
            &headers,
            body.clone(),
            [(&repo, secrets.as_slice())],
        )
        .expect("valid signature");
        assert_eq!(verified.body().as_ref(), body.as_ref());

        let mut bad_headers = HeaderMap::new();
        bad_headers.insert(
            HeaderName::from_static(auth_header(Forge::Dabney)),
            HeaderValue::from_static("deadbeef"),
        );
        assert!(verify(
            Forge::Dabney,
            &bad_headers,
            body,
            [(&repo, secrets.as_slice())],
        )
        .is_err());
    }

    #[test]
    fn inspect_queue_reads_sqlite_store_read_only() {
        let dir = tempfile::tempdir().expect("tempdir");
        let db = dir.path().join("queue.sqlite");
        let _store = EventStore::open(&db).expect("create schema");
        let summary = inspect_queue(&db).expect("inspect read-only");
        assert_eq!(
            summary,
            QueueSummary {
                pending: 0,
                processing: 0,
                done: 0,
                dead: 0,
                deliveries: 0,
            }
        );
    }
}
