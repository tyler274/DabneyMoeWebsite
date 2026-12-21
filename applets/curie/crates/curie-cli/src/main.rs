//! Typed offline CLI for Curie synthetic sample generation and CGM validation.

mod gen_lingo;
mod validate_cgm;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "curie-cli",
    about = "Offline CLI for Curie synthetic sample generation and CGM export validation"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Write deterministic synthetic 6-month Abbott Lingo trace and check-in CSVs.
    GenSampleLingo {
        /// Output directory for `sample-lingo-6mo.csv` and `sample-lingo-6mo-checkins.csv`.
        #[arg(long, value_name = "DIR")]
        out_dir: PathBuf,
    },
    /// Validate a local CGM/BGM export or built-in synthetic sample completely offline.
    ValidateCgm(Box<ValidateCgmArgs>),
}

#[derive(Debug, Args)]
struct ValidateCgmArgs {
    /// Local glucose export file path (.csv, .xml, or .json).
    input: Option<String>,
    /// Use built-in synthetic 6-month Abbott Lingo CSV fixture.
    #[arg(long)]
    sample_lingo: bool,
    /// Use built-in synthetic Health Connect JSON fixture.
    #[arg(long)]
    sample_health_connect: bool,
    /// Use built-in synthetic Apple Health XML fixture.
    #[arg(long)]
    sample_apple_health: bool,
    /// Override monitor detection (for example `abbott-lingo`, `dexcom-clarity`).
    #[arg(long)]
    monitor: Option<String>,
    /// Trailing summary window (`24h`, `3d`, `7d`, `14d`, `30d`, `90d`, `all`).
    #[arg(long)]
    window: Option<String>,
    /// Print local calendar-day summary table.
    #[arg(long)]
    daily: bool,
    /// Print sustained ATTD episodes (>=15m) and 15-min velocity (RoC).
    #[arg(long)]
    episodes: bool,
    /// Print continuous sensor wear sessions and gaps (>=2h).
    #[arg(long)]
    sessions: bool,
    /// Print trailing 14-day vs prior 14-day comparison table.
    #[arg(long)]
    compare: bool,
    /// Print target-range alert evaluation, custom TIR/TBR/TAR, and breaches.
    #[arg(long)]
    alerts: bool,
    /// Override target low alert threshold (mg/dL).
    #[arg(long)]
    target_low: Option<String>,
    /// Override target high alert threshold (mg/dL).
    #[arg(long)]
    target_high: Option<String>,
    /// Override urgent low alert threshold (mg/dL).
    #[arg(long)]
    urgent_low: Option<String>,
    /// Override urgent high alert threshold (mg/dL).
    #[arg(long)]
    urgent_high: Option<String>,
    /// Write local-only clinician Markdown brief (keep outside Git).
    #[arg(long)]
    brief: Option<String>,
    /// Write normalized `dabney.health_bridge.v1` JSON locally (keep outside Git).
    #[arg(long)]
    export_bridge_json: Option<String>,
    /// Emit machine-readable JSON diagnostics, summary, and analytics to stdout.
    #[arg(long)]
    json: bool,
}

impl ValidateCgmArgs {
    fn to_raw_args(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(input) = &self.input {
            out.push(input.clone());
        }
        if self.sample_lingo {
            out.push("--sample-lingo".to_string());
        }
        if self.sample_health_connect {
            out.push("--sample-health-connect".to_string());
        }
        if self.sample_apple_health {
            out.push("--sample-apple-health".to_string());
        }
        if let Some(v) = &self.monitor {
            out.push("--monitor".to_string());
            out.push(v.clone());
        }
        if let Some(v) = &self.window {
            out.push("--window".to_string());
            out.push(v.clone());
        }
        if self.daily {
            out.push("--daily".to_string());
        }
        if self.episodes {
            out.push("--episodes".to_string());
        }
        if self.sessions {
            out.push("--sessions".to_string());
        }
        if self.compare {
            out.push("--compare".to_string());
        }
        if self.alerts {
            out.push("--alerts".to_string());
        }
        if let Some(v) = &self.target_low {
            out.push("--target-low".to_string());
            out.push(v.clone());
        }
        if let Some(v) = &self.target_high {
            out.push("--target-high".to_string());
            out.push(v.clone());
        }
        if let Some(v) = &self.urgent_low {
            out.push("--urgent-low".to_string());
            out.push(v.clone());
        }
        if let Some(v) = &self.urgent_high {
            out.push("--urgent-high".to_string());
            out.push(v.clone());
        }
        if let Some(v) = &self.brief {
            out.push("--brief".to_string());
            out.push(v.clone());
        }
        if let Some(v) = &self.export_bridge_json {
            out.push("--export-bridge-json".to_string());
            out.push(v.clone());
        }
        if self.json {
            out.push("--json".to_string());
        }
        out
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Commands::GenSampleLingo { out_dir } => match gen_lingo::write_sample_lingo(&out_dir) {
            Ok((trace_rows, checkin_rows)) => {
                println!(
                    "Wrote {} ({trace_rows} readings) and {} ({checkin_rows} check-ins) to {}",
                    gen_lingo::TRACE_FILE,
                    gen_lingo::CHECKINS_FILE,
                    out_dir.display()
                );
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!(
                    "Failed to generate sample Lingo files in `{}`: {err}",
                    out_dir.display()
                );
                ExitCode::from(1)
            }
        },
        Commands::ValidateCgm(args) => {
            let raw = args.to_raw_args();
            validate_cgm::run(&raw)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gen_sample_lingo_matches_committed_fixtures_byte_for_byte() {
        let (trace_csv, checkins_csv) = gen_lingo::generate_sample_lingo();
        assert_eq!(
            trace_csv,
            include_str!("../../ui-cgm/data/sample-lingo-6mo.csv"),
            "trace CSV must match committed sample-lingo-6mo.csv byte for byte"
        );
        assert_eq!(
            checkins_csv,
            include_str!("../../ui-cgm/data/sample-lingo-6mo-checkins.csv"),
            "check-ins CSV must match committed sample-lingo-6mo-checkins.csv byte for byte"
        );
    }

    #[test]
    fn clap_parses_gen_sample_lingo_and_validate_cgm() {
        let gen_cli = Cli::try_parse_from(["curie-cli", "gen-sample-lingo", "--out-dir", "/tmp/x"])
            .expect("parse gen-sample-lingo");
        assert!(matches!(gen_cli.command, Commands::GenSampleLingo { .. }));

        let val_cli = Cli::try_parse_from([
            "curie-cli",
            "validate-cgm",
            "--sample-lingo",
            "--window",
            "14d",
            "--alerts",
            "--json",
        ])
        .expect("parse validate-cgm");
        match val_cli.command {
            Commands::ValidateCgm(args) => {
                assert_eq!(
                    args.to_raw_args(),
                    vec!["--sample-lingo", "--window", "14d", "--alerts", "--json"]
                );
            }
            Commands::GenSampleLingo { .. } => panic!("expected ValidateCgm"),
        }
    }

    #[test]
    fn validate_cgm_sample_lingo_json_succeeds() {
        let rc = validate_cgm::run(&[
            "--sample-lingo".to_string(),
            "--window".to_string(),
            "14d".to_string(),
            "--json".to_string(),
        ]);
        assert_eq!(rc, ExitCode::SUCCESS);
    }
}
