//! Migration and invariant witnesses over real repositories and frozen v1 documents.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::family::*;
fn git(path: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(path)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn repo(path: &Path, commit: bool) {
    fs::create_dir(path).unwrap();
    git(path, &["init", "-qb", "main"]);
    git(path, &["config", "user.name", "Test"]);
    git(path, &["config", "user.email", "test@example.invalid"]);
    if commit {
        git(
            path,
            &[
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--allow-empty",
                "-qm",
                "base",
            ],
        );
    }
}
fn node(id: u64, root: &Path, branch: Option<&str>, oid: Option<&str>) -> FamilyNode {
    let git_id = if id == 0 {
        "primary".into()
    } else {
        let marker = fs::read_to_string(root.join(".git")).unwrap();
        format!(
            "worktrees/{}",
            Path::new(marker.trim().strip_prefix("gitdir: ").unwrap())
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
        )
    };
    FamilyNode {
        id: format!("wt{id}"),
        parent_id: None,
        git_id,
        path: root.to_str().unwrap().into(),
        branch: branch.map(str::to_owned),
        created_from_oid: oid.map(str::to_owned),
        transfer_mode: if id == 0 {
            TransferMode::Root
        } else {
            TransferMode::DirtyCopy
        },
        rainbow_slot: id,
        reparented_from: None,
        created_at_ms: 10,
    }
}
fn v1(nodes: Vec<FamilyNode>) -> FamilyDocument {
    FamilyDocument {
        schema: 1,
        revision: 1,
        next_id: 10,
        nodes: nodes.into_iter().map(|n| (n.id.clone(), n)).collect(),
        ..Default::default()
    }
}
fn bytes(doc: &FamilyDocument) -> Vec<u8> {
    let mut raw = serde_json::to_value(doc).unwrap();
    raw.as_object_mut().unwrap().remove("places");
    raw.as_object_mut().unwrap().remove("branches");
    serde_json::to_vec_pretty(&raw).unwrap()
}
fn legacy(common: &Path, doc: &FamilyDocument) -> Vec<u8> {
    fs::create_dir_all(common.join("vwt")).unwrap();
    let raw = bytes(doc);
    fs::write(common.join("vwt/family.json"), &raw).unwrap();
    raw
}
fn specs(names: &[&str]) -> Vec<jsonslug::CollectionSpec> {
    names
        .iter()
        .map(|n| jsonslug::CollectionSpec {
            name: (*n).into(),
            index_paths: vec![],
            fts_paths: vec![],
        })
        .collect()
}
#[test]
fn p1a_migrates_legacy_json_shadow_offline_unknown_head_and_malformed_live_inventory() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    repo(&root, true);
    let common = root.join(".git");
    let store = FamilyStore::new(&common);
    let original = git(&root, &["rev-parse", "HEAD"]);
    let child = tmp.path().join("child");
    let missing = tmp.path().join("missing");
    git(
        &root,
        &["worktree", "add", "-qb", "topic", child.to_str().unwrap()],
    );
    git(
        &root,
        &["worktree", "add", "-qb", "lost", missing.to_str().unwrap()],
    );
    git(&root, &["branch", "dormant"]);
    let old = v1(vec![
        node(0, &root, Some("main"), Some(&original)),
        node(1, &child, Some("topic"), Some(&original)),
        node(2, &missing, Some("lost"), Some(&original)),
    ]);
    let advanced = git(
        &root,
        &["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "advanced"],
    );
    git(&child, &["switch", "--detach", &advanced]);
    fs::remove_dir_all(&missing).unwrap();
    let raw = legacy(&common, &old);
    let upgraded = store.read().unwrap();
    assert_eq!(
        upgraded.places["wt1"].attachment,
        PlaceAttachment::Detached {
            oid: Some(advanced.clone())
        }
    );
    assert_eq!(
        upgraded.places["wt1"]
            .head_cursor
            .as_ref()
            .unwrap()
            .head_oid
            .as_deref(),
        Some(advanced.as_str())
    );
    assert_eq!(
        upgraded.places["wt1"].created_from_oid.as_deref(),
        Some(original.as_str())
    );
    assert_eq!(upgraded.places["wt2"].attachment, PlaceAttachment::Missing);
    assert_eq!(
        upgraded.branches["refs/heads/dormant"].home,
        BranchHome::Shelved
    );
    assert!(!store.db_path().exists());
    assert!(!common.join("vwt/family.v1.bak.json").exists());
    let marker = fs::read(child.join(".git")).unwrap();
    fs::write(child.join(".git"), "not a marker").unwrap();
    assert!(store.read().is_err());
    fs::write(child.join(".git"), marker).unwrap();
    fs::create_dir(store.db_path().parent().unwrap()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(
            store.db_path().parent().unwrap(),
            fs::Permissions::from_mode(0o700),
        )
        .unwrap();
    }
    let mut shadow: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    shadow["_projection"] = serde_json::json!({"engine":"jsonslug", "source":"family.db", "read_only":true,"revision":1});
    let shadow_bytes = serde_json::to_vec(&shadow).unwrap();
    fs::write(store.shadow_path(), &shadow_bytes).unwrap();
    assert_eq!(store.read_shadow().unwrap(), upgraded);
    assert_eq!(fs::read(store.shadow_path()).unwrap(), shadow_bytes);
    assert!(!store.db_path().exists());
    assert!(reject_v1_writer_on_snapshot(&raw).is_ok());
    assert!(reject_v1_writer_on_snapshot(&shadow_bytes).is_ok());
    fs::remove_file(store.shadow_path()).unwrap();
    fs::remove_dir(store.db_path().parent().unwrap()).unwrap();
    ensure_initialized(&common).unwrap();
    assert_eq!(
        fs::read(common.join("vwt/family.v1.bak.json")).unwrap(),
        raw
    );
    let db = jsonslug::Store::open_existing(&store.db_path())
        .unwrap()
        .unwrap();
    assert!(
        reject_v1_writer_on_snapshot(&serde_json::to_vec(&db.document().unwrap()).unwrap())
            .is_err()
    );
    assert!(reject_v1_writer_on_snapshot(&fs::read(store.shadow_path()).unwrap()).is_err());
    assert_eq!(fs::read(common.join("vwt/family.json")).unwrap(), raw);

    let unborn = tmp.path().join("unborn");
    repo(&unborn, false);
    legacy(
        &unborn.join(".git"),
        &v1(vec![node(0, &unborn, Some("main"), None)]),
    );
    assert_eq!(
        FamilyStore::new(&unborn.join(".git"))
            .read()
            .unwrap()
            .places["wt0"]
            .attachment,
        PlaceAttachment::Unborn {
            branch: "main".into()
        }
    );
    let offline = tempfile::tempdir().unwrap();
    let mut n = old.nodes["wt1"].clone();
    n.branch = None;
    n.path = offline.path().join("absent").to_str().unwrap().into();
    let offline_doc = v1(vec![n]);
    let offline_raw = legacy(offline.path(), &offline_doc);
    let s = FamilyStore::new(offline.path());
    let d = s.read().unwrap();
    assert_eq!(
        d.places["wt1"].attachment,
        PlaceAttachment::Detached { oid: None }
    );
    assert_eq!(d.places["wt1"].head_cursor, None);
    assert_eq!(
        d.places["wt1"].created_from_oid.as_deref(),
        Some(original.as_str())
    );
    #[cfg(unix)]
    {
        let target = offline.path().join("owner-data");
        fs::write(&target, b"untouched").unwrap();
        std::os::unix::fs::symlink(&target, offline.path().join("vwt/family.v1.bak.json")).unwrap();
        assert!(ensure_initialized(offline.path()).is_err());
        assert_eq!(fs::read(target).unwrap(), b"untouched");
        assert!(!s.db_path().exists());
        assert_eq!(
            fs::read(offline.path().join("vwt/family.json")).unwrap(),
            offline_raw
        );
    }
}
#[test]
fn p1a_upgrades_existing_two_collection_v1_sqlite_db_via_ensure_initialized_idempotently() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    repo(&root, true);
    let common = root.join(".git");
    let s = FamilyStore::new(&common);
    let oid = git(&root, &["rev-parse", "HEAD"]);
    let old = v1(vec![node(0, &root, Some("main"), Some(&oid))]);
    let raw = bytes(&old);
    let mut db = jsonslug::Store::open(&s.db_path()).unwrap();
    db.initialize_once(&raw, &specs(&["nodes", "pending"]), "vwt_family_v1")
        .unwrap();
    db.project(1, "family.json", false);
    drop(db);
    let disk = fs::read(s.db_path()).unwrap();
    let shadow = fs::read(s.shadow_path()).unwrap();
    assert_eq!(s.read().unwrap().schema, 2);
    assert_eq!(fs::read(s.db_path()).unwrap(), disk);
    assert_eq!(fs::read(s.shadow_path()).unwrap(), shadow);
    assert!(!common.join("vwt/family.v1.bak.json").exists());
    let before = jsonslug::Store::open_existing(&s.db_path())
        .unwrap()
        .unwrap()
        .document()
        .unwrap();
    let report = ensure_initialized(&common).unwrap();
    assert!(report.migrated);
    assert_eq!(report.revision, 2);
    let d = s.read().unwrap();
    assert_eq!(
        d.prev_sha256,
        Some(format!(
            "{:x}",
            Sha256::digest(
                serde_json::to_vec(
                    &serde_json::from_value::<FamilyDocument>(before.clone()).unwrap()
                )
                .unwrap()
            )
        ))
    );
    assert!(common.join("vwt/family.v1.bak.json").is_file());
    assert_eq!(s.search_places("main", 10).unwrap().len(), 1);
    assert_eq!(s.search_branches("main", 10).unwrap().len(), 1);
    let report = ensure_initialized(&common).unwrap();
    assert!(!report.migrated);
    assert!(!report.initialized);
    assert_eq!(s.read().unwrap(), d);
    assert_eq!(
        jsonslug::Store::open_existing(&s.db_path())
            .unwrap()
            .unwrap()
            .revision()
            .unwrap(),
        2
    );
}
fn inject(store: &FamilyStore, d: &FamilyDocument) {
    let mut db = jsonslug::Store::open(&store.db_path()).unwrap();
    let rev = db.revision().unwrap();
    db.write_json(
        &serde_json::to_vec(d).unwrap(),
        &specs(&["nodes", "pending", "places", "branches"]),
        Some(rev),
    )
    .unwrap();
}
#[test]
fn p1a_foundation_invariants_catch_duplicate_active_home_dangling_fork_slots_and_missing_commit() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    repo(&root, true);
    let common = root.join(".git");
    let s = FamilyStore::new(&common);
    git(&root, &["branch", "topic"]);
    ensure_initialized(&common).unwrap();
    let ctx = vibe_wt::RepoContext::discover(&root).unwrap();
    let oid = git(&root, &["rev-parse", "HEAD"]);
    let d = s.read().unwrap();
    let report = verify_family_invariants(&ctx, &[oid.clone()]).unwrap();
    assert_eq!(report.checked_commits, 1);
    assert_eq!(report.places, 1);
    assert_eq!(report.branches, 2);
    let mut bad = d.clone();
    bad.branches.get_mut("refs/heads/topic").unwrap().home = BranchHome::Active {
        place_id: "wt0".into(),
    };
    inject(&s, &bad);
    assert!(verify_family_invariants(&ctx, &[]).is_err());
    let dangling = git(
        &root,
        &[
            "commit-tree",
            "HEAD^{tree}",
            "-p",
            "HEAD",
            "-m",
            "unreachable",
        ],
    );
    bad = d.clone();
    bad.branches
        .get_mut("refs/heads/topic")
        .unwrap()
        .fork_frontier = vec![dangling.clone()];
    inject(&s, &bad);
    assert_eq!(git(&root, &["cat-file", "-t", &dangling]), "commit");
    assert!(
        verify_family_invariants(&ctx, &[])
            .unwrap_err()
            .to_string()
            .contains("unreachable")
    );
    inject(&s, &d);
    assert!(verify_family_invariants(&ctx, &["f".repeat(40)]).is_err());
    bad = d.clone();
    bad.places.get_mut("wt0").unwrap().path = tmp.path().join("different").to_str().unwrap().into();
    bad.sync_legacy_nodes();
    inject(&s, &bad);
    assert!(
        verify_family_invariants(&ctx, &[])
            .unwrap_err()
            .to_string()
            .contains("inventory")
    );
    inject(&s, &d);
    let state = vibe_wt::SlotState {
        version: 1,
        allocations: ["a", "b"]
            .map(|n| vibe_wt::SlotRecord {
                slot: 1,
                path: PathBuf::from(format!("/fixture/{n}")),
                branch: n.into(),
                is_primary: false,
            })
            .into(),
    };
    fs::write(
        common.join("vwt/state.toml"),
        toml::to_string(&state).unwrap(),
    )
    .unwrap();
    assert!(
        verify_family_invariants(&ctx, &[])
            .unwrap_err()
            .to_string()
            .contains("duplicate")
    );
    fs::write(common.join("vwt/state.toml"), "not [toml").unwrap();
    assert!(
        verify_family_invariants(&ctx, &[])
            .unwrap_err()
            .to_string()
            .contains("parse")
    );
}
