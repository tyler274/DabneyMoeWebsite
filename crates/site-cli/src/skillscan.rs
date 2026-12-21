//! Static-only SkillSpector gate runner.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;

const EXCLUDED_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    ".direnv",
    "target",
    ".build",
    ".cache",
];
const INSTRUCTION_NAMES: &[&str] = &["AGENTS.md", "CLAUDE.md", "GEMINI.md", ".cursorrules"];
const EXPECTED_VERSION: &str = "2.13.7";

#[derive(Debug, Clone)]
pub struct Config {
    pub scan_root: PathBuf,
    pub files_list: PathBuf,
    pub reports_dir: PathBuf,
    pub skillspector_bin: String,
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ScanTarget {
    pub name: String,
    pub is_dir: bool,
}

#[derive(Debug, Serialize)]
struct SummaryEntry {
    target: String,
    status: &'static str,
    exit: i32,
}

fn load_files(path: &Path) -> Result<Vec<String>, String> {
    let raw = fs::read(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    let mut set = BTreeSet::new();
    for item in raw.split(|&b| b == 0) {
        if !item.is_empty() {
            set.insert(String::from_utf8_lossy(item).into_owned());
        }
    }
    Ok(set.into_iter().collect())
}

pub fn allowed(name: &str) -> bool {
    let path = Path::new(name);
    if path.is_absolute() {
        return false;
    }
    for comp in path.components() {
        match comp {
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return false,
            Component::Normal(seg) => {
                if let Some(s) = seg.to_str() {
                    if EXCLUDED_DIRS.contains(&s) {
                        return false;
                    }
                }
            }
            Component::CurDir => {}
        }
    }
    true
}

pub fn safe_path(root: &Path, name: &str) -> Result<PathBuf, String> {
    let mut cur = root.to_path_buf();
    for comp in Path::new(name).components() {
        let Component::Normal(seg) = comp else {
            return Err(format!("Unsafe path component in {name:?}"));
        };
        cur.push(seg);
        let meta = fs::symlink_metadata(&cur)
            .map_err(|_| format!("Selected file is missing or not regular: {name:?}"))?;
        if meta.file_type().is_symlink() {
            return Err(format!("Symlink requires explicit review: {name:?}"));
        }
        if cur != root && meta.is_dir() && cur.join(".git").exists() {
            return Err(format!(
                "Nested repository requires a separate scan: {name:?}"
            ));
        }
    }
    let meta = fs::symlink_metadata(&cur)
        .map_err(|_| format!("Selected file is missing or not regular: {name:?}"))?;
    if !meta.is_file() {
        return Err(format!("Selected file is missing or not regular: {name:?}"));
    }
    Ok(cur)
}

pub fn select_targets(files: &[String]) -> Vec<ScanTarget> {
    let mut selected = BTreeSet::new();
    for name in files {
        if !allowed(name) {
            continue;
        }
        let path = Path::new(name);
        let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if fname == "SKILL.md" {
            let parent = match path.parent() {
                Some(p) if !p.as_os_str().is_empty() => p.to_string_lossy().into_owned(),
                _ => ".".to_owned(),
            };
            selected.insert(ScanTarget {
                name: parent,
                is_dir: true,
            });
        } else if INSTRUCTION_NAMES.contains(&fname)
            || (format!("/{name}").contains(".cursor/rules/")
                && path.extension().and_then(|e| e.to_str()) == Some("mdc"))
        {
            selected.insert(ScanTarget {
                name: name.clone(),
                is_dir: false,
            });
        }
    }
    selected.into_iter().collect()
}

fn validate_report_bytes(bytes: &[u8]) -> i32 {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return 2;
    };
    let Ok(parsed) = serde_json::from_str::<Value>(text) else {
        return 2;
    };
    let Some(obj) = parsed.as_object() else {
        return 2;
    };
    let Some(metadata) = obj.get("metadata").and_then(Value::as_object) else {
        return 2;
    };
    let Some(completeness) = obj.get("analysis_completeness").and_then(Value::as_object) else {
        return 2;
    };
    let version_ok =
        metadata.get("skillspector_version").and_then(Value::as_str) == Some(EXPECTED_VERSION);
    let no_llm_ok = metadata.get("llm_requested").and_then(Value::as_bool) == Some(false);
    let issues = obj.get("issues").and_then(Value::as_array);
    let is_complete = completeness.get("is_complete").and_then(Value::as_bool);
    let exec_ok = obj.get("execution_successful").and_then(Value::as_bool) == Some(true);
    let comp_exec_ok = completeness
        .get("execution_successful")
        .and_then(Value::as_bool)
        == Some(true);

    if !version_ok || !no_llm_ok || !exec_ok || !comp_exec_ok {
        return 2;
    }
    let (Some(issues), Some(is_complete)) = (issues, is_complete) else {
        return 2;
    };
    if !issues.is_empty() || !is_complete {
        1
    } else {
        0
    }
}

fn run_with_timeout(
    bin: &str,
    snapshot: &Path,
    report_path: &Path,
    log_path: &Path,
    timeout: Duration,
) -> i32 {
    let (Ok(out_file), Ok(err_file)) = (File::create(report_path), File::create(log_path)) else {
        return 2;
    };
    let mut child = match Command::new(bin)
        .args([
            "scan",
            &snapshot.to_string_lossy(),
            "--no-llm",
            "--format",
            "json",
            "--fail-on-findings",
            "--fail-on-incomplete",
        ])
        .stdout(Stdio::from(out_file))
        .stderr(Stdio::from(err_file))
        .spawn()
    {
        Ok(c) => c,
        Err(_) => return 2,
    };

    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return match status.code() {
                    Some(0) => 0,
                    Some(1) => 1,
                    _ => 2,
                };
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return 2;
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return 2;
            }
        }
    }
}

