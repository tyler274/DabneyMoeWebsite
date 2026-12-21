//! CLI for Voice Lab runtime verification, staging, rebuild, and snapshot inspection.

mod staging;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use voice_lab_core::{engine_name, snapshot};

#[derive(Parser)]
#[command(name = "voice-lab-cli", about = "Voice Lab runtime and snapshot tools")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Verify the pinned five-file Voice Lab runtime bundle offline.
    CheckRuntime {
        /// Directory containing controller.wasm, audiocpp_cli.{js,wasm}, target.wav, notices.txt.
        #[arg(long, default_value = "crates/web/runner/runtime")]
        dir: PathBuf,
        /// Emit machine-readable JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Print summary metrics from the embedded verified Voice Lab snapshot.
    SnapshotSummary {
        /// Emit machine-readable JSON output.
        #[arg(long)]
        json: bool,
    },
    /// Stage a verified five-file Voice Lab runtime bundle offline.
    Stage {
        /// Output of rebuild with the path-remapped OmniVoice build.
        lab: PathBuf,
        /// Extracted v1 release root or original voice-lab-v1.zip.
        release: PathBuf,
        /// Emscripten 6.0.9 share/emscripten directory used for the build.
        #[arg(long)]
        emscripten: PathBuf,
        /// Destination directory (refuses to replace existing paths).
        #[arg(long, default_value = "target/voice-runtime")]
        output: PathBuf,
        /// Website repository root containing LICENSE and crates/web/runner/.
        #[arg(long, default_value = ".")]
        repo_root: PathBuf,
    },
    /// Rebuild the pinned OmniVoice browser build from local Git objects.
    Rebuild {
        /// Approved VL3 checkout.
        src: PathBuf,
        /// Unused destination directory outside src.
        dst: PathBuf,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Commands::CheckRuntime { dir, json } => {
            let report = staging::verify_runtime_dir(&dir)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                for entry in report {
                    println!("ok {} ({} bytes) {}", entry.name, entry.bytes, entry.sha256);
                }
            }
        }
        Commands::SnapshotSummary { json } => {
            let data = snapshot();
            if json {
                println!("{}", serde_json::to_string_pretty(&data)?);
            } else {
                for engine in &data.engines {
                    println!(
                        "{}: warm {:.3} s (RTF {:.3}, {} flags), paced {:.3} s, cold {:.3} s",
                        engine_name(&engine.id),
                        engine.full.median_first_s,
                        engine.full.median_rtf,
                        engine.full.asr_mismatches,
                        engine.paced.median_first_s,
                        engine.cold.median_first_s
                    );
                }
                println!(
                    "live replays: {}, listening lines: {}",
                    data.live.len(),
                    data.lines.len()
                );
            }
        }
        Commands::Stage {
            lab,
            release,
            emscripten,
            output,
            repo_root,
        } => {
            staging::stage_bundle(&repo_root, &lab, &release, &emscripten, &output)?;
            println!("Verified five-file Voice Lab bundle for dabney.moe. No weights included.");
        }
        Commands::Rebuild { src, dst } => {
            staging::rebuild_lab(&src, &dst)?;
        }
    }
    Ok(())
}
