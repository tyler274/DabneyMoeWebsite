//! Only disposable sibling clones of a local bare repository. Production
//! accepts only GitHub; test Git invocations permit *only* the file transport.
use super::*;
use sha2::{Digest, Sha256};
use std::{os::unix::fs::symlink, path::Path};
use tempfile::{tempdir, TempDir};

fn git(dir: &Path, args: &[&str]) -> String {
    git::output(dir, args).unwrap_or_else(|e| panic!("Test Git {args:?}: {e}"))
}

fn clones() -> (TempDir, Session, Session) {
    let dir = tempdir().unwrap();
    let root = dir.path();
    git(
        root,
        &["init", "--bare", "--initial-branch=main", "remote.git"],
    );
    let mut a = Session::default();
    let mut b = Session::default();
    for (name, session) in [("a", &mut a), ("b", &mut b)] {
        git(root, &["clone", "--no-local", "remote.git", name]);
        session.choose(Ok(root.join(name))).unwrap();
    }
    (dir, a, b)
}

fn project(name: &str) -> Value {
    json!({"version":1,"current":0,"transition":"cut","smoothing":0,
        "scenes":[{"name":name,"background":"studio","color":"#000000","image":null,"props":[],"x":0,"y":0,"zoom":1}],
        "avatar":{"id":"aha","kind":"aha","asset":null,"state":null},"hotkeys":{"smile":"s"}})
}
fn preview(session: &mut Session, p: &Value) -> Value {
    session
        .run(Request::PreviewPush {
            project: p.clone(),
            assets: vec![],
        })
        .unwrap()
}
fn push(session: &mut Session, p: &Value) -> Result<Value> {
    session.run(Request::Push {
        ticket: session.ticket,
        project: p.clone(),
    })
}
fn publish(session: &mut Session, p: &Value) {
    preview(session, p);
    push(session, p).unwrap();
}
fn pull(session: &mut Session, p: &Value, resolution: Option<Resolution>) -> Result<Value> {
    session.run(Request::Pull {
        project: p.clone(),
        ticket: session.ticket,
        resolution,
    })
}
fn incoming(session: &mut Session, p: &Value) -> Value {
    session
        .run(Request::PreviewPull { project: p.clone() })
        .unwrap()
}

#[test]
fn round_trip_fetch_preview_clean_fast_forward_and_private_exclusions() {
    let (dir, mut a, mut b) = clones();
    let first = project("A");
    let second = project("B");
    for path in [".env", "recording.mp4", "tracking.json", "private.png"] {
        fs::write(dir.path().join("a").join(path), b"private").unwrap();
    }
    let review = preview(&mut a, &first);
    assert_eq!(review["branch"], "main");
    assert_eq!(
        review["changes"],
        json!([{"path":"project.json","before":null,"after":encode(&first).unwrap().len()}])
    );
    assert!(!dir.path().join("a/project.json").exists());
    push(&mut a, &first).unwrap();
    assert!(push(&mut a, &first).is_err());
    let bare = dir.path().join("remote.git");
    assert_eq!(
        git(&bare, &["ls-tree", "-r", "--name-only", "HEAD"]),
        MANIFEST
    );
    b.run(Request::Fetch).unwrap();
    assert!(!dir.path().join("b/project.json").exists());
    assert_eq!(incoming(&mut b, &first)["conflict"], false);
    assert_eq!(pull(&mut b, &first, None).unwrap()["project"], first);
    publish(&mut b, &second);
    assert_eq!(incoming(&mut a, &first)["conflict"], false);
    assert_eq!(pull(&mut a, &first, None).unwrap()["project"], second);
    assert_eq!(
        git(&dir.path().join("a"), &["rev-parse", "HEAD"]),
        git(&bare, &["rev-parse", "HEAD"])
    );
    assert_eq!(
        git(
            &dir.path().join("a"),
            &["status", "--porcelain", "--untracked-files=no"]
        ),
        ""
    );
    assert!(dir.path().join("a/private.png").exists());
}