fn make_temp_dir(index: usize) -> Result<PathBuf, String> {
    let base = std::env::temp_dir();
    let pid = std::process::id();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = base.join(format!("skillscan-{pid}-{index}-{nanos}"));
    fs::create_dir_all(&dir).map_err(|e| format!("failed to create temp dir: {e}"))?;
    Ok(dir)
}

pub fn run_with_files(config: &Config, files: &[String]) -> Result<i32, String> {
    fs::create_dir_all(&config.reports_dir)
        .map_err(|e| format!("failed to create reports dir: {e}"))?;
    let targets = select_targets(files);
    if targets.is_empty() {
        fs::write(
            config.reports_dir.join("summary.json"),
            r#"{"status": "NO_TARGETS", "targets": 0}"#,
        )
        .map_err(|e| format!("failed to write summary.json: {e}"))?;
        return Ok(3);
    }

    let mut result = 0;
    let mut summary = Vec::with_capacity(targets.len());
    for (index, target) in targets.iter().enumerate() {
        let temp = make_temp_dir(index)?;
        let snapshot_res: Result<PathBuf, String> = (|| {
            if target.is_dir {
                let snapshot = temp.join("input");
                fs::create_dir_all(&snapshot)
                    .map_err(|e| format!("failed to create snapshot dir: {e}"))?;
                let prefix = if target.name == "." {
                    String::new()
                } else {
                    format!("{}/", target.name)
                };
                for file in files {
                    if allowed(file) && file.starts_with(&prefix) {
                        let source = safe_path(&config.scan_root, file)?;
                        let rel = &file[prefix.len()..];
                        let dest = snapshot.join(rel);
                        if let Some(parent) = dest.parent() {
                            fs::create_dir_all(parent)
                                .map_err(|e| format!("failed to create parent dir: {e}"))?;
                        }
                        fs::copy(&source, &dest)
                            .map_err(|e| format!("failed to copy {file:?}: {e}"))?;
                    }
                }
                Ok(snapshot)
            } else {
                let src = safe_path(&config.scan_root, &target.name)?;
                let fname = Path::new(&target.name)
                    .file_name()
                    .ok_or_else(|| format!("invalid target name: {:?}", target.name))?;
                let snapshot = temp.join(fname);
                fs::copy(&src, &snapshot)
                    .map_err(|e| format!("failed to copy {:?}: {e}", target.name))?;
                Ok(snapshot)
            }
        })();

        let snapshot = match snapshot_res {
            Ok(s) => s,
            Err(err) => {
                let _ = fs::remove_dir_all(&temp);
                return Err(err);
            }
        };

        let report_path = config.reports_dir.join(format!("{index}.json"));
        let log_path = config.reports_dir.join(format!("{index}.log"));
        let mut code = run_with_timeout(
            &config.skillspector_bin,
            &snapshot,
            &report_path,
            &log_path,
            Duration::from_secs(config.timeout_secs),
        );
        let report_bytes = fs::read(&report_path).unwrap_or_default();
        let report_code = validate_report_bytes(&report_bytes);
        if report_code == 2 {
            code = 2;
        } else {
            code = code.max(report_code);
        }

        let _ = fs::remove_dir_all(&temp);
        result = result.max(code);
        let status = match code {
            0 => "PASS_STATIC",
            1 => "FINDINGS_OR_INCOMPLETE",
            _ => "SCAN_ERROR",
        };
        summary.push(SummaryEntry {
            target: target.name.clone(),
            status,
            exit: code,
        });
        println!("{status} {:?}", target.name);
    }

    let rendered =
        serde_json::to_string_pretty(&summary).map_err(|e| format!("json serialize: {e}"))?;
    fs::write(config.reports_dir.join("summary.json"), rendered)
        .map_err(|e| format!("failed to write summary.json: {e}"))?;
    Ok(result)
}

