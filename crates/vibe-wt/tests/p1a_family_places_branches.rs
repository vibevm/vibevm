use vibe_wt::family::FamilyDocument;

#[test]
fn p1a_step0_schema_v2_defaults_to_two() {
    assert_eq!(FamilyDocument::default().schema, 2);
}

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::family::*;
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
struct Repo {
    tmp: tempfile::TempDir,
    root: PathBuf,
    store: FamilyStore,
}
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
impl Repo {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("main");
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "-qb", "main"]);
        git(&root, &["config", "user.name", "Test"]);
        git(&root, &["config", "user.email", "test@example.invalid"]);
        git(
            &root,
            &[
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--allow-empty",
                "-qm",
                "base",
            ],
        );
        let store = FamilyStore::new(&root.join(".git"));
        ensure_initialized(&root.join(".git")).unwrap();
        Self { tmp, root, store }
    }
    fn edit(&self, edit: impl FnOnce(&mut FamilyDocument)) {
        let mut db = jsonslug::Store::open(&self.store.db_path()).unwrap();
        let (rev, raw) = db.snapshot().unwrap();
        let mut doc: FamilyDocument = serde_json::from_value(raw).unwrap();
        edit(&mut doc);
        doc.validate().unwrap();
        let specs = ["nodes", "pending", "places", "branches"].map(|n| jsonslug::CollectionSpec {
            name: n.into(),
            index_paths: vec![],
            fts_paths: vec![],
        });
        db.write_json(&serde_json::to_vec(&doc).unwrap(), &specs, Some(rev))
            .unwrap();
    }
}
#[test]
fn p1a_place_label_d10_external_git_switch_preserves_lineage_shelf_and_is_idempotent() {
    let r = Repo::new();
    let child = r.tmp.path().join("child");
    let oid = git(&r.root, &["rev-parse", "HEAD"]);
    let op = reserve_create(&r.store, "wt0", "topic", &child, &oid).unwrap();
    git(
        &r.root,
        &["worktree", "add", "-qb", "topic", child.to_str().unwrap()],
    );
    commit_create(&r.store, &op.op_id, TransferMode::DirtyCopy).unwrap();
    let initial = r.store.read().unwrap();
    assert_eq!(initial.places["wt1"].display_coordinate(), "topic");
    assert_eq!(
        initial.branches["refs/heads/topic"]
            .logical_parent
            .as_deref(),
        Some("refs/heads/main")
    );
    let p = set_place_label(&r.store, "wt1", " build room ").unwrap();
    assert_eq!(p.display_coordinate(), "build room : topic");
    assert_eq!(p.path, child.to_str().unwrap());
    assert!(set_place_label(&r.store, "wt1", "\n").is_err());
    assert!(set_place_label(&r.store, "unknown", "x").is_err());
    set_branch_shelf_id(&r.store, "topic", Some("shelf-1".into())).unwrap();
    assert!(set_branch_shelf_id(&r.store, "topic", Some("../bad".into())).is_err());
    let before = r.store.read().unwrap().branches["refs/heads/topic"].clone();
    git(&child, &["switch", "-qc", "other"]);
    let switched = reconcile(&r.store).unwrap();
    let b = &switched.branches["refs/heads/topic"];
    assert_eq!(
        b.home,
        BranchHome::Deferred {
            place_id: "wt1".into()
        }
    );
    assert_eq!(
        (
            &b.logical_parent,
            &b.merge_target,
            &b.fork_frontier,
            &b.fork_confidence,
            &b.shelf_id
        ),
        (
            &before.logical_parent,
            &before.merge_target,
            &before.fork_frontier,
            &before.fork_confidence,
            &before.shelf_id
        )
    );
    assert_eq!(
        switched.places["wt1"].display_coordinate(),
        "build room : other"
    );
    assert!(
        switched.places["wt1"]
            .head_cursor
            .as_ref()
            .unwrap()
            .reflog_tip_entry
            .is_some()
    );
    assert_eq!(reconcile(&r.store).unwrap(), switched);
    git(&child, &["switch", "--detach", "-q"]);
    let detached = reconcile(&r.store).unwrap();
    assert_eq!(
        detached.places["wt1"].created_from_oid.as_deref(),
        Some(oid.as_str())
    );
    assert_eq!(
        detached.places["wt1"].display_coordinate(),
        format!("build room : @{}", &oid[..7])
    );
    assert_eq!(
        detached.branches["refs/heads/other"].home,
        BranchHome::Deferred {
            place_id: "wt1".into()
        }
    );
    assert_eq!(
        detached.branches["refs/heads/topic"].shelf_id.as_deref(),
        Some("shelf-1")
    );
    assert_eq!(reconcile(&r.store).unwrap(), detached);
    git(&r.root, &["worktree", "remove", child.to_str().unwrap()]);
    let gone = reconcile(&r.store).unwrap();
    assert!(!gone.places.contains_key("wt1"));
    assert_eq!(gone.branches["refs/heads/topic"].home, BranchHome::Shelved);
}
fn pr(oid: &str) -> PullRequestObservation {
    PullRequestObservation {
        number: 7,
        state: "closed".into(),
        head_oid: oid.into(),
        base_ref: "refs/heads/main".into(),
        observed_at_ms: 10,
        last_error: None,
    }
}
#[test]
fn p1a_branch_full_ref_collision_upstream_lexical_fallback_edge_repair_and_denied_network() {
    let r = Repo::new();
    let oid = git(&r.root, &["rev-parse", "HEAD"]);
    git(
        &r.root,
        &["remote", "add", "origin", "https://127.0.0.1:9/denied.git"],
    );
    for b in [
        "origin/topic",
        "configured",
        "fallback",
        "lex",
        "observer",
        "parent",
        "doomed",
        "shelf",
    ] {
        git(&r.root, &["branch", b]);
    }
    for remote in [
        "origin/topic",
        "origin/configured",
        "upstream/special",
        "origin/fallback",
        "alpha/lex",
        "zeta/lex",
        "origin/gone",
    ] {
        git(
            &r.root,
            &["update-ref", &format!("refs/remotes/{remote}"), &oid],
        );
    }
    git(
        &r.root,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/topic",
        ],
    );
    git(&r.root, &["config", "branch.configured.remote", "upstream"]);
    git(
        &r.root,
        &["config", "branch.configured.merge", "refs/heads/special"],
    );
    let d = reconcile(&r.store).unwrap();
    assert!(d.branches.contains_key("refs/heads/origin/topic"));
    assert!(matches!(
        d.branches["refs/remotes/origin/topic"].home,
        BranchHome::RemoteOnly { .. }
    ));
    assert!(!d.branches.contains_key("refs/remotes/origin/HEAD"));
    for (b, remote) in [
        ("configured", "upstream/special"),
        ("fallback", "origin/fallback"),
        ("lex", "alpha/lex"),
    ] {
        assert_eq!(
            d.branches[&local_branch_ref(b)]
                .remote_cache
                .as_ref()
                .unwrap()
                .tracking_ref
                .as_deref(),
            Some(format!("refs/remotes/{remote}").as_str())
        );
    }
    assert!(set_branch_shelf_id(&r.store, "refs/remotes/origin/topic", Some("s".into())).is_err());
    let observation = pr(&oid);
    assert!(observation.is_confirmed_closed_for_tip(Some(&oid), 10, 20));
    assert!(!observation.is_confirmed_closed_for_tip(None, 10, 20));
    assert!(!observation.is_confirmed_closed_for_tip(Some(&oid), 9, 20));
    let mut broken = observation.clone();
    broken.last_error = Some("offline".into());
    assert!(!broken.is_confirmed_closed_for_tip(Some(&oid), 10, 20));
    record_cached_pr_observation(&r.store, "refs/remotes/origin/topic", observation.clone())
        .unwrap();
    r.edit(|d| {
        let b = d.branches.get_mut("refs/heads/observer").unwrap();
        b.logical_parent = Some("refs/remotes/origin/topic".into());
        b.merge_target = Some("refs/remotes/origin/gone".into());
        d.branches
            .get_mut("refs/remotes/origin/gone")
            .unwrap()
            .logical_parent = Some("refs/heads/parent".into());
    });
    git(&r.root, &["branch", "topic"]);
    let absorbed = reconcile(&r.store).unwrap();
    assert!(!absorbed.branches.contains_key("refs/remotes/origin/topic"));
    assert_eq!(
        absorbed.branches["refs/heads/topic"]
            .remote_cache
            .as_ref()
            .unwrap()
            .pull_request,
        Some(observation.clone())
    );
    assert_eq!(
        absorbed.branches["refs/heads/observer"]
            .logical_parent
            .as_deref(),
        Some("refs/heads/topic")
    );
    assert_eq!(
        absorbed.branches["refs/heads/observer"]
            .merge_target
            .as_deref(),
        Some("refs/remotes/origin/gone")
    );
    git(&r.root, &["update-ref", "-d", "refs/remotes/origin/gone"]);
    let gone = reconcile(&r.store).unwrap();
    assert_eq!(
        gone.branches["refs/heads/observer"].merge_target.as_deref(),
        Some("refs/heads/parent")
    );
    r.edit(|d| {
        d.branches
            .get_mut("refs/heads/doomed")
            .unwrap()
            .logical_parent = Some("refs/heads/parent".into());
        let b = d.branches.get_mut("refs/heads/observer").unwrap();
        b.logical_parent = Some("refs/heads/doomed".into());
        b.merge_target = Some("refs/heads/doomed".into());
    });
    set_branch_shelf_id(&r.store, "shelf", Some("kept".into())).unwrap();
    git(&r.root, &["branch", "-D", "doomed", "shelf"]);
    let deleted = reconcile(&r.store).unwrap();
    assert_eq!(
        deleted.branches["refs/heads/observer"]
            .logical_parent
            .as_deref(),
        Some("refs/heads/parent")
    );
    assert_eq!(
        deleted.branches["refs/heads/observer"]
            .merge_target
            .as_deref(),
        Some("refs/heads/parent")
    );
    assert_eq!(
        deleted.branches["refs/heads/shelf"].shelf_id.as_deref(),
        Some("kept")
    );
    assert_eq!(deleted.branches["refs/heads/shelf"].last_tip, None);
    let changed = git(
        &r.root,
        &["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "remote"],
    );
    git(
        &r.root,
        &["update-ref", "refs/remotes/origin/topic", &changed],
    );
    let refreshed = reconcile(&r.store).unwrap();
    assert_eq!(
        refreshed.branches["refs/heads/topic"]
            .remote_cache
            .as_ref()
            .unwrap()
            .pull_request,
        Some(observation)
    );
    assert_eq!(reconcile(&r.store).unwrap(), refreshed);
    #[cfg(unix)]
    audited_offline(&r);
}
#[cfg(unix)]
fn audited_offline(r: &Repo) {
    use std::os::unix::fs::PermissionsExt;
    let bin = r.tmp.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let shim = bin.join("git");
    let real = Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .unwrap();
    let real = String::from_utf8(real.stdout).unwrap();
    fs::write(&shim, "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$AUDIT\"\ncase \" $* \" in *' fetch '*|*' ls-remote '*|*' pull '*) exit 99;; esac\nexec \"$REAL_GIT\" \"$@\"\n").unwrap();
    fs::set_permissions(&shim, fs::Permissions::from_mode(0o755)).unwrap();
    let log = r.tmp.path().join("git.argv");
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "p1a_offline_shim_child"])
        .env("P1A_COMMON", r.root.join(".git"))
        .env("AUDIT", &log)
        .env("REAL_GIT", real.trim())
        .env(
            "PATH",
            std::env::join_paths(
                std::iter::once(bin)
                    .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
            )
            .unwrap(),
        )
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let argv = fs::read_to_string(log).unwrap();
    assert!(argv.contains("protocol.allow=never"));
    assert!(argv.contains("--no-lazy-fetch"));
    assert!(!argv.contains("ls-remote"));
}
#[test]
#[ignore = "subprocess with audited Git environment"]
fn p1a_offline_shim_child() {
    let p = std::env::var_os("P1A_COMMON").unwrap();
    reconcile(&FamilyStore::new(Path::new(&p))).unwrap();
}