#[test]
fn asset_opt_in_is_per_file_hash_checked_and_bound_to_preview() {
    let (dir, mut a, mut b) = clones();
    let bytes = b"\x89PNG\r\n\x1a\ntest";
    let name = format!("assets/{:x}.png", Sha256::digest(bytes));
    let mut p = project("Layer");
    p["scenes"][0]["image"] = json!(name);
    fs::create_dir(dir.path().join("a/assets")).unwrap();
    let path = dir.path().join("a").join(&name);
    fs::write(&path, bytes).unwrap();
    publish(&mut a, &p);
    let bare = dir.path().join("remote.git");
    assert_eq!(
        git(&bare, &["ls-tree", "-r", "--name-only", "HEAD"]),
        MANIFEST
    );
    let selected = || Request::PreviewPush {
        project: p.clone(),
        assets: vec![name.clone()],
    };
    let review = a.run(selected()).unwrap();
    assert_eq!(
        review["changes"],
        json!([{"path":name,"before":null,"after":bytes.len()}])
    );
    fs::write(&path, b"different").unwrap();
    assert!(push(&mut a, &p).is_err());
    fs::write(&path, bytes).unwrap();
    assert!(push(&mut a, &p).is_err());
    a.run(selected()).unwrap();
    push(&mut a, &p).unwrap();
    incoming(&mut b, &p);
    pull(&mut b, &p, None).unwrap();
    assert_eq!(fs::read(dir.path().join("b").join(name)).unwrap(), bytes);
}

#[test]
fn divergent_commits_and_unsaved_edits_are_copied_and_explicitly_resolved() {
    let (dir, mut a, mut b) = clones();
    let base = project("Base");
    publish(&mut a, &base);
    incoming(&mut b, &base);
    pull(&mut b, &base, None).unwrap();
    let folder = project("Folder");
    let studio = project("Unsaved");
    let remote = project("Remote");
    let path = dir.path().join("b");
    fs::write(path.join(MANIFEST), encode(&folder).unwrap()).unwrap();
    git(&path, &["add", MANIFEST]);
    assert!(b.run(Request::Fetch).is_ok());
    assert!(b
        .run(Request::PreviewPull {
            project: studio.clone()
        })
        .is_err());
    git(&path, &["commit", "-m", "Local branch"]);
    let old = git(&path, &["rev-parse", "HEAD"]);
    publish(&mut a, &remote);
    assert!(b
        .run(Request::PreviewPush {
            project: studio.clone(),
            assets: vec![]
        })
        .is_err());
    assert_eq!(incoming(&mut b, &studio)["conflict"], true);
    assert!(pull(&mut b, &studio, None).is_err());
    assert_eq!(git(&path, &["rev-parse", "HEAD"]), old);
    incoming(&mut b, &studio);
    let resolved = pull(&mut b, &studio, Some(Resolution::Studio)).unwrap();
    let copies = resolved["copies"].as_str().unwrap();
    for (name, project) in [
        ("folder", folder),
        ("studio", studio.clone()),
        ("remote", remote.clone()),
    ] {
        assert_eq!(
            fs::read(path.join(copies).join(format!("{name}.json"))).unwrap(),
            encode(&project).unwrap()
        );
    }
    assert_eq!(
        git(
            &path,
            &["rev-parse", &format!("refs/studio-backups/{copies}")]
        ),
        old
    );
    let bare = dir.path().join("remote.git");
    let tip = git(&bare, &["rev-parse", "HEAD"]);
    assert_eq!(git(&path, &["rev-parse", "HEAD"]), tip);
    publish(&mut b, &studio);
    assert_eq!(git(&bare, &["rev-parse", "HEAD^"]), tip);
    assert_eq!(
        git(&bare, &["ls-tree", "-r", "--name-only", "HEAD"]),
        MANIFEST
    );
}

#[test]
fn stale_project_or_remote_and_unreviewed_push_fail_closed() {
    let (dir, mut a, mut b) = clones();
    let p = project("Original");
    let changed = project("Modified");
    assert!(push(&mut a, &p).is_err());
    preview(&mut a, &p);
    assert!(push(&mut a, &changed).is_err());
    preview(&mut a, &p);
    publish(&mut b, &changed);
    assert!(push(&mut a, &p).is_err());
    assert!(!dir.path().join("a/project.json").exists());
    assert_eq!(incoming(&mut a, &p)["conflict"], true);
    let result = pull(&mut a, &p, Some(Resolution::Remote)).unwrap();
    assert_eq!(result["project"], changed);
}

