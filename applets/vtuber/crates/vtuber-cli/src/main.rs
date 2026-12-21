use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use serde::Serialize;
use sha2::{Digest, Sha256};

const MAX_AHA_GLB_BYTES: u64 = 35 * 1024 * 1024;

const LEAK_PREFIXES: &[&str] = &[
    "/home/",
    "/Users/",
    "/root/",
    "/nix/store/",
    "/tmp/",
    "\\Users\\",
];

const MEDIA_FILES: &[&str] = &[
    "sha256.min.js",
    "libflac.min.wasm.js",
    "libflac.min.wasm.wasm",
    "codec-licenses.txt",
];

#[derive(Parser)]
#[command(
    name = "vtuber-cli",
    about = "Offline verification CLI for Dabney VTuber Studio assets, checksums, leaks, and Ayagami pins"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Verify SHA256SUMS entries inside a directory (strictly refusing traversal or symlinks).
    CheckChecksums {
        #[arg(long, default_value = "public/vtuber/studio/aha")]
        dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Scan published renderer and aha files for local filesystem path leaks.
    ScanLeaks {
        #[arg(long, default_value = "public/vtuber/studio")]
        studio: PathBuf,
        #[arg(long)]
        cwd: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Validate aha/rig.json JSON integrity and aha/aha.glb size budget.
    CheckRig {
        #[arg(long, default_value = "public/vtuber/studio")]
        studio: PathBuf,
        #[arg(long, default_value_t = MAX_AHA_GLB_BYTES)]
        max_glb_bytes: u64,
        #[arg(long)]
        json: bool,
    },
    /// Verify offline vendored media/codec files and licenses exist and are non-empty.
    CheckMedia {
        #[arg(long, default_value = "public/vtuber/studio/media")]
        media: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Verify Ayagami commit pin parity across Cargo.toml, sync script, and demo NOTICE.txt.
    SyncCheck {
        #[arg(long, default_value = "applets/vtuber/crates/vtuber-studio/Cargo.toml")]
        cargo_toml: PathBuf,
        #[arg(long, default_value = "scripts/sync-ayagami-demo.sh")]
        sync_script: PathBuf,
        #[arg(long, default_value = "public/vtuber/demo/NOTICE.txt")]
        notice: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Run all offline VTuber Studio checks against a repository root.
    CheckAll {
        #[arg(long, default_value = ".")]
        root: PathBuf,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Serialize)]
struct CheckReport {
    check: &'static str,
    ok: bool,
    checked: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn is_safe_relative_name(name: &str) -> bool {
    if name.is_empty() || name.contains('\0') {
        return false;
    }
    let path = Path::new(name);
    if path.is_absolute() {
        return false;
    }
    path.components().all(|c| matches!(c, Component::Normal(_)))
}

fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn check_checksums(dir: &Path) -> Result<CheckReport> {
    let sums_path = dir.join("SHA256SUMS");
    let raw = fs::read_to_string(&sums_path)
        .with_context(|| format!("failed reading {}", sums_path.display()))?;
    let mut checked = 0usize;
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.splitn(2, "  ");
        let expected = parts
            .next()
            .context("missing digest in SHA256SUMS")?
            .trim()
            .to_ascii_lowercase();
        let rel = parts.next().with_context(|| {
            format!(
                "invalid SHA256SUMS line {}: expected two-space separator",
                idx + 1
            )
        })?;
        if !is_valid_sha256_hex(&expected) {
            bail!("invalid SHA-256 hex digest on line {}", idx + 1);
        }
        if !is_safe_relative_name(rel) {
            bail!("unsafe relative path in SHA256SUMS line {}: {rel}", idx + 1);
        }
        let target = dir.join(rel);
        let meta = fs::symlink_metadata(&target)
            .with_context(|| format!("missing checksum target {}", target.display()))?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            bail!(
                "checksum target must be a regular non-symlink file: {}",
                target.display()
            );
        }
        let bytes =
            fs::read(&target).with_context(|| format!("failed reading {}", target.display()))?;
        let actual = sha256_hex(&bytes);
        if actual != expected {
            bail!("SHA-256 mismatch for {rel}: expected {expected}, got {actual}");
        }
        checked += 1;
    }
    if checked == 0 {
        bail!("SHA256SUMS contained zero entries: {}", sums_path.display());
    }
    Ok(CheckReport {
        check: "check-checksums",
        ok: true,
        checked,
        detail: Some(format!("{checked} file(s) verified")),
    })
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

fn scan_leaks(studio: &Path, cwd: Option<&Path>) -> Result<CheckReport> {
    let mut targets = vec![studio.join("renderer.js"), studio.join("renderer_bg.wasm")];
    let aha_dir = studio.join("aha");
    let mut aha_entries: Vec<PathBuf> = fs::read_dir(&aha_dir)
        .with_context(|| format!("failed reading {}", aha_dir.display()))?
        .filter_map(|e| e.ok().map(|v| v.path()))
        .filter(|p| p.is_file())
        .collect();
    aha_entries.sort();
    targets.extend(aha_entries);

    let mut needles: Vec<Vec<u8>> = LEAK_PREFIXES
        .iter()
        .map(|s| s.as_bytes().to_vec())
        .collect();
    let effective_cwd = match cwd {
        Some(p) => fs::canonicalize(p).ok().or_else(|| Some(p.to_path_buf())),
        None => std::env::current_dir().ok(),
    };
    if let Some(ref c) = effective_cwd {
        let raw = c.as_os_str().to_string_lossy();
        if c.is_absolute() && raw.len() > 1 {
            needles.push(raw.as_bytes().to_vec());
        }
    }

    let mut checked = 0usize;
    for path in &targets {
        let data = fs::read(path).with_context(|| format!("failed reading {}", path.display()))?;
        for needle in &needles {
            if contains_subslice(&data, needle) {
                bail!(
                    "local path leak {:?} found in {}",
                    String::from_utf8_lossy(needle),
                    path.display()
                );
            }
        }
        checked += 1;
    }
    Ok(CheckReport {
        check: "scan-leaks",
        ok: true,
        checked,
        detail: Some(format!("{checked} file(s) clean")),
    })
}

fn check_rig(studio: &Path, max_glb_bytes: u64) -> Result<CheckReport> {
    let rig_path = studio.join("aha/rig.json");
    let glb_path = studio.join("aha/aha.glb");
    let rig_text = fs::read_to_string(&rig_path)
        .with_context(|| format!("failed reading {}", rig_path.display()))?;
    let val: serde_json::Value = serde_json::from_str(&rig_text)
        .with_context(|| format!("invalid JSON in {}", rig_path.display()))?;
    if !val.is_object() {
        bail!(
            "{} must contain a top-level JSON object",
            rig_path.display()
        );
    }
    let glb_meta =
        fs::metadata(&glb_path).with_context(|| format!("missing {}", glb_path.display()))?;
    let size = glb_meta.len();
    if size == 0 {
        bail!("{} is empty", glb_path.display());
    }
    if size > max_glb_bytes {
        bail!(
            "{} size {size} bytes exceeds budget {max_glb_bytes} bytes",
            glb_path.display()
        );
    }
    Ok(CheckReport {
        check: "check-rig",
        ok: true,
        checked: 2,
        detail: Some(format!("aha.glb={size} bytes (budget {max_glb_bytes})")),
    })
}

fn check_media(media: &Path) -> Result<CheckReport> {
    let mut checked = 0usize;
    for name in MEDIA_FILES {
        let p = media.join(name);
        let meta =
            fs::metadata(&p).with_context(|| format!("missing media asset {}", p.display()))?;
        if !meta.is_file() || meta.len() == 0 {
            bail!(
                "media asset must be non-empty regular file: {}",
                p.display()
            );
        }
        checked += 1;
    }
    Ok(CheckReport {
        check: "check-media",
        ok: true,
        checked,
        detail: Some(format!("{checked} media file(s) present")),
    })
}

fn extract_hex_40(line: &str, key: &str) -> Option<String> {
    let pos = line.find(key)?;
    let rest = &line[pos + key.len()..];
    let candidate = rest.trim_start_matches([' ', '=', '"', '\'']);
    if candidate.len() >= 40 {
        let sha = &candidate[..40];
        if sha.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(sha.to_ascii_lowercase());
        }
    }
    None
}

fn sync_check(cargo_toml: &Path, sync_script: &Path, notice: &Path) -> Result<CheckReport> {
    let toml_text = fs::read_to_string(cargo_toml)
        .with_context(|| format!("failed reading {}", cargo_toml.display()))?;
    let script_text = fs::read_to_string(sync_script)
        .with_context(|| format!("failed reading {}", sync_script.display()))?;
    let notice_text = fs::read_to_string(notice)
        .with_context(|| format!("failed reading {}", notice.display()))?;

    let mut toml_revs: Vec<String> = toml_text
        .lines()
        .filter(|l| l.contains("AyagamiDev/ayagami"))
        .filter_map(|l| extract_hex_40(l, "rev"))
        .collect();
    toml_revs.sort();
    toml_revs.dedup();
    if toml_revs.len() != 1 {
        bail!(
            "expected exactly 1 unique Ayagami rev in {}, found {:?}",
            cargo_toml.display(),
            toml_revs
        );
    }
    let cargo_rev = &toml_revs[0];

    let script_rev = script_text
        .lines()
        .find_map(|l| extract_hex_40(l, "AYAGAMI_REV="))
        .with_context(|| format!("missing AYAGAMI_REV in {}", sync_script.display()))?;

    let notice_rev = notice_text
        .lines()
        .find_map(|l| extract_hex_40(l, "Commit:"))
        .with_context(|| format!("missing Commit: line in {}", notice.display()))?;

    if cargo_rev != &script_rev || cargo_rev != &notice_rev {
        bail!(
            "Ayagami rev mismatch: Cargo.toml={cargo_rev}, sync-script={script_rev}, NOTICE.txt={notice_rev}"
        );
    }

    Ok(CheckReport {
        check: "sync-check",
        ok: true,
        checked: 3,
        detail: Some(format!("ayagami rev={cargo_rev}")),
    })
}

fn print_report(report: &CheckReport, json: bool) -> Result<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(report)?);
    } else if let Some(ref d) = report.detail {
        println!("ok {}: {}", report.check, d);
    } else {
        println!("ok {}", report.check);
    }
    Ok(())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::CheckChecksums { dir, json } => print_report(&check_checksums(&dir)?, json),
        Command::ScanLeaks { studio, cwd, json } => {
            print_report(&scan_leaks(&studio, cwd.as_deref())?, json)
        }
        Command::CheckRig {
            studio,
            max_glb_bytes,
            json,
        } => print_report(&check_rig(&studio, max_glb_bytes)?, json),
        Command::CheckMedia { media, json } => print_report(&check_media(&media)?, json),
        Command::SyncCheck {
            cargo_toml,
            sync_script,
            notice,
            json,
        } => print_report(&sync_check(&cargo_toml, &sync_script, &notice)?, json),
        Command::CheckAll { root, json } => {
            let studio = root.join("public/vtuber/studio");
            let reports = vec![
                check_checksums(&studio.join("aha"))?,
                scan_leaks(&studio, Some(&root))?,
                check_rig(&studio, MAX_AHA_GLB_BYTES)?,
                check_media(&studio.join("media"))?,
                sync_check(
                    &root.join("applets/vtuber/crates/vtuber-studio/Cargo.toml"),
                    &root.join("scripts/sync-ayagami-demo.sh"),
                    &root.join("public/vtuber/demo/NOTICE.txt"),
                )?,
            ];
            if json {
                println!("{}", serde_json::to_string_pretty(&reports)?);
            } else {
                for r in &reports {
                    print_report(r, false)?;
                }
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn checksums_verify_and_reject_traversal_and_mismatch() {
        let tmp = tempdir().unwrap();
        let data = b"hello aha";
        fs::write(tmp.path().join("rig.json"), data).unwrap();
        let digest = sha256_hex(data);
        fs::write(
            tmp.path().join("SHA256SUMS"),
            format!("{digest}  rig.json\n"),
        )
        .unwrap();
        let ok = check_checksums(tmp.path()).unwrap();
        assert_eq!(ok.checked, 1);

        fs::write(
            tmp.path().join("SHA256SUMS"),
            format!("{digest}  ../escape\n"),
        )
        .unwrap();
        assert!(check_checksums(tmp.path()).is_err());

        let bad = "0".repeat(64);
        fs::write(tmp.path().join("SHA256SUMS"), format!("{bad}  rig.json\n")).unwrap();
        assert!(check_checksums(tmp.path()).is_err());
    }

    #[test]
    fn scan_leaks_clean_and_detects_prefix() {
        let tmp = tempdir().unwrap();
        let aha = tmp.path().join("aha");
        fs::create_dir_all(&aha).unwrap();
        fs::write(tmp.path().join("renderer.js"), b"export const ok = 1;").unwrap();
        fs::write(tmp.path().join("renderer_bg.wasm"), b"clean-wasm").unwrap();
        fs::write(aha.join("rig.json"), b"{}").unwrap();
        assert!(scan_leaks(tmp.path(), Some(tmp.path())).is_ok());

        fs::write(tmp.path().join("renderer.js"), b"/home/alice/secret").unwrap();
        assert!(scan_leaks(tmp.path(), Some(tmp.path())).is_err());
    }

    #[test]
    fn check_rig_and_media_enforce_contracts() {
        let tmp = tempdir().unwrap();
        let aha = tmp.path().join("aha");
        let media = tmp.path().join("media");
        fs::create_dir_all(&aha).unwrap();
        fs::create_dir_all(&media).unwrap();
        fs::write(aha.join("rig.json"), b"{\"joints\":[]}").unwrap();
        fs::write(aha.join("aha.glb"), b"glb-bytes").unwrap();
        assert!(check_rig(tmp.path(), 64).is_ok());
        assert!(check_rig(tmp.path(), 4).is_err());

        for name in MEDIA_FILES {
            fs::write(media.join(name), b"x").unwrap();
        }
        assert!(check_media(&media).is_ok());
        fs::remove_file(media.join("codec-licenses.txt")).unwrap();
        assert!(check_media(&media).is_err());
    }

    #[test]
    fn sync_check_matches_and_detects_drift() {
        let tmp = tempdir().unwrap();
        let rev = "0d1d7aa3efe57b1b363b72e672e353c52a9c15d6";
        let toml = tmp.path().join("Cargo.toml");
        let script = tmp.path().join("sync.sh");
        let notice = tmp.path().join("NOTICE.txt");
        fs::write(
            &toml,
            format!("ayagami = {{ git = \"https://github.com/AyagamiDev/ayagami\", rev = \"{rev}\" }}\n"),
        )
        .unwrap();
        fs::write(&script, format!("AYAGAMI_REV=\"{rev}\"\n")).unwrap();
        fs::write(&notice, format!("  Commit:  {rev}\n")).unwrap();
        assert!(sync_check(&toml, &script, &notice).is_ok());

        let other = "1".repeat(40);
        fs::write(&notice, format!("  Commit:  {other}\n")).unwrap();
        assert!(sync_check(&toml, &script, &notice).is_err());
    }
}
