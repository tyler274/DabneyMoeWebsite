//! Select which CI jobs a change needs, from the complete Git comparison.
//!
//! Prints `build=<bool>`, `desktop=<bool>`, and `android=<bool>` to
//! `$GITHUB_OUTPUT` (or stdout).

use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::process::Command;

use serde_json::Value;

/// Out-of-band infrastructure prefixes never consumed by CI build/test/deploy.
const SKIP_PREFIXES: &[&str] = &["terraform/", "selfhost/", "anubis/"];
const SKIP_FILES: &[&str] = &["scripts/setup-cloudflare-edge.sh"];

/// Inputs of the Tauri desktop + Android builds.
const TAURI_PREFIXES: &[&str] = &[
    "src-tauri/",
    "crates/ui-core/",
    "crates/ui/",
    "crates/site-cli/",
    "applets/portfolio/",
    "applets/recovery/",
    "applets/curie/",
    "applets/voice-lab/",
    "applets/forge/",
    "crates/tauri-ui/",
    "style/",
    "public/photos/",
    "public/elysian/",
];

const TAURI_FILES: &[&str] = &[
    ".cargo/config.toml",
    "Cargo.toml",
    "Trunk.toml",
    "flake.lock",
    "flake.nix",
    "public/dabney-elephant.svg",
    "public/favicon.png",
    "public/favicon.svg",
    "public/resume.pdf",
    "rust-toolchain.toml",
    "scripts/android-personal.sh",
    "scripts/android-release.sh",
    "scripts/ios-personal.sh",
    "tailwind.config.js",
    ".github/workflows/ci.yml",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeDecision {
    pub build: bool,
    pub desktop: bool,
    pub android: bool,
    pub reason: String,
}

pub fn skippable(path: &str) -> bool {
    // Packaged notices and fixture inputs are release assets even in Markdown.
    if path.starts_with("public/vtuber/")
        || path.starts_with("applets/vtuber/")
        || path.starts_with("scripts/vtuber/")
    {
        return false;
    }
    path.ends_with(".md")
        || SKIP_PREFIXES.iter().any(|p| path.starts_with(p))
        || SKIP_FILES.contains(&path)
}

pub fn tauri_input(path: &str) -> bool {
    if TAURI_FILES.contains(&path) || TAURI_PREFIXES.iter().any(|p| path.starts_with(p)) {
        return true;
    }
    path.starts_with("nix/") && path != "nix/web-server.nix"
}

fn is_valid_sha(s: &str) -> bool {
    s.len() == 40
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && !s.bytes().all(|b| b == b'0')
}

fn git_output(args: &[&str]) -> Result<Vec<u8>, ()> {
    let out = Command::new("git").args(args).output().map_err(|_| ())?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(())
    }
}

pub fn changed_paths(event_name: &str, event: &Value) -> Result<Vec<String>, String> {
    let (base, head) = match event_name {
        "pull_request" => {
            let base = event
                .get("pull_request")
                .and_then(|v| v.get("base"))
                .and_then(|v| v.get("sha"))
                .and_then(Value::as_str);
            let head = event
                .get("pull_request")
                .and_then(|v| v.get("head"))
                .and_then(|v| v.get("sha"))
                .and_then(Value::as_str);
            match (base, head) {
                (Some(b), Some(h)) => (b.to_owned(), h.to_owned()),
                _ => return Err("complete comparison unavailable".to_owned()),
            }
        }
        "push" => {
            let base = event.get("before").and_then(Value::as_str);
            let head = event.get("after").and_then(Value::as_str);
            match (base, head) {
                (Some(b), Some(h)) => (b.to_owned(), h.to_owned()),
                _ => return Err("complete comparison unavailable".to_owned()),
            }
        }
        _ => {
            let label = if event_name.is_empty() {
                "unknown"
            } else {
                event_name
            };
            return Err(format!("{label} event runs everything"));
        }
    };

    if !is_valid_sha(&base) || !is_valid_sha(&head) {
        return Err("comparison revisions unavailable".to_owned());
    }

    let resolved_base = if event_name == "pull_request" {
        let mb = git_output(&["merge-base", &base, &head])
            .map_err(|()| "complete comparison unavailable".to_owned())?;
        String::from_utf8_lossy(&mb).trim().to_owned()
    } else {
        base
    };

    // No rename detection: both the deleted and the added path must qualify.
    let changed = git_output(&[
        "diff",
        "--name-only",
        "--no-renames",
        "-z",
        &resolved_base,
        &head,
        "--",
    ])
    .map_err(|()| "complete comparison unavailable".to_owned())?;

    let paths: Vec<String> = changed
        .split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect();

    if paths.is_empty() {
        return Err("empty comparison".to_owned());
    }
    Ok(paths)
}