#[test]
fn denial_offline_and_retry_preserve_local_work() {
    let (dir, mut a, _) = clones();
    let root = dir.path();
    let remote = root.join("remote.git");
    let offline = root.join("offline.git");
    let base = project("Base");
    let edited = project("Edited");
    publish(&mut a, &base);
    let old = git(&remote, &["rev-parse", "HEAD"]);
    preview(&mut a, &edited);
    fs::rename(&remote, &offline).unwrap();
    assert!(push(&mut a, &edited).is_err());
    assert!(a.run(Request::Fetch).is_err());
    let local = a
        .run(Request::Open {
            project: edited.clone(),
        })
        .unwrap();
    assert_eq!(local["project"], base);
    let backup = root
        .join("a")
        .join(local["copies"].as_str().unwrap())
        .join("studio.json");
    assert_eq!(fs::read(backup).unwrap(), encode(&edited).unwrap());
    fs::rename(&offline, &remote).unwrap();
    git(
        &remote,
        &["config", "--local", "receive.denyCurrentBranch", "refuse"],
    );
    git(&remote, &["config", "--local", "core.bare", "false"]);
    preview(&mut a, &edited);
    assert!(push(&mut a, &edited)
        .unwrap_err()
        .contains("Push not confirmed"));
    assert_eq!(git(&remote, &["rev-parse", "HEAD"]), old);
    assert_eq!(git(&root.join("a"), &["rev-parse", "HEAD"]), old);
    git(&remote, &["config", "--local", "core.bare", "true"]);
    publish(&mut a, &edited);
    assert_eq!(git(&remote, &["rev-parse", "HEAD^"]), old);
}

#[test]
fn rejects_symlinks_untrusted_clone_config_and_unsafe_incoming_trees() {
    let (dir, mut a, mut b) = clones();
    let p = project("Base");
    publish(&mut a, &p);
    let local = dir.path().join("b");
    symlink(dir.path().join("a/project.json"), local.join(MANIFEST)).unwrap();
    assert!(b.run(Request::PreviewPull { project: p.clone() }).is_err());
    fs::remove_file(local.join(MANIFEST)).unwrap();
    let path = dir.path().join("a");
    fs::write(path.join(".env"), "private").unwrap();
    git(&path, &["add", ".env"]);
    git(&path, &["commit", "-m", "Forbidden path"]);
    git(&path, &["push", "origin", "main"]);
    assert!(b.run(Request::Fetch).is_err());
    assert!(b.run(Request::PreviewPull { project: p }).is_err());
    assert!(!local.join(".env").exists());
    git(
        &local,
        &[
            "config",
            "--local",
            "remote.origin.pushurl",
            "https://github.com/other/target",
        ],
    );
    assert!(Repo::open(&local).is_err());
}

#[test]
fn folder_resolution_can_publish_the_reviewed_project_even_with_pretty_json() {
    let (dir, mut a, mut b) = clones();
    let base = project("Base");
    publish(&mut a, &base);
    incoming(&mut b, &base);
    pull(&mut b, &base, None).unwrap();
    let folder = project("Edited in folder");
    let path = dir.path().join("b/project.json");
    let mut serialized = folder.clone();
    serialized["scenes"][0]["zoom"] = json!(1.0);
    serialized["smoothing"] = json!(0.0);
    let pretty = serde_json::to_vec_pretty(&serialized).unwrap();
    fs::write(&path, &pretty).unwrap();
    publish(&mut a, &project("Remote edit"));
    let review = incoming(&mut b, &base);
    assert_eq!(review["conflict"], true);
    assert_eq!(review["hasFolder"], true);
    let result = pull(&mut b, &base, Some(Resolution::Folder)).unwrap();
    assert_eq!(result["project"], serialized);
    assert_eq!(fs::read(&path).unwrap(), pretty);
    // Choosing the folder must not require manually reformatting it to
    // Studio's byte serialization just to clear the conflict on the next push.
    publish(&mut b, &folder);
    assert_eq!(
        git(
            &dir.path().join("remote.git"),
            &["show", "HEAD:project.json"]
        ),
        folder.to_string()
    );
}

#[test]
fn broken_nested_clone_must_not_select_a_parent_repository() {
    let (dir, _, _) = clones();
    let root = dir.path();
    let nested = root.join("b/a");
    fs::rename(root.join("a"), &nested).unwrap();
    fs::remove_file(nested.join(".git/HEAD")).unwrap();
    assert!(Repo::open(&nested).is_err());
}

