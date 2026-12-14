//! Witnesses for the family document/engine revision boundary and ordinary removal.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-INTEGRATION");
use jsonslug::Store;
use serde_json::{Value, json};
use std::{fs, path::Path, sync::Barrier};
use vibe_wt::family::*;

struct Legacy {
    root: tempfile::TempDir,
    family: FamilyStore,
    doc: FamilyDocument,
    bytes: Vec<u8>,
    expected_v2: FamilyDocument,
}
impl Legacy {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let node = FamilyNode {
            id: "wt1".into(),
            parent_id: None,
            git_id: "worktrees/linked".into(),
            path: root.path().join("linked").to_str().unwrap().into(),
            branch: Some("feat/a-b".into()),
            created_from_oid: None,
            transfer_mode: TransferMode::Discovered,
            rainbow_slot: 87,
            reparented_from: None,
            created_at_ms: 381,
        };
        let pending = PendingOp {
            op_id: "remove-wt1".into(),
            kind: PendingKind::Remove,
            node_id: node.id.clone(),
            parent_id: None,
            expected_branch: node.branch.clone(),
            expected_path: node.path.clone(),
            expected_oid: None,
            phase: PendingPhase::Reserved,
            created_at_ms: 382,
        };
        let doc = FamilyDocument {
            schema: 1,
            places: Default::default(),
            branches: Default::default(),
            revision: 731,
            prev_sha256: Some("ab".repeat(32)),
            next_id: 213,
            nodes: [(node.id.clone(), node)].into(),
            pending: [(pending.op_id.clone(), pending)].into(),
        };
        doc.validate().unwrap();
        let mut raw = serde_json::to_value(&doc).unwrap();
        raw.as_object_mut().unwrap().remove("places");
        raw.as_object_mut().unwrap().remove("branches");
        let bytes = serde_json::to_vec_pretty(&raw).unwrap();
        let n = &doc.nodes["wt1"];
        let place = PlaceRecord {
            id: n.id.clone(),
            reg_generation: 1,
            git_id: n.git_id.clone(),
            path: n.path.clone(),
            label: "feat/a-b".into(),
            parent_place: None,
            created_from_oid: None,
            transfer_mode: n.transfer_mode,
            rainbow_slot: n.rainbow_slot,
            reparented_from: None,
            attachment: PlaceAttachment::Attached {
                branch: "feat/a-b".into(),
            },
            head_cursor: Some(HeadCursor {
                head_oid: None,
                attached_branch: n.branch.clone(),
                reflog_tip_entry: None,
            }),
            created_at_ms: n.created_at_ms,
        };
        let branch = BranchRecord {
            full_ref: "refs/heads/feat/a-b".into(),
            name: "feat/a-b".into(),
            last_tip: None,
            logical_parent: None,
            merge_target: None,
            fork_frontier: vec![],
            fork_confidence: ForkConfidence::Unknown,
            home: BranchHome::Active {
                place_id: "wt1".into(),
            },
            shelf_id: None,
            remote_cache: None,
            updated_at_ms: 381,
        };
        let mut expected_v2 = doc.clone();
        expected_v2.schema = 2;
        expected_v2.places.insert("wt1".into(), place);
        expected_v2.branches.insert(branch.full_ref.clone(), branch);
        expected_v2.sync_legacy_nodes();
        fs::create_dir(root.path().join("vwt")).unwrap();
        fs::write(root.path().join("vwt/family.json"), &bytes).unwrap();
        let family = FamilyStore::new(root.path());
        Self {
            root,
            family,
            doc,
            bytes,
            expected_v2,
        }
    }
    fn migrate(&self) {
        mark_phase(&self.family, "remove-wt1", PendingPhase::Reserved).unwrap();
    }
    fn engine(&self) -> u64 {
        Store::open_existing(&self.family.db_path())
            .unwrap()
            .unwrap()
            .revision()
            .unwrap()
    }
}

#[test]
fn d2_fam_legacy_migration_race_and_crash_gap() {
    for crash_gap in [false, true] {
        let f = Legacy::new();
        if crash_gap {
            drop(Store::open(&f.family.db_path()).unwrap());
        }
        assert!(!f.family.is_initialized().unwrap());
        assert_eq!(f.family.read().unwrap(), f.expected_v2);
        let barrier = Barrier::new(4);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    barrier.wait();
                    f.migrate();
                });
            }
        });
        assert_eq!(f.engine(), 1);
        assert!(f.family.is_initialized().unwrap());
        assert_eq!(f.family.read().unwrap(), f.expected_v2);
        assert_eq!(
            fs::read(f.root.path().join("vwt/family.json")).unwrap(),
            f.bytes
        );
    }
}

