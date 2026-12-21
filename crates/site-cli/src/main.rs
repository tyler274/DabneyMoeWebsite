//! Unified Rust CLI replacing standalone CI/ownership/SkillSpector Python scripts.

#![forbid(unsafe_code)]

mod ci_scope;
mod skillscan;
mod update_ownership;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "site-cli",
    about = "Unified CI scope, ownership metrics, and SkillSpector static-scan CLI for dabney.moe"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Select which CI jobs a change needs (`build`, `desktop`, `android`).
    CiScope,
    /// Generate deterministic code-ownership metrics JSON from live git blame.
    UpdateOwnership(update_ownership::Args),
    /// Static-only SkillSpector runner for agent instructions and skills.
    Skillscan(SkillscanArgs),
}

#[derive(Debug, clap::Args)]
struct SkillscanArgs {
    /// Root directory containing files to scan.
    #[arg(long, default_value = "/scan")]
    scan_root: PathBuf,
    /// NUL-delimited file listing to consider.
    #[arg(long, default_value = "/files")]
    files_list: PathBuf,
    /// Directory where JSON/log reports and summary.json are written.
    #[arg(long, default_value = "/reports")]
    reports_dir: PathBuf,
    /// SkillSpector executable name or path.
    #[arg(long, default_value = "skillspector")]
    skillspector_bin: String,
    /// Per-target scan timeout in seconds.
    #[arg(long, default_value_t = 180)]
    timeout_secs: u64,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let code = match cli.command {
        Commands::CiScope => ci_scope::run_from_env(),
        Commands::UpdateOwnership(args) => update_ownership::run(args),
        Commands::Skillscan(args) => skillscan::run(&skillscan::Config {
            scan_root: args.scan_root,
            files_list: args.files_list,
            reports_dir: args.reports_dir,
            skillspector_bin: args.skillspector_bin,
            timeout_secs: args.timeout_secs,
        }),
    };
    ExitCode::from(code as u8)
}