#[test]
fn invalid_incoming_manifest_or_symlink_cannot_replace_the_working_copy() {
    let (dir, mut a, mut b) = clones();
    let base = project("Base");
    publish(&mut a, &base);
    incoming(&mut b, &base);
    pull(&mut b, &base, None).unwrap();
    let source = dir.path().join("a");
    let dest = dir.path().join("b");
    let old = git(&dest, &["rev-parse", "HEAD"]);
    let mut invalid = base.clone();
    invalid["avatar"]["state"] = json!({"deviceId":"local only"});
    fs::write(source.join(MANIFEST), invalid.to_string()).unwrap();
    for symlinked in [false, true] {
        if symlinked {
            fs::remove_file(source.join(MANIFEST)).unwrap();
            symlink("../b/project.json", source.join(MANIFEST)).unwrap();
        }
        git(&source, &["add", MANIFEST]);
        git(&source, &["commit", "-m", "Invalid project"]);
        git(&source, &["push", "origin", "main"]);
        assert!(b
            .run(Request::PreviewPull {
                project: base.clone()
            })
            .is_err());
        assert_eq!(git(&dest, &["rev-parse", "HEAD"]), old);
        assert_eq!(
            fs::read(dest.join(MANIFEST)).unwrap(),
            encode(&base).unwrap()
        );
    }
}

#[test]
fn workspace_and_renderer_profiles_round_trip_without_uploading_models() {
    let (dir, mut a, mut b) = clones();
    let hash = "a".repeat(64);
    let id = format!("avatar-{hash}");
    let image = format!("assets/{}.png", "b".repeat(64));
    let mut p = project("Moonrise");
    p["scenes"][0]["props"] = json!([{"name":"Layer 1", "asset":image,"x":0,"y":0,
        "scale":0.3,"rotation":0,"opacity":1,"behind":false,"visible":true}]);
    p["avatar"] = json!({"id":id,"kind":"vrm","asset":format!("assets/{hash}.vrm"),
    "state":{"id":id,"profiles":{
        "live":{"channels":{"ParamAngleX":"ParamAngleX"},"values":{"ParamAngleX":-12.5},
            "expression":"","physics":true,"speed":1,"boost":0.2},
        (id.clone()):{"bones":{"head":2},"morphs":{"12:0":"happy"},"values":{"12:1":0.75},
            "expression":"","rest":{"2":[0,0,2]},"orientation":[0,0,0],"axes":[1,1,-1],
            "physics":true,"speed":1,"colliders":[{"node":2,"offset":[0,0,0],"tail":null,"radius":0.2}],
            "springs":[{"name":"Hair","center":null,"joints":[{"node":3,"hitRadius":0.1,
                "stiffness":1,"dragForce":0.4,"gravityDir":[0,-1,0],"gravityPower":0},{"node":4}],"colliders":[0]}]}
    }}});
    publish(&mut a, &p);
    assert_eq!(incoming(&mut b, &p)["conflict"], false);
    assert_eq!(pull(&mut b, &p, None).unwrap()["project"], p);
    assert_eq!(
        git(
            &dir.path().join("remote.git"),
            &["ls-tree", "-r", "--name-only", "HEAD"]
        ),
        MANIFEST
    );
    for invalid in [
        json!({"morphs":{"file:secret":"happy"}}),
        json!({"morphs":{"12:0":"ghp_private"}}),
        json!({"values":{"12:0":2}}),
        json!({"bones":{"1:2":0}}),
        json!({"channels":{"ParamAngleX":"../private"}}),
        json!({"channels":{},"values":{"1:2":0}}),
        json!({"expression":"file:///tmp/private"}),
        json!({"springs":[{"joints":[{"node":1},{"node":2,"extra":true}]}]}),
        json!({"other":"private"}),
    ] {
        p["avatar"]["state"]["profiles"][&id] = invalid;
        assert!(encode(&p).is_err());
    }
}

#[test]
fn stale_folder_or_replaced_clone_cannot_consume_a_confirmation() {
    let (dir, mut a, mut b) = clones();
    let p = project("Base");
    publish(&mut a, &p);
    incoming(&mut b, &p);
    let local = dir.path().join("b");
    let file = local.join(MANIFEST);
    let private = encode(&project("Local")).unwrap();
    fs::write(&file, &private).unwrap();
    assert!(pull(&mut b, &p, None).is_err());
    assert_eq!(fs::read(&file).unwrap(), private);
    assert!(pull(&mut b, &p, Some(Resolution::Remote)).is_err());
    incoming(&mut b, &p);
    fs::rename(&local, dir.path().join("old")).unwrap();
    fs::rename(dir.path().join("a"), &local).unwrap();
    assert!(b.run(Request::Fetch).unwrap_err().contains("Clone changed"));
    assert!(b.choose(Err("cancelled".into())).is_err());
    assert!(b.repo.is_none() && b.preview.is_none());
}