#[test]
fn d2_fam_mutation_durability_shadow_and_strict_envelope() {
    let f = Legacy::new();
    f.migrate();
    mark_partial(&f.family, "remove-wt1").unwrap();
    let doc = f.family.read().unwrap();
    assert_eq!(doc.revision, 732);
    assert_eq!(f.engine(), 2);
    assert_eq!(doc.pending["remove-wt1"].phase, PendingPhase::Partial);
    assert_eq!(f.family.read_shadow().unwrap(), doc);
    let path = f.family.shadow_path();
    let text = fs::read_to_string(&path).unwrap();
    let original: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        original["_projection"],
        json!({"engine":"jsonslug","source":"family.db","revision":2,"read_only":true})
    );
    for (field, val) in [
        ("engine", json!("other")),
        ("source", json!("other.db")),
        ("read_only", json!(false)),
        ("revision", json!(-1)),
        ("extra", Value::Null),
    ] {
        let mut bad = original.clone();
        bad["_projection"][field] = val;
        fs::write(&path, bad.to_string()).unwrap();
        assert!(f.family.read_shadow().is_err(), "{field}");
    }
    for (from, to) in [
        ("\"schema\":", "\"extra\": 1, \"schema\":"),
        ("\"next_id\":", "\"next_id\": 12, \"next_id\":"),
        ("\"source\":", "\"source\": \"family.db\", \"source\":"),
        (
            "\"rainbow_slot\":",
            "\"rainbow_slot\": 87, \"rainbow_slot\":",
        ),
    ] {
        fs::write(&path, text.replace(from, to)).unwrap();
        assert!(f.family.read_shadow().is_err(), "{from}");
    }
    assert_eq!(f.family.read().unwrap(), doc);
}

#[test]
fn d2_fam_read_noncreating_and_readonly() {
    let root = tempfile::tempdir().unwrap();
    let s = FamilyStore::new(root.path());
    assert_eq!(s.read().unwrap(), FamilyDocument::default());
    assert!(!s.is_initialized().unwrap());
    assert!(s.flush_shadow().is_err());
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    let f = Legacy::new();
    f.migrate();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let db = f.family.db_path();
        let dir = db.parent().unwrap();
        fs::set_permissions(&db, fs::Permissions::from_mode(0o400)).unwrap();
        fs::set_permissions(dir, fs::Permissions::from_mode(0o500)).unwrap();
        assert_eq!(f.family.read().unwrap(), f.expected_v2);
        assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
    }
}

#[test]
fn d2_fam_fts_search_nodes() {
    let f = Legacy::new();
    assert!(f.family.search_nodes("feat/a-b", 10).unwrap().is_empty());
    assert!(!f.family.db_path().parent().unwrap().exists());
    f.migrate();
    assert_eq!(
        f.family.search_nodes("feat/a-b", 10).unwrap(),
        [f.doc.nodes["wt1"].clone()]
    );
}

#[test]
fn d2_fam_foreign_unmarked_is_never_migrated() {
    let f = Legacy::new();
    let mut db = Store::open(&f.family.db_path()).unwrap();
    db.write_json(b"{\"other\":1}", &[], Some(0)).unwrap();
    assert!(f.family.is_initialized().is_err());
    assert!(f.family.read().is_err());
    assert!(f.family.search_nodes("feat", 1).is_err());
    assert!(mark_partial(&f.family, "remove-wt1").is_err());
    assert_eq!(db.snapshot().unwrap(), (1, json!({"other":1})));
}

#[cfg(unix)]
fn git_shim(root: &Path, script: &str) -> std::process::Command {
    use std::{os::unix::fs::PermissionsExt, process::Command};
    let dir = root.join("bin");
    fs::create_dir(&dir).unwrap();
    let shim = dir.join("git");
    fs::write(&shim, script).unwrap();
    fs::set_permissions(&shim, fs::Permissions::from_mode(0o755)).unwrap();
    let path = vibe_wt::WtEnv::from_process().path.unwrap();
    let paths = std::env::split_paths(&path).collect::<Vec<_>>();
    let git = paths
        .iter()
        .map(|p| p.join("git"))
        .find(|p| p.is_file())
        .unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_vwt"));
    cmd.env("HOME", root)
        .env("VWT_CONFIG_PATH", root.join("missing"))
        .env("VIBE_SETTINGS", root.join("settings"))
        .env("XDG_CONFIG_HOME", root)
        .env(
            "PATH",
            std::env::join_paths(std::iter::once(dir).chain(paths)).unwrap(),
        )
        .env("REAL_GIT", git);
    cmd
}

#[cfg(unix)]
#[test]
#[ignore = "invoked only by the family reconciliation interleaving fixture"]
fn interleaved_external_write() {
    let common = std::env::current_dir().unwrap();
    let s = FamilyStore::new(&common);
    let mut db = Store::open(&s.db_path()).unwrap();
    let (rev, mut doc) = db.snapshot().unwrap();
    doc["next_id"] = json!(581);
    db.write_json(&serde_json::to_vec(&doc).unwrap(), &[], Some(rev))
        .unwrap();
}