pub fn select_from_paths(paths: &[String]) -> ScopeDecision {
    if paths.iter().all(|p| skippable(p)) {
        return ScopeDecision {
            build: false,
            desktop: false,
            android: false,
            reason: "only documentation, terraform/ or selfhost/ changed".to_owned(),
        };
    }
    if paths.iter().any(|p| tauri_input(p)) {
        return ScopeDecision {
            build: true,
            desktop: true,
            android: true,
            reason: "change includes Tauri desktop/Android build inputs".to_owned(),
        };
    }
    // The dedicated Linux window embeds public/vtuber via generate_context!.
    // It is not compiled into the Android application.
    if paths
        .iter()
        .any(|p| p.starts_with("public/vtuber/") || p.starts_with("applets/vtuber/"))
    {
        return ScopeDecision {
            build: true,
            desktop: true,
            android: false,
            reason: "change affects the bundled Linux studio".to_owned(),
        };
    }
    ScopeDecision {
        build: true,
        desktop: false,
        android: false,
        reason: "change is web-only and cannot affect Tauri desktop or Android".to_owned(),
    }
}

pub fn select(event_name: &str, event: &Value) -> ScopeDecision {
    match changed_paths(event_name, event) {
        Err(reason) => ScopeDecision {
            build: true,
            desktop: true,
            android: true,
            reason,
        },
        Ok(paths) => select_from_paths(&paths),
    }
}

fn append_line(path: &str, content: &str) {
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(content.as_bytes());
    }
}

