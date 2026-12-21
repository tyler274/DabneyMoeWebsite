//! The webview cannot supply a directory, a URL, a ref or a Git argument.
use super::Result;
use std::{
    io::{Read, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const GIT_ERROR: &str = "Git failed. Check the clone, Git identity, network and existing GitHub access, then preview again.";
const MAX_OUTPUT: usize = 256 * 1024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Repo {
    pub root: PathBuf,
    pub remote: String,
    pub branch: String,
    identity: (u64, u64),
}

fn owned(url: &str) -> bool {
    [
        "https://github.com/tyler274/",
        "git@github.com:tyler274/",
        "ssh://git@github.com/tyler274/",
    ]
    .iter()
    .any(|prefix| {
        url.strip_prefix(prefix).is_some_and(|name| {
            let name = name.strip_suffix(".git").unwrap_or(name);
            (1..=100).contains(&name.len())
                && name != "."
                && name != ".."
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        })
    })
}

fn git(root: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(root)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped());
    // A launcher may itself be inside Git (e.g. a hook). Never inherit its
    // index, work tree, configuration overrides, object store or tracing.
    for (key, _) in std::env::vars_os() {
        if key.as_encoded_bytes().starts_with(b"GIT_") {
            cmd.env_remove(key);
        }
    }
    // Never fall back to Git discovery in a parent repository, including if
    // the selected clone is removed or damaged after the folder picker.
    if let Some(parent) = root.parent() {
        cmd.env("GIT_CEILING_DIRECTORIES", parent);
    }
    cmd.env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "/bin/false")
        .env("GCM_INTERACTIVE", "never")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_ALLOW_PROTOCOL", "https:ssh")
        .env("GIT_SSH_COMMAND", "ssh -oBatchMode=yes -oStrictHostKeyChecking=yes -oUpdateHostKeys=no -oConnectTimeout=15 -oServerAliveInterval=15 -oServerAliveCountMax=2")
        .arg("--no-pager");
    // --no-lazy-fetch landed in Git 2.45. Older Git still used by some hosts
    // must keep working; the remaining flags already disable hooks and GC.
    if no_lazy_fetch() {
        cmd.arg("--no-lazy-fetch");
    }
    cmd.args([
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "http.followRedirects=false",
        "-c",
        "http.lowSpeedLimit=1",
        "-c",
        "http.lowSpeedTime=30",
        "-c",
        "fetch.fsckObjects=true",
        "-c",
        "maintenance.auto=false",
        "-c",
        "gc.auto=0",
    ]);
    #[cfg(test)]
    cmd.env("GIT_ALLOW_PROTOCOL", "file")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Studio Test")
        .env("GIT_AUTHOR_EMAIL", "studio@example.invalid")
        .env("GIT_COMMITTER_NAME", "Studio Test")
        .env("GIT_COMMITTER_EMAIL", "studio@example.invalid");
    cmd
}