pub fn run(config: &Config) -> i32 {
    let result = (|| {
        let files = load_files(&config.files_list)?;
        run_with_files(config, &files)
    })();
    match result {
        Ok(code) => code,
        Err(err) => {
            eprintln!("SCAN_ERROR: {err}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use tempfile::TempDir;

    fn write_fake_bin(dir: &Path, name: &str, body: &str) -> String {
        let path = dir.join(name);
        let script = format!("#!/bin/sh\n{body}\n");
        fs::write(&path, script).expect("write fake bin");
        let mut perms = fs::metadata(&path).expect("meta").permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&path, perms).expect("chmod");
        path.to_string_lossy().into_owned()
    }

    fn test_config(scan: &Path, reports: &Path, bin: &str, timeout_secs: u64) -> Config {
        Config {
            scan_root: scan.to_path_buf(),
            files_list: scan.join("files"),
            reports_dir: reports.to_path_buf(),
            skillspector_bin: bin.to_owned(),
            timeout_secs,
        }
    }

    #[test]
    fn selection_filters_excluded_dirs_and_matches_rules() {
        let files = [
            "AGENTS.md",
            "nested/CLAUDE.md",
            ".cursor/rules/test.mdc",
            "node_modules/a/SKILL.md",
            "skills/tool/SKILL.md",
            "README.md",
            "target/SKILL.md",
            "../escape/AGENTS.md",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
        let got = select_targets(&files);
        assert_eq!(
            got,
            vec![
                ScanTarget {
                    name: ".cursor/rules/test.mdc".to_owned(),
                    is_dir: false
                },
                ScanTarget {
                    name: "AGENTS.md".to_owned(),
                    is_dir: false
                },
                ScanTarget {
                    name: "nested/CLAUDE.md".to_owned(),
                    is_dir: false
                },
                ScanTarget {
                    name: "skills/tool".to_owned(),
                    is_dir: true
                },
            ]
        );
    }

    #[test]
    fn no_targets_returns_3_and_writes_summary() {
        let tmp = TempDir::new().expect("tmp");
        let reports = tmp.path().join("reports");
        let cfg = test_config(tmp.path(), &reports, "true", 5);
        let code = run_with_files(&cfg, &[]).expect("run");
        assert_eq!(code, 3);
        let summary = fs::read_to_string(reports.join("summary.json")).expect("summary");
        assert!(summary.contains("NO_TARGETS"));
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_nested_git_and_missing_files_fail_closed() {
        let tmp = TempDir::new().expect("tmp");
        let scan = tmp.path().join("scan");
        let fixture = tmp.path().join("fixture");
        fs::create_dir_all(&scan).expect("scan");
        fs::create_dir_all(&fixture).expect("fixture");
        fs::write(fixture.join("AGENTS.md"), "ok").expect("write");
        std::os::unix::fs::symlink(&fixture, scan.join("link")).expect("symlink");
        assert!(safe_path(&scan, "link/AGENTS.md").is_err());

        fs::create_dir_all(scan.join("nested/.git")).expect("nested git");
        fs::write(scan.join("nested/SKILL.md"), "ok").expect("skill");
        assert!(safe_path(&scan, "nested/SKILL.md").is_err());

        assert!(safe_path(&scan, "missing/SKILL.md").is_err());
    }

    #[test]
    fn process_error_and_timeout_return_2() {
        let tmp = TempDir::new().expect("tmp");
        let scan = tmp.path().join("scan");
        let reports = tmp.path().join("reports");
        fs::create_dir_all(&scan).expect("scan");
        fs::write(scan.join("GEMINI.md"), "Run tests.\n").expect("gemini");

        let err_bin = write_fake_bin(tmp.path(), "err.sh", "exit 7");
        let cfg = test_config(&scan, &reports, &err_bin, 5);
        assert_eq!(
            run_with_files(&cfg, &["GEMINI.md".to_owned()]).expect("run"),
            2
        );

        let slow_bin = write_fake_bin(tmp.path(), "slow.sh", "sleep 5");
        let cfg = test_config(&scan, &reports, &slow_bin, 1);
        assert_eq!(
            run_with_files(&cfg, &["GEMINI.md".to_owned()]).expect("run"),
            2
        );
    }

    #[test]
    fn zero_exit_requires_valid_complete_report() {
        let tmp = TempDir::new().expect("tmp");
        let scan = tmp.path().join("scan");
        let reports = tmp.path().join("reports");
        fs::create_dir_all(&scan).expect("scan");
        fs::write(scan.join("GEMINI.md"), "Run tests.\n").expect("gemini");

        let cases = [
            (r#"{"unexpected": true}"#, 0, 2),
            (
                r#"{"metadata":{"skillspector_version":"2.13.7","llm_requested":false},"issues":[],"execution_successful":false,"analysis_completeness":{"is_complete":true,"execution_successful":true}}"#,
                0,
                2,
            ),
            (
                r#"{"metadata":{"skillspector_version":"2.13.7","llm_requested":false},"issues":[],"execution_successful":true,"analysis_completeness":{"is_complete":false,"execution_successful":true}}"#,
                0,
                1,
            ),
            (
                r#"{"metadata":{"skillspector_version":"2.13.7","llm_requested":false},"issues":[{"id":"test"}],"execution_successful":true,"analysis_completeness":{"is_complete":true,"execution_successful":true}}"#,
                0,
                1,
            ),
            (
                r#"{"metadata":{"skillspector_version":"2.13.7","llm_requested":false},"issues":[],"execution_successful":true,"analysis_completeness":{"is_complete":true,"execution_successful":true}}"#,
                0,
                0,
            ),
            (
                r#"{"metadata":{"skillspector_version":"2.13.7","llm_requested":false},"issues":[],"execution_successful":true,"analysis_completeness":{"is_complete":false,"execution_successful":true}}"#,
                1,
                1,
            ),
            ("", 0, 2),
        ];

        for (idx, (payload, exit_code, expected)) in cases.iter().enumerate() {
            let body = format!("printf '%s' '{payload}'\nexit {exit_code}");
            let bin = write_fake_bin(tmp.path(), &format!("case_{idx}.sh"), &body);
            let cfg = test_config(&scan, &reports, &bin, 5);
            assert_eq!(
                run_with_files(&cfg, &["GEMINI.md".to_owned()]).expect("run"),
                *expected,
                "case {idx}"
            );
        }
    }
}
