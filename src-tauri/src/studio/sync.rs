//! Explicit desktop-only sync. A capability is a native-picked clone plus a
//! single-use, revalidated preview. Neither Git arguments nor paths come from IPC.
mod git;
mod project;
#[cfg(test)]
mod tests;
mod tree;

use git::Repo;
use project::{references, MANIFEST, MAX_TREE};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs,
    path::PathBuf,
    sync::{mpsc, Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use tree::{write_new, Tree};

type Result<T> = std::result::Result<T, String>;
const STALE: &str = "The project, branch or remote changed. Preview again before continuing.";
const DIVERGED: &str = "The branch has diverged or the folder contains different edits. Preview a pull to make conflict copies and resolve it first.";

#[derive(Default)]
pub struct SyncState(Arc<Mutex<Session>>);

#[derive(Default)]
struct Session {
    repo: Option<Repo>,
    ticket: u32,
    preview: Option<Preview>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub enum Request {
    Choose,
    Open {
        project: Value,
    },
    Fetch,
    PreviewPull {
        project: Value,
    },
    PreviewPush {
        project: Value,
        assets: Vec<String>,
    },
    Pull {
        ticket: u32,
        project: Value,
        resolution: Option<Resolution>,
    },
    Push {
        ticket: u32,
        project: Value,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Resolution {
    Studio,
    Folder,
    Remote,
}

#[derive(Clone, Debug, PartialEq)]
enum Direction {
    Pull,
    Push(BTreeSet<String>),
}

#[derive(Debug, PartialEq)]
struct Preview {
    direction: Direction,
    head: Option<String>,
    tip: Option<String>,
    remote: Tree,
    disk: Option<Vec<u8>>,
    studio: Vec<u8>,
    changes: Vec<Value>,
    conflict: bool,
}

fn encode(project: &Value) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec(project).map_err(|_| "Invalid project.")?;
    bytes.push(b'\n');
    references(&bytes)?;
    Ok(bytes)
}

fn decode(bytes: &[u8]) -> Result<Value> {
    serde_json::from_slice(bytes).map_err(|_| "Invalid project JSON.".into())
}

// The renderer passes through JSON.stringify, so a workspace f64 such as
// 1.0 arrives as 1. Normalize only exactly representable integral numbers for
// comparison; retain the original bytes for confirmation and conflict copies.
fn comparable(bytes: &[u8]) -> Result<Value> {
    fn normalize(value: &mut Value) {
        match value {
            Value::Object(fields) => fields.values_mut().for_each(normalize),
            Value::Array(items) => items.iter_mut().for_each(normalize),
            Value::Number(n) if n.is_f64() => {
                if let Some(x) = n
                    .as_f64()
                    .filter(|x| x.fract() == 0. && x.abs() < 9_007_199_254_740_992.)
                {
                    *value = Value::from(x as i64);
                }
            }
            _ => (),
        }
    }
    let mut value = decode(bytes)?;
    normalize(&mut value);
    Ok(value)
}

fn backup_name() -> Result<String> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "Invalid local clock.")?
        .as_nanos();
    Ok(format!("studio-conflict-{stamp}"))
}

fn change(name: &str, before: Option<usize>, after: Option<usize>) -> Value {
    json!({"path":name, "before":before, "after":after})
}

impl Repo {
    fn preview(&self, direction: Direction, studio: Vec<u8>) -> Result<Preview> {
        let refs = references(&studio)?;
        let head = self.head()?;
        let local = self.tree(head.as_deref())?;
        let disk = self.disk(MANIFEST)?;
        let tip = self.fetch()?;
        let remote = if head == tip {
            local.clone()
        } else {
            self.tree(tip.as_deref())?
        };
        let mut changes = Vec::new();
        let mut conflict = false;
        // A folder resolution can have different whitespace or key order
        // than the studio's serialization. Compare projects, but keep the
        // exact original bytes in the preview to detect edits and back up.
        let current = comparable(&studio)?;
        let dirty = disk != local.project
            && disk.as_deref().map(comparable).transpose()?.as_ref() != Some(&current);
        match &direction {
            Direction::Push(assets) => {
                // Never publish existing local commits, even when HEAD's tree
                // looks safe: earlier commits can contain deleted secrets.
                if head != tip || dirty {
                    return Err(DIVERGED.into());
                }
                if !assets.is_subset(&refs) {
                    return Err(
                        "Only referenced, individually licensed assets can be included.".into(),
                    );
                }
                if remote.project.as_ref() != Some(&studio) {
                    changes.push(change(
                        MANIFEST,
                        remote.project.as_ref().map(Vec::len),
                        Some(studio.len()),
                    ));
                }
                let mut total = studio.len()
                    + remote
                        .files
                        .iter()
                        .filter(|(path, _)| path.as_str() != MANIFEST)
                        .map(|(_, blob)| blob.size)
                        .sum::<usize>();
                for name in assets {
                    if remote.files.contains_key(name) {
                        continue;
                    }
                    let bytes = self.disk(name)?.ok_or("Copy each selected asset into the clone's assets folder under its exact hash name first.")?;
                    total += bytes.len();
                    changes.push(change(name, None, Some(bytes.len())));
                }
                if total > MAX_TREE
                    || remote.files.len()
                        + assets
                            .iter()
                            .filter(|n| !remote.files.contains_key(*n))
                            .count()
                        > 256
                {
                    return Err("Project repository exceeds 256 MiB or 256 files.".into());
                }
            }
            Direction::Pull => {
                let next = tip.as_deref().ok_or(
                    "No matching remote branch. Preview a push to start an empty repository.",
                )?;
                let divergent = head.as_deref().is_some_and(|id| {
                    id != next
                        && self
                            .text(&["merge-base", "--is-ancestor", id, next])
                            .is_err()
                });
                let unsaved = local
                    .project
                    .as_deref()
                    .map(comparable)
                    .transpose()?
                    .as_ref()
                    != Some(&current)
                    && remote
                        .project
                        .as_deref()
                        .map(comparable)
                        .transpose()?
                        .as_ref()
                        != Some(&current);
                conflict = divergent || unsaved || disk != local.project;
                for (path, blob) in &remote.files {
                    let before = if path == MANIFEST {
                        disk.as_ref().map(Vec::len)
                    } else {
                        self.disk(path)?.as_ref().map(Vec::len)
                    };
                    if local.files.get(path) != Some(blob)
                        || before.is_none()
                        || (path == MANIFEST && disk != remote.project)
                    {
                        changes.push(change(path, before, Some(blob.size)));
                    }
                }
                for (name, blob) in &local.files {
                    if !remote.files.contains_key(name) {
                        changes.push(change(name, Some(blob.size), None));
                    }
                }
            }
        }
        Ok(Preview {
            direction,
            head,
            tip,
            remote,
            disk,
            studio,
            changes,
            conflict,
        })
    }

    fn backup(&self, p: &Preview) -> Result<String> {
        let name = backup_name()?;
        let dir = self.root.join(&name);
        fs::create_dir(&dir)
            .map_err(|_| "Could not create conflict directory. No changes applied.")?;
        write_new(&dir.join("studio.json"), &p.studio)?;
        if let Some(bytes) = &p.disk {
            write_new(&dir.join("folder.json"), bytes)?;
        }
        if let Some(bytes) = &p.remote.project {
            write_new(&dir.join("remote.json"), bytes)?;
        }
        if let Some(old) = &p.head {
            self.text(&[
                "update-ref",
                &format!("refs/studio-backups/{name}"),
                old,
                "",
            ])?;
        }
        Ok(name)
    }

    fn advance(&self, before: Option<&str>, id: &str) -> Result<()> {
        // Compare-and-swap the actual branch; never update an unrelated HEAD.
        self.text(&[
            "update-ref",
            "--no-deref",
            &format!("refs/heads/{}", self.branch),
            id,
            before.unwrap_or(""),
        ])?;
        self.text(&["read-tree", id])?;
        Ok(())
    }

    fn check_local(&self, p: &Preview) -> Result<()> {
        if Repo::open(&self.root)? != *self
            || self.head()? != p.head
            || self.disk(MANIFEST)? != p.disk
        {
            return Err(STALE.into());
        }
        Ok(())
    }

    fn pull(&self, p: &Preview, resolution: Option<Resolution>) -> Result<Value> {
        if p.conflict != resolution.is_some() {
            return Err("Explicitly choose which project to keep. Other versions will be saved in the clone.".into());
        }
        let next = p.tip.as_deref().ok_or(STALE)?;
        let project = match resolution {
            Some(Resolution::Studio) => &p.studio,
            Some(Resolution::Folder) => p.disk.as_ref().ok_or("No folder copy is available.")?,
            _ => p.remote.project.as_ref().ok_or(STALE)?,
        };
        self.check_local(p)?;
        let copies = p.conflict.then(|| self.backup(p)).transpose()?;
        for (name, file) in &p.remote.files {
            if name != MANIFEST && self.disk(name)?.is_none() {
                self.save(name, &self.blob(&file.id, file.size)?, None)?;
            }
        }
        self.check_local(p)?;
        if p.disk.as_ref() != Some(project) {
            self.save(MANIFEST, project, p.disk.as_deref())?;
        }
        // Removed content-addressed files stay local and untracked. Never
        // delete somebody's only copy of a private asset on a pull.
        self.advance(p.head.as_deref(), next)?;
        Ok(
            json!({"project":decode(project)?, "copies":copies,"message":"Pull complete. Relink downloaded assets from the clone if needed."}),
        )
    }

    fn push(&self, p: &Preview) -> Result<Value> {
        let Direction::Push(assets) = &p.direction else {
            return Err(STALE.into());
        };
        if p.changes.is_empty() {
            return Err("Nothing changed. No push needed.".into());
        }
        let mut tree = p.remote.clone();
        tree.files.insert(MANIFEST.into(), self.store(&p.studio)?);
        for name in assets {
            if !tree.files.contains_key(name) {
                let bytes = self.disk(name)?.ok_or(STALE)?;
                tree.files.insert(name.clone(), self.store(&bytes)?);
            }
        }
        let id = self.commit(&tree, p.tip.as_deref())?;
        self.check_local(p)?;
        // Keep the old branch until the reviewed fast-forward succeeds.
        self.push_commit(&id, p.tip.as_deref())?;
        if self.check_local(p).is_err()
            || (p.disk.as_ref() != Some(&p.studio)
                && self.save(MANIFEST, &p.studio, p.disk.as_deref()).is_err())
            || self.advance(p.head.as_deref(), &id).is_err()
        {
            return Err("Pushed, but local files changed or could not be updated. Fetch and preview a pull.".into());
        }
        Ok(json!({"message":"Committed and pushed the reviewed files."}))
    }
}

impl Session {
    fn choose(&mut self, root: Result<PathBuf>) -> Result<Value> {
        self.preview = None;
        self.repo = None;
        let repo = Repo::open(&root?)?;
        let result = json!({"remote":repo.remote, "branch":repo.branch, "message":"Project clone selected. Nothing fetched or uploaded."});
        self.repo = Some(repo);
        Ok(result)
    }
    fn run(&mut self, request: Request) -> Result<Value> {
        let last = self.preview.take();
        let selected = self.repo.as_ref().ok_or("Choose a project clone first.")?;
        let repo = Repo::open(&selected.root)?;
        if repo != *selected {
            return Err("Clone changed. Choose the project folder again.".into());
        }
        let (direction, project) = match request {
            Request::Choose => return Err("Use the native folder picker.".into()),
            Request::Open { project } => {
                let bytes = repo
                    .disk(MANIFEST)?
                    .ok_or("No local project.json. Pull or preview a push first.")?;
                let folder = decode(&bytes)?;
                let copies = if project != folder {
                    let name = backup_name()?;
                    let dir = repo.root.join(&name);
                    fs::create_dir(&dir).map_err(|_| "Could not back up the studio project.")?;
                    write_new(&dir.join("studio.json"), &encode(&project)?)?;
                    Some(name)
                } else {
                    None
                };
                return Ok(
                    json!({"project":folder, "copies":copies, "message":"Loaded the folder's project.json."}),
                );
            }
            Request::Fetch => {
                let tip = repo.fetch()?;
                let tree = repo.tree(tip.as_deref())?;
                let message = if let Some(id) = tip {
                    format!(
                        "Fetched {} ({} files). No changes applied.",
                        &id[..10],
                        tree.files.len()
                    )
                } else {
                    "No remote branch yet.".into()
                };
                return Ok(json!({"message":message}));
            }
            Request::PreviewPull { project } => (Direction::Pull, project),
            Request::PreviewPush { project, assets } => {
                (Direction::Push(assets.into_iter().collect()), project)
            }
            Request::Push {
                ticket,
                ref project,
            }
            | Request::Pull {
                ticket,
                ref project,
                ..
            } => {
                let p = last.ok_or(STALE)?;
                if ticket != self.ticket || p.studio != encode(project)? {
                    return Err(STALE.into());
                }
                let (push, resolution) = match request {
                    Request::Pull { resolution, .. } => (false, resolution),
                    _ => (true, None),
                };
                if push != matches!(p.direction, Direction::Push(_)) {
                    return Err(STALE.into());
                }
                if repo.preview(p.direction.clone(), p.studio.clone())? != p {
                    return Err(STALE.into());
                }
                return if push {
                    repo.push(&p)
                } else {
                    repo.pull(&p, resolution)
                };
            }
        };
        let p = repo.preview(direction, encode(&project)?)?;
        self.ticket = self.ticket.wrapping_add(1);
        let result = json!({"ticket":self.ticket,"remote":repo.remote,"branch":repo.branch,"changes":p.changes,"conflict":p.conflict,"hasFolder":p.disk.is_some(),"message":"Review changed files before continuing."});
        self.preview = Some(p);
        Ok(result)
    }
}

fn choose(window: &tauri::WebviewWindow) -> Result<PathBuf> {
    use gtk::prelude::*;
    let (send, receive) = mpsc::channel();
    let parent = window.clone();
    window
        .run_on_main_thread(move || {
            let parent = parent.gtk_window().ok();
            let dialog = gtk::FileChooserNative::new(
                Some("Choose a dedicated GitHub project clone"),
                parent.as_ref(),
                gtk::FileChooserAction::SelectFolder,
                Some("Choose clone"),
                Some("Cancel"),
            );
            dialog.set_local_only(true);
            let path = (dialog.run() == gtk::ResponseType::Accept)
                .then(|| dialog.filename())
                .flatten();
            let _ = send.send(path);
        })
        .map_err(|_| "Cannot open the native folder picker.")?;
    receive
        .recv()
        .ok()
        .flatten()
        .ok_or_else(|| "Folder selection cancelled.".into())
}

#[tauri::command]
pub async fn studio_sync(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, SyncState>,
    request: Request,
) -> Result<Value> {
    super::authorize(&window)?;
    let session = state.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut session = session
            .try_lock()
            .map_err(|_| "Another sync operation is running.")?;
        if matches!(request, Request::Choose) {
            session.choose(choose(&window))
        } else {
            session.run(request)
        }
    })
    .await
    .map_err(|_| "Studio sync interrupted.")?
}
