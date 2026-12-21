//! Construct commits from validated blobs, not the user's index, and never
//! check out a remote tree with Git's filters, hooks or submodule handling.
use super::{
    git::{oid, Repo},
    project::{limit, verify, MANIFEST, MAX_TREE},
    Result,
};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

const FILE_ERROR: &str =
    "Check project file permissions. Linked files, symlinks and special files are not allowed.";
const TREE_ERROR: &str = "Invalid project tree. Use a separate repository containing only project.json and allowed assets.";

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Blob {
    pub id: String,
    pub size: usize,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Tree {
    pub files: BTreeMap<String, Blob>,
    pub project: Option<Vec<u8>>,
}

fn regular(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() && m.nlink() == 1 => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        _ => Err(FILE_ERROR.into()),
    }
}

fn check_assets(root: &Path) -> Result<()> {
    match root.join("assets").symlink_metadata() {
        Ok(m) if m.is_dir() => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err(FILE_ERROR.into()),
    }
}

pub(super) fn read(path: &Path, name: &str) -> Result<Option<Vec<u8>>> {
    let max = limit(name)?;
    if !regular(path)? {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|_| FILE_ERROR)?
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| FILE_ERROR)?;
    verify(name, &bytes)?;
    Ok(Some(bytes))
}

pub(super) fn write_new(path: &Path, data: &[u8]) -> Result<()> {
    let mut out = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path)
        .map_err(|_| FILE_ERROR)?;
    out.write_all(data)
        .and_then(|_| out.sync_all())
        .map_err(|_| FILE_ERROR.into())
}

impl Repo {
    pub fn disk(&self, name: &str) -> Result<Option<Vec<u8>>> {
        if name != MANIFEST {
            check_assets(&self.root)?;
        }
        read(&self.root.join(name), name)
    }
    pub fn save(&self, name: &str, bytes: &[u8], expected: Option<&[u8]>) -> Result<()> {
        verify(name, bytes)?;
        if name != MANIFEST {
            check_assets(&self.root)?;
            let dir = self.root.join("assets");
            if !dir.exists() {
                fs::create_dir(dir).map_err(|_| FILE_ERROR)?;
            }
        }
        let target = self.root.join(name);
        regular(&target)?;
        let temp = self
            .root
            .join(format!(".studio-save-{}", std::process::id()));
        write_new(&temp, bytes)?;
        let result = if let Some(old) = expected {
            // Recheck after writing and syncing the temporary file, not before
            // a long asset download or a network push.
            match self.disk(name) {
                Ok(Some(current)) if current == old => {
                    fs::rename(&temp, target).map_err(|_| FILE_ERROR.to_owned())
                }
                _ => Err(super::STALE.into()),
            }
        } else {
            // Atomic no-replace: an untracked file appearing after preview
            // must never be replaced, even if its size happens to match.
            fs::hard_link(&temp, target).map_err(|_| FILE_ERROR.to_owned())
        };
        if expected.is_none() || result.is_err() {
            fs::remove_file(temp).map_err(|_| FILE_ERROR)?;
        }
        result
    }
    pub fn tree(&self, commit: Option<&str>) -> Result<Tree> {
        let mut result = Tree::default();
        let Some(commit) = commit else {
            return Ok(result);
        };
        let entries = self.text(&["ls-tree", "-rlzt", "--full-tree", commit])?;
        let mut total = 0;
        for entry in entries.split_terminator('\0') {
            let (info, path) = entry.split_once('\t').ok_or(TREE_ERROR)?;
            let fields: Vec<_> = info.split_ascii_whitespace().collect();
            if matches!(fields.as_slice(), ["040000", "tree", _, "-"]) && path == "assets" {
                continue;
            }
            let ["100644", "blob", id, size] = fields.as_slice() else {
                return Err(TREE_ERROR.into());
            };
            let id = oid(id)?;
            let size: usize = size.parse().map_err(|_| TREE_ERROR)?;
            if size == 0
                || size > limit(path)?
                || result.files.len() >= 256
                || total + size > MAX_TREE
            {
                return Err(TREE_ERROR.into());
            }
            total += size;
            let bytes = self.blob(&id, size)?;
            verify(path, &bytes)?;
            if path == MANIFEST {
                result.project = Some(bytes);
            }
            if result
                .files
                .insert(path.to_owned(), Blob { id, size })
                .is_some()
            {
                return Err(TREE_ERROR.into());
            }
        }
        if result.project.is_none() {
            return Err(TREE_ERROR.into());
        }
        Ok(result)
    }
    pub fn store(&self, data: &[u8]) -> Result<Blob> {
        let id = self.object(&["hash-object", "-w", "--stdin", "--no-filters"], data)?;
        Ok(Blob {
            id,
            size: data.len(),
        })
    }
    pub fn commit(&self, tree: &Tree, parent: Option<&str>) -> Result<String> {
        let mut assets = String::new();
        for (name, file) in &tree.files {
            if let Some(leaf) = name.strip_prefix("assets/") {
                assets.push_str(&format!("100644 blob {}\t{leaf}\n", file.id));
            }
        }
        let mut root = String::new();
        if !assets.is_empty() {
            let subtree = self.object(&["mktree"], assets.as_bytes())?;
            root.push_str(&format!("040000 tree {subtree}\tassets\n"));
        }
        root.push_str(&format!(
            "100644 blob {}\tproject.json\n",
            tree.files[MANIFEST].id
        ));
        let id = self.object(&["mktree"], root.as_bytes())?;
        let mut args = vec!["commit-tree", &id];
        if let Some(parent) = parent {
            args.extend(["-p", parent]);
        }
        self.object(&args, b"Save studio project\n")
    }
}