#[test]
fn late_untracked_files_and_modified_manifests_are_not_replaced() {
    let (dir, a, _) = clones();
    let repo = a.repo.unwrap();
    let bytes = b"\x89PNG\r\n\x1a\nsynthetic";
    let name = format!("assets/{:x}.png", Sha256::digest(bytes));
    let root = dir.path().join("a");
    fs::create_dir(root.join("assets")).unwrap();
    let private = b"local only";
    fs::write(root.join(&name), private).unwrap();
    assert!(repo.save(&name, bytes, None).is_err());
    assert_eq!(fs::read(root.join(name)).unwrap(), private);
    let original = encode(&project("A")).unwrap();
    let changed = encode(&project("B")).unwrap();
    fs::write(root.join(MANIFEST), &changed).unwrap();
    assert!(repo.save(MANIFEST, &original, Some(&original)).is_err());
    assert_eq!(fs::read(root.join(MANIFEST)).unwrap(), changed);
}

#[test]
fn deleted_branch_is_not_recreated_after_review() {
    let (dir, mut a, _) = clones();
    let p = project("Published");
    publish(&mut a, &p);
    let edit = project("Edited");
    preview(&mut a, &edit);
    let bare = dir.path().join("remote.git");
    git(&bare, &["update-ref", "-d", "refs/heads/main"]);
    // Simulate deletion after the last preview check, before Git advertises refs.
    assert!(a
        .repo
        .as_ref()
        .unwrap()
        .push(a.preview.as_ref().unwrap())
        .is_err());
    assert!(git(&bare, &["for-each-ref", "refs/heads"]).is_empty());
    assert_eq!(
        fs::read(dir.path().join("a/project.json")).unwrap(),
        encode(&p).unwrap()
    );
}

#[test]
fn rejects_local_helpers_and_linked_ref_storage_before_sync() {
    let (dir, _, _) = clones();
    let local = dir.path().join("a");
    for key in [
        "credential.helper",
        "core.sshCommand",
        "include.path",
        "http.extraHeader",
        "url.https://elsewhere/.insteadOf",
    ] {
        git(&local, &["config", "--local", key, "dummy"]);
        assert!(Repo::open(&local).is_err());
        git(&local, &["config", "--local", "--unset", key]);
    }
    let path = local.join(".git/refs/heads/main");
    symlink(dir.path().join("b/.git/refs/heads/main"), &path).unwrap();
    assert!(Repo::open(&local).is_err());
    fs::remove_file(&path).unwrap();
    fs::write(path, "ref: refs/heads/other\n").unwrap();
    assert!(Repo::open(&local).is_err());
}

#[test]
fn rejects_invalid_manifest_private_settings_and_unsafe_paths() {
    let mut p = project("Scene");
    for private in [
        "scene ghp_test",
        "scene gho_test",
        "scene github_pat_test",
        "Bearer test",
    ] {
        assert!(encode(&project(private)).is_err());
    }
    for state in [
        json!({"cameraId":"x"}),
        json!({"nested":[{"token":"x"}]}),
        json!({"path":"../private.png"}),
        json!({"recording":"x"}),
        json!({"api_key":"x"}),
    ] {
        p["avatar"]["state"] = state;
        assert!(encode(&p).is_err());
    }
    p["avatar"]["state"] = Value::Null;
    for name in [
        ".git/config",
        "../project.json",
        "assets/../project.json",
        "assets/private.png",
        "assets/recording.mkv",
        "assets/secret.key",
        "raw.json",
    ] {
        assert!(project::limit(name).is_err());
        p["scenes"][0]["image"] = json!(name);
        assert!(encode(&p).is_err());
    }
    p["scenes"][0]["image"] = Value::Null;
    p["tracking"] = json!([]);
    assert!(encode(&p).is_err());
    assert!(serde_json::from_value::<Request>(
        json!({"action":"push","ticket":1,"project":p,"path":".."})
    )
    .is_err());
    assert!(serde_json::from_value::<Request>(json!({"action":"exec","args":["push"]})).is_err());
}