pub fn run_from_env() -> i32 {
    let event = env::var("GITHUB_EVENT_PATH")
        .ok()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .unwrap_or_else(|| Value::Object(serde_json::Map::new()));
    let event_name = env::var("GITHUB_EVENT_NAME").unwrap_or_default();
    let d = select(&event_name, &event);
    let output = format!(
        "build={}\ndesktop={}\nandroid={}\n",
        d.build, d.desktop, d.android
    );
    let summary = format!(
        "CI scope: build={}, desktop={}, android={} ({})",
        d.build, d.desktop, d.android, d.reason
    );
    println!("{summary}");
    if let Ok(out_path) = env::var("GITHUB_OUTPUT") {
        if !out_path.is_empty() {
            append_line(&out_path, &output);
        } else {
            print!("{output}");
        }
    } else {
        print!("{output}");
    }
    if let Ok(summary_path) = env::var("GITHUB_STEP_SUMMARY") {
        if !summary_path.is_empty() {
            append_line(&summary_path, &format!("{summary}\n"));
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn repo_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("crates dir")
            .parent()
            .expect("repo root")
            .to_path_buf()
    }

    #[test]
    fn release_inputs_are_not_docs() {
        for path in [
            "applets/vtuber/Cargo.toml",
            "applets/vtuber/crates/vtuber-cli/src/main.rs",
            "applets/vtuber/crates/vtuber-studio/Cargo.toml",
            "applets/vtuber/crates/vtuber-studio/Cargo.lock",
            "public/vtuber/studio/aha/rig.json",
            "public/vtuber/studio/renderer_bg.wasm",
            "public/vtuber/studio/NOTICE.md",
            "public/vtuber/studio/desktop.js",
        ] {
            let d = select_from_paths(&[path.to_owned()]);
            assert_eq!(
                (d.build, d.desktop, d.android),
                (true, true, false),
                "{path}"
            );
        }
        for path in [
            "scripts/vtuber/package-lock.json",
            "scripts/run-verus.sh",
            "scripts/verify-vtuber.py",
            "scripts/verify-renderer.sh",
            ".github/workflows/vtuber.yml",
        ] {
            let d = select_from_paths(&[path.to_owned()]);
            assert_eq!(
                (d.build, d.desktop, d.android),
                (true, false, false),
                "{path}"
            );
        }
    }

    #[test]
    fn full_build_and_skip() {
        let dispatch = select("workflow_dispatch", &Value::Object(serde_json::Map::new()));
        assert_eq!(
            (dispatch.build, dispatch.desktop, dispatch.android),
            (true, true, true)
        );

        for (path, expected) in [
            ("crates/ui/src/vtuber.rs", true),
            ("crates/site-cli/src/main.rs", true),
            ("public/elysian/elysia-kernel-emblem.png", true),
            ("applets/portfolio/crates/portfolio-core/src/lib.rs", true),
            ("applets/recovery/crates/recovery-index/src/lib.rs", true),
            ("applets/recovery/crates/recovery-ui/src/lib.rs", true),
            ("applets/curie/crates/clinical-workspace/src/lib.rs", true),
            ("applets/curie/crates/ui-cgm/src/lib.rs", true),
            ("applets/curie/crates/ui-byok-llm/src/lib.rs", true),
            ("applets/voice-lab/crates/voice-lab-core/src/lib.rs", true),
            ("applets/voice-lab/crates/voice-lab-ui/src/lib.rs", true),
            ("applets/voice-lab/crates/voice-lab-cli/src/main.rs", true),
            ("applets/forge/crates/forge/src/lib.rs", true),
            ("applets/forge/crates/forge-linear-sync/src/lib.rs", true),
            ("applets/forge/crates/forge-cli/src/main.rs", true),
            ("docs/vtuber-hair.md", false),
            ("terraform/main.tf", false),
            ("scripts/setup-cloudflare-edge.sh", false),
        ] {
            let d = select_from_paths(&[path.to_owned()]);
            assert_eq!(
                (d.build, d.desktop, d.android),
                (expected, expected, expected),
                "{path}"
            );
        }
    }

    #[test]
    fn required_status_fails_closed() {
        let workflow =
            fs::read_to_string(repo_root().join(".github/workflows/ci.yml")).expect("read ci.yml");
        let after_test = workflow.split("\n  test:\n").nth(1).expect("test job");
        let status = after_test
            .split("\n  workspace-tests:\n")
            .next()
            .expect("workspace-tests job");
        assert!(status.contains("name: Test suite\n"));
        assert!(status.contains("if: always() && needs.scope.outputs.build != 'false'"));
        assert!(status.contains("needs: [scope, workspace-tests, vtuber]"));
        for job in ["scope", "workspace-tests", "vtuber"] {
            assert!(status.contains(&format!("test '${{{{ needs.{job}.result }}}}' = success")));
        }
    }

    #[test]
    fn deploy_requires_gate() {
        let workflow =
            fs::read_to_string(repo_root().join(".github/workflows/ci.yml")).expect("read ci.yml");
        let deploy = workflow.split("\n  deploy:\n").nth(1).expect("deploy job");
        assert!(deploy.contains("needs.vtuber.result == 'success'"));
        let needs_line = deploy
            .lines()
            .find(|l| l.trim_start().starts_with("needs: ["))
            .expect("deploy needs line");
        assert!(needs_line.contains("vtuber"));
        assert!(workflow.contains("uses: ./.github/workflows/vtuber.yml"));
    }

    #[test]
    fn invalid_shas_fail_open_to_all() {
        let ev = serde_json::json!({
            "before": "0000000000000000000000000000000000000000",
            "after": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        });
        let d = select("push", &ev);
        assert_eq!((d.build, d.desktop, d.android), (true, true, true));
        assert!(!is_valid_sha("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"));
    }
}