#[cfg(unix)]
#[test]
fn d2_fam_forced_engine_cas_conflict_no_replay() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path();
    assert!(
        vibe_wt::run_git(repo, &["init", "-b", "main"], &[], None)
            .unwrap()
            .success
    );
    let f = Legacy::new();
    fs::rename(f.root.path().join("vwt"), repo.join(".git/vwt")).unwrap();
    let store = FamilyStore::new(&repo.join(".git"));
    mark_phase(&store, "remove-wt1", PendingPhase::Reserved).unwrap();
    fs::write(store.shadow_path(), b"external edit").unwrap();
    let mut cmd = git_shim(
        repo,
        r#"#!/bin/sh
if [ "$*" = "--git-dir=. worktree list --porcelain -z" ]; then
    printf x >> "$COUNT"
    "$TEST_EXE" --ignored --exact interleaved_external_write >&2 || exit 21
fi
exec "$REAL_GIT" "$@"
"#,
    );
    let count = repo.join("callbacks");
    let out = cmd
        .current_dir(repo)
        .arg("family")
        .env("TEST_EXE", std::env::current_exe().unwrap())
        .env("COUNT", &count)
        .output()
        .unwrap();
    assert!(!out.status.success());
    let message = String::from_utf8_lossy(&out.stderr);
    assert!(message.contains("revision conflict"), "{message}");
    assert_eq!(fs::read(count).unwrap(), b"x");
    assert_eq!(store.read().unwrap().next_id, 581);
    assert_eq!(store.read().unwrap().revision, 731);
    let report = store.flush_shadow().unwrap();
    assert_eq!(report.projection_status, ProjectionStatus::Conflict);
    assert_eq!(report.engine_revision, 2);
    assert_eq!(report.projection_revision, Some(1));
    assert_eq!(fs::read(store.shadow_path()).unwrap(), b"external edit");
}

#[cfg(unix)]
#[test]
fn d2_fam_ordinary_remove_branch_cas_and_occupancy() {
    fn git(repo: &Path, args: &[&str]) -> String {
        let out = vibe_wt::run_git(repo, args, &[], None).unwrap();
        assert!(
            out.success,
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout_trimmed()
    }
    for scenario in ["advance", "occupy", "ordinary"] {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("main");
        fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "-b", "main"]);
        git(&repo, &["config", "user.name", "Test"]);
        git(&repo, &["config", "user.email", "test@example.invalid"]);
        git(
            &repo,
            &[
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--allow-empty",
                "-m",
                "base",
            ],
        );
        let wt = tmp.path().join("linked");
        git(
            &repo,
            &["worktree", "add", "-b", "topic", wt.to_str().unwrap()],
        );
        let store = FamilyStore::new(&repo.join(".git"));
        assert_eq!(reconcile(&store).unwrap().nodes.len(), 2);
        let before = Store::open_existing(&store.db_path())
            .unwrap()
            .unwrap()
            .revision()
            .unwrap();
        let base = git(&repo, &["rev-parse", "HEAD"]);
        let tip = git(
            &repo,
            &["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "advanced"],
        );
        let mut cmd = git_shim(
            tmp.path(),
            r#"#!/bin/sh
case "$SCENARIO:$*" in
 advance:update-ref*' -d refs/heads/topic '*) "$REAL_GIT" update-ref refs/heads/topic "$TIP" || exit 2 ;;
 'occupy:worktree list --porcelain -z') if [ ! -e "$LINKED/.git" ] && [ ! -e "$OTHER" ]; then "$REAL_GIT" worktree add -q "$OTHER" topic || exit 2; fi ;;
esac
exec "$REAL_GIT" "$@"
"#,
        );
        let out = cmd
            .current_dir(&repo)
            .args(["remove", "topic", "--foreground", "--yes"])
            .env("TIP", &tip)
            .env("LINKED", &wt)
            .env("OTHER", tmp.path().join("other"))
            .env("SCENARIO", scenario)
            .output()
            .unwrap();
        let diagnostic = String::from_utf8_lossy(&out.stderr);
        if scenario == "ordinary" {
            assert!(out.status.success(), "{diagnostic}");
            assert!(git(&repo, &["branch", "--list", "topic"]).is_empty());
        } else {
            assert!(!out.status.success(), "{scenario}");
            assert!(
                diagnostic.contains(if scenario == "advance" {
                    "proven tip"
                } else {
                    "checked out in another"
                }),
                "{diagnostic}"
            );
            assert_eq!(
                git(&repo, &["rev-parse", "refs/heads/topic"]),
                if scenario == "advance" { &tip } else { &base }.as_str()
            );
        }
        assert!(!wt.exists());
        assert!(store.is_initialized().unwrap());
        assert_eq!(store.read().unwrap().nodes.len(), 1);
        assert!(
            Store::open_existing(&store.db_path())
                .unwrap()
                .unwrap()
                .revision()
                .unwrap()
                > before
        );
    }
}