fn no_lazy_fetch() -> bool {
    static SUPPORTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SUPPORTED.get_or_init(|| {
        let mut cmd = Command::new("git");
        cmd.args(["--no-lazy-fetch", "--version"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for (key, _) in std::env::vars_os() {
            if key.as_encoded_bytes().starts_with(b"GIT_") {
                cmd.env_remove(key);
            }
        }
        cmd.status().is_ok_and(|status| status.success())
    })
}

fn run(root: &Path, args: &[&str], input: Option<&[u8]>, limit: usize) -> Result<Vec<u8>> {
    let mut cmd = git(root);
    if input.is_some() {
        cmd.stdin(Stdio::piped());
    }
    let mut child = cmd
        .args(args)
        .spawn()
        .map_err(|_| "Install Git to use project sync.")?;
    // Only hash-object, mktree and commit-tree take input and they only
    // produce an object ID. Never forward Git stderr (it can contain secrets).
    let sent = input.is_none_or(|data| child.stdin.take().unwrap().write_all(data).is_ok());
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes);
    if !child.wait().is_ok_and(|s| s.success()) || !sent || read.is_err() || bytes.len() > limit {
        return Err(GIT_ERROR.into());
    }
    Ok(bytes)
}

pub(super) fn output(root: &Path, args: &[&str]) -> Result<String> {
    let bytes = run(root, args, None, MAX_OUTPUT)?;
    let mut value = String::from_utf8(bytes).map_err(|_| "Invalid Git metadata.")?;
    if value.ends_with('\n') {
        value.pop();
    }
    Ok(value)
}

impl Repo {
    pub fn open(path: &Path) -> Result<Self> {
        let root = path
            .canonicalize()
            .map_err(|_| "Choose a local project clone.")?;
        let dot = root.join(".git");
        let metadata = dot
            .symlink_metadata()
            .map_err(|_| "Choose a local project clone.")?;
        if !metadata.is_dir()
            || dot.join("commondir").try_exists().map_err(|_| GIT_ERROR)?
            || !dot.join("config").is_file()
            || [
                "config",
                "HEAD",
                "index",
                "refs",
                "refs/heads",
                "objects",
                "objects/info",
                "info",
                "commondir",
                "packed-refs",
                "logs",
                "logs/refs",
                "logs/refs/heads",
                "logs/HEAD",
                "refs/studio-backups",
            ]
            .iter()
            .any(|name| dot.join(name).is_symlink())
        {
            return Err("Choose the root of a dedicated, non-linked Git clone.".into());
        }
        // A selected folder is not trusted to install credential helpers,
        // include other config, rewrite URLs, redirect pushes, or run filters.
        let keys = output(
            &root,
            &[
                "config",
                "--no-includes",
                "--file",
                ".git/config",
                "--name-only",
                "--null",
                "--list",
            ],
        )?;
        for key in keys.split_terminator('\0') {
            if !matches!(
                key,
                "core.repositoryformatversion"
                    | "core.filemode"
                    | "core.bare"
                    | "core.logallrefupdates"
                    | "core.ignorecase"
                    | "core.precomposeunicode"
                    | "core.symlinks"
                    | "remote.origin.url"
                    | "remote.origin.fetch"
                    | "user.name"
                    | "user.email"
            ) && !(key.starts_with("branch.")
                && (key.ends_with(".remote") || key.ends_with(".merge")))
            {
                return Err(
                    "Use a plain project clone without custom Git config or push URLs.".into(),
                );
            }
        }
        if output(&root, &["rev-parse", "--is-inside-work-tree"])? != "true"
            || Path::new(&output(&root, &["rev-parse", "--absolute-git-dir"])?) != dot
            || [
                "MERGE_HEAD",
                "CHERRY_PICK_HEAD",
                "REVERT_HEAD",
                "rebase-apply",
                "rebase-merge",
                "index.lock",
                "objects/info/alternates",
                "shallow",
                "info/grafts",
                "sequencer",
            ]
            .iter()
            .any(|file| dot.join(file).exists())
        {
            return Err("Finish other Git work or select a clean, independent clone.".into());
        }
        let remote = output(
            &root,
            &["config", "--local", "--get-all", "remote.origin.url"],
        )?;
        let allowed = owned(&remote);
        #[cfg(test)]
        let allowed = allowed
            || (Path::new(&remote).is_absolute()
                && Path::new(&remote).parent() == root.parent()
                && remote.ends_with("/remote.git"));
        if !allowed
            || output(&root, &["remote", "get-url", "--all", "origin"])? != remote
            || output(&root, &["remote", "get-url", "--push", "--all", "origin"])? != remote
        {
            return Err("Requires a single, unmodified tyler274 GitHub origin without embedded credentials.".into());
        }
        let head = output(&root, &["symbolic-ref", "--no-recurse", "HEAD"])?;
        let branch = head
            .strip_prefix("refs/heads/")
            .filter(|b| {
                !b.is_empty()
                    && b.len() <= 200
                    && b.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_/ .".contains(&c))
            })
            .ok_or("Check out a named project branch.")?
            .to_owned();
        output(&root, &["check-ref-format", &head])?;
        for base in [dot.join("refs/heads"), dot.join("logs/refs/heads")] {
            let mut path = base;
            for component in branch.split('/') {
                path.push(component);
                if path.is_symlink() {
                    return Err("Linked Git references are not supported.".into());
                }
            }
        }
        let loose = dot.join(&head);
        if loose.try_exists().map_err(|_| GIT_ERROR)? {
            let meta = loose.symlink_metadata().map_err(|_| GIT_ERROR)?;
            if !meta.is_file() || meta.len() > 41 || meta.nlink() != 1 {
                return Err("Check out a direct project branch.".into());
            }
            let value = std::fs::read_to_string(loose).map_err(|_| GIT_ERROR)?;
            oid(value.trim_end())?;
        }
        Ok(Self {
            root,
            remote,
            branch,
            identity: (metadata.dev(), metadata.ino()),
        })
    }

    pub fn text(&self, args: &[&str]) -> Result<String> {
        output(&self.root, args)
    }
    pub fn blob(&self, oid: &str, size: usize) -> Result<Vec<u8>> {
        run(&self.root, &["cat-file", "blob", oid], None, size)
    }
    pub fn object(&self, args: &[&str], data: &[u8]) -> Result<String> {
        let bytes = run(&self.root, args, Some(data), 65)?;
        let id = String::from_utf8(bytes).map_err(|_| GIT_ERROR)?;
        oid(id.trim_end())
    }
    pub fn head(&self) -> Result<Option<String>> {
        let refname = format!("refs/heads/{}", self.branch);
        let refs = self.text(&[
            "for-each-ref",
            "--format=%(refname) %(objectname)",
            &refname,
        ])?;
        let id = refs
            .lines()
            .find_map(|line| {
                line.split_once(' ')
                    .filter(|(name, _)| *name == refname)
                    .map(|(_, id)| id)
            })
            .map(oid)
            .transpose()?;
        if let Some(id) = &id {
            self.text(&[
                "diff-index",
                "--cached",
                "--no-ext-diff",
                "--quiet",
                id,
                "--",
            ])
            .map_err(|_| "Unstage changes first. Studio never includes staged work.")?;
        } else if !self.text(&["ls-files", "-z"])?.is_empty() {
            return Err("Unstage changes first.".into());
        }
        Ok(id)
    }
    fn remote_tip(&self, reference: &str) -> Result<Option<String>> {
        let listing = self.text(&["ls-remote", "--refs", &self.remote, reference])?;
        if listing.is_empty() {
            return Ok(None);
        }
        let (id, name) = listing.split_once('\t').ok_or(GIT_ERROR)?;
        if name != reference {
            return Err(GIT_ERROR.into());
        }
        oid(id).map(Some)
    }
    pub fn fetch(&self) -> Result<Option<String>> {
        let reference = format!("refs/heads/{}", self.branch);
        let Some(id) = self.remote_tip(&reference)? else {
            return Ok(None);
        };
        self.text(&[
            "fetch",
            "--no-tags",
            "--no-write-fetch-head",
            "--no-recurse-submodules",
            "--no-auto-maintenance",
            "--refmap=",
            &self.remote,
            &reference,
        ])?;
        // The originally advertised object may already be cached even if the
        // branch moved between ls-remote and fetch.
        if self.text(&["rev-parse", "--verify", &format!("{id}^{{commit}}")])? != id
            || self.remote_tip(&reference)?.as_ref() != Some(&id)
        {
            return Err(super::STALE.into());
        }
        Ok(Some(id))
    }
    pub fn push_commit(&self, id: &str, parent: Option<&str>) -> Result<()> {
        // Allow only a new root or a direct child of the exact reviewed tip.
        // Git's ordinary fast-forward check alone would recreate a deleted
        // branch or republish history removed by a concurrent rewind.
        if self.text(&["show", "-s", "--format=%P", "--no-show-signature", id, "--"])?
            != parent.unwrap_or_default()
        {
            return Err(super::STALE.into());
        }
        let reference = format!("refs/heads/{}", self.branch);
        let lease = format!(
            "--force-with-lease={reference}:{}",
            parent.unwrap_or_default()
        );
        self.text(&["push", "--no-verify", "--no-follow-tags", "--recurse-submodules=no", &lease, &self.remote, &format!("{id}:{reference}")])
            .map_err(|_| "Push not confirmed. Check access and network, then fetch and preview again. Studio kept your local project.".to_owned())?;
        Ok(())
    }
}

pub(super) fn oid(value: &str) -> Result<String> {
    if value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(value.to_owned())
    } else {
        Err("Expected a GitHub commit or object ID.".into())
    }
}

#[cfg(test)]
#[test]
fn accepts_only_owned_github_origins() {
    for url in [
        "git@github.com:tyler274/studio.git",
        "https://github.com/tyler274/test",
        "ssh://git@github.com/tyler274/aha.git",
    ] {
        assert!(owned(url));
    }
    for url in [
        "https://github.com/other/studio",
        "git@github.com:tyler274a/studio",
        "https://token@github.com/tyler274/test",
        "https://github.com/tyler274/../other",
        "https://github.com/tyler274/repo?redirect",
        "ext::git",
        "file:///tmp/repo",
        "https://github.com.example/tyler274/a",
    ] {
        assert!(!owned(url));
    }
}
