//! Wave 2A omnichannel vibe-wt APIs: place relabel, clean-leaf F8 gate, quick preview, purge-now.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use vibe_wt::{
    CleanLeafVerdict, PlaceQuickPreview, PlaceRelabelReport, classify_clean_leaf_place,
    inspect_place_quick_preview, run_place_relabel,
};

#[test]
fn p2a_step0_exports_compile_red() {
    let _ = (
        std::mem::size_of::<PlaceRelabelReport>(),
        std::mem::size_of::<CleanLeafVerdict>(),
        std::mem::size_of::<PlaceQuickPreview>(),
        run_place_relabel
            as fn(&std::path::Path, Option<&str>, &str) -> vibe_wt::WtResult<PlaceRelabelReport>,
        classify_clean_leaf_place
            as fn(
                &std::path::Path,
                &vibe_wt::WtEnv,
                Option<&str>,
            ) -> vibe_wt::WtResult<CleanLeafVerdict>,
        inspect_place_quick_preview
            as fn(
                &std::path::Path,
                &vibe_wt::WtEnv,
                Option<&str>,
            ) -> vibe_wt::WtResult<PlaceQuickPreview>,
    );
}

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::{
    RemoveOptions, RepoContext, WtEnv,
    family::{self, FamilyStore},
};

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
struct Fixture {
    _tmp: tempfile::TempDir,
    main: PathBuf,
    child: PathBuf,
    common: PathBuf,
    env: WtEnv,
}
impl Fixture {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let main = tmp.path().join("main");
        fs::create_dir(&main).unwrap();
        git(&main, &["init", "-qb", "main"]);
        git(&main, &["config", "user.name", "Tester"]);
        git(&main, &["config", "user.email", "test@example.org"]);
        fs::write(main.join("file"), "base\n").unwrap();
        fs::write(main.join(".gitignore"), ".env.vwt\n.vwt.local.toml\n").unwrap();
        git(&main, &["add", "."]);
        git(&main, &["commit", "-qm", "base"]);
        let env = WtEnv::empty();
        let child = vibe_wt::run_switch(
            &main,
            &env,
            &vibe_wt::SwitchOptions {
                target: "topic".into(),
                child: true,
                create: true,
                no_cd: true,
                ..Default::default()
            },
        )
        .unwrap()
        .target_path;
        let common = RepoContext::discover(&main).unwrap().git_common_dir;
        Self {
            _tmp: tmp,
            main,
            child,
            common,
            env,
        }
    }
    fn verdict(&self) -> CleanLeafVerdict {
        classify_clean_leaf_place(&self.child, &self.env, None).unwrap()
    }
    fn preview(&self) -> PlaceQuickPreview {
        inspect_place_quick_preview(&self.child, &self.env, None).unwrap()
    }
    fn commit(&self) {
        fs::write(self.child.join("file"), "topic\n").unwrap();
        git(&self.child, &["add", "file"]);
        git(&self.child, &["commit", "-qm", "topic change"]);
    }
    fn options(&self) -> RemoveOptions {
        RemoveOptions {
            target: Some("topic".into()),
            no_cd: true,
            foreground: true,
            ..Default::default()
        }
    }
    fn resource(&self, path: &Path) {
        fs::write(
            path.join(".vwt.local.toml"),
            "[[resource]]\nname='db'\nup='exit 9'\ndown='exit 9'\n",
        )
        .unwrap();
    }
}
fn reasons(v: CleanLeafVerdict) -> Vec<String> {
    match v {
        CleanLeafVerdict::RequiresConfirmation { reasons } => reasons,
        other => panic!("expected reasons, got {other:?}"),
    }
}
fn has(v: CleanLeafVerdict, text: &str) {
    let r = reasons(v);
    assert!(r.iter().any(|s| s.contains(text)), "{text}: {r:?}");
}
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .map(|e| {
            let e = e.unwrap();
            let data = if e.file_type().is_symlink() {
                fs::read_link(e.path())
                    .unwrap()
                    .as_os_str()
                    .as_encoded_bytes()
                    .to_vec()
            } else if e.file_type().is_file() {
                fs::read(e.path()).unwrap()
            } else {
                vec![]
            };
            (e.path().strip_prefix(root).unwrap().to_owned(), data)
        })
        .collect()
}
#[test]
fn relabel_preserves_path_branch_and_rejects_all_controls_before_discovery() {
    let f = Fixture::new();
    let before = f.preview();
    let branch = git(&f.child, &["symbolic-ref", "HEAD"]);
    let r = run_place_relabel(&f.main, Some("topic"), "  My work  ").unwrap();
    assert_eq!(r.place_id, before.place_id.unwrap());
    assert_eq!(r.previous_label, before.place_label);
    assert_eq!(r.new_label, "My work");
    assert_eq!(r.worktree_path, f.child);
    assert!(f.child.is_dir());
    assert_eq!(git(&f.child, &["symbolic-ref", "HEAD"]), branch);
    let persisted = FamilyStore::new(&f.common).read().unwrap();
    assert_eq!(persisted.places[&r.place_id].label, "My work");
    let before = snapshot(f._tmp.path());
    for label in [
        "", "   ", "\t", "x\x07", "x\t", "\nx", "x\r", "x\0", "x\u{85}",
    ] {
        let e = run_place_relabel(&f._tmp.path().join("not-a-repo"), None, label).unwrap_err();
        assert!(e.to_string().contains("control characters"));
        assert!(run_place_relabel(&f.child, None, label).is_err());
    }
    assert_eq!(snapshot(f._tmp.path()), before);
}
#[test]
fn clean_unmerged_leaf_is_reversible_and_retains_branch() {
    let f = Fixture::new();
    f.commit();
    let oid = git(&f.child, &["rev-parse", "HEAD"]);
    assert_eq!(f.verdict(), CleanLeafVerdict::CleanLeaf);
    let r = vibe_wt::run_remove(&f.main, &f.env, &f.options()).unwrap();
    assert!(!r.branch_deleted);
    assert!(!r.purged_immediately);
    assert!(r.retain_until_epoch_secs.is_some());
    assert_eq!(git(&f.main, &["rev-parse", "topic"]), oid);
    assert!(!f.child.exists());
}
#[test]
fn primary_accumulates_children_dirty_and_resources() {
    let f = Fixture::new();
    f.resource(&f.main);
    fs::write(f.main.join("untracked"), "dirty").unwrap();
    let r = reasons(classify_clean_leaf_place(&f.main, &f.env, None).unwrap());
    for expected in ["primary", "child", "dirty", "resources"] {
        assert!(r.iter().any(|s| s.contains(expected)), "{expected}: {r:?}");
    }
}
#[test]
fn dirty_locked_resource_and_parent_leaf_gates() {
    let f = Fixture::new();
    fs::write(f.child.join("untracked"), "dirty").unwrap();
    has(f.verdict(), "dirty");
    fs::remove_file(f.child.join("untracked")).unwrap();
    git(&f.main, &["worktree", "lock", f.child.to_str().unwrap()]);
    has(f.verdict(), "locked");
    assert!(f.preview().is_locked);
    git(&f.main, &["worktree", "unlock", f.child.to_str().unwrap()]);
    f.resource(&f.child);
    has(f.verdict(), "resources");
    assert_eq!(f.preview().resource_names, ["db"]);
    fs::remove_file(f.child.join(".vwt.local.toml")).unwrap();
    vibe_wt::run_switch(
        &f.child,
        &f.env,
        &vibe_wt::SwitchOptions {
            target: "grandchild".into(),
            child: true,
            create: true,
            no_cd: true,
            ..Default::default()
        },
    )
    .unwrap();
    has(f.verdict(), "child");
}
#[test]
fn all_live_leases_block_even_owned_and_missing_record_but_stale_does_not() {
    let mut f = Fixture::new();
    let lease =
        vibe_wt::lease::acquire_agent_lease(&f.common, &f.child, Some("topic"), "test-holder")
            .unwrap();
    has(f.verdict(), "active agent lease");
    f.env.lease_owners = Some(lease.owner_proof().into());
    has(f.verdict(), "active agent lease");
    assert_eq!(
        f.preview().active_lease_agent.as_deref(),
        Some("test-holder")
    );
    let json = fs::read_dir(f.common.join("vwt/leases"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|e| e == "json"))
        .unwrap();
    let bytes = fs::read(&json).unwrap();
    fs::remove_file(&json).unwrap();
    let before = snapshot(f._tmp.path());
    has(f.verdict(), "active agent lease");
    assert_eq!(snapshot(f._tmp.path()), before);
    drop(lease);
    // Modern operation-lock endpoint exists, but neither lock is busy.
    fs::write(&json, bytes).unwrap();
    let before = snapshot(f._tmp.path());
    assert!(f.verdict().is_clean_leaf());
    assert!(f.preview().active_lease_agent.is_none());
    assert_eq!(snapshot(f._tmp.path()), before);
}
#[test]
fn detached_commits_require_a_reference() {
    let f = Fixture::new();
    git(&f.child, &["switch", "--detach"]);
    f.commit();
    has(f.verdict(), "unreferenced detached");
    assert!(f.preview().is_detached);
    git(&f.child, &["branch", "saved"]);
    assert!(f.verdict().is_clean_leaf());
}
#[test]
fn preview_reports_identity_counts_history_and_slot_without_writes() {
    let f = Fixture::new();
    f.commit();
    fs::write(f.main.join("other"), "main\n").unwrap();
    git(&f.main, &["add", "other"]);
    git(&f.main, &["commit", "-qm", "main change"]);
    run_place_relabel(&f.child, None, "Review").unwrap();
    let before = snapshot(f._tmp.path());
    let p = f.preview();
    assert!(p.place_id.is_some());
    assert_eq!(p.place_label, "Review");
    assert_eq!(p.branch.as_deref(), Some("topic"));
    assert_eq!(p.worktree_path, f.child);
    assert_eq!(p.slot, Some(1));
    assert_eq!((p.ahead_of_target, p.behind_of_target), (1, 1));
    assert!(!p.integrated);
    assert_eq!(p.target_branch.as_deref(), Some("main"));
    assert_eq!(p.recent_commits.len(), 2);
    assert_eq!(p.recent_commits[0].subject, "topic change");
    assert_eq!(
        p.head_short_oid.as_ref(),
        Some(&p.recent_commits[0].short_oid)
    );
    assert!(
        p.diffstat_summary
            .as_ref()
            .unwrap()
            .contains("1 file changed")
    );
    assert_eq!(p.dirty_count, 0);
    assert!(!p.sleeping);
    assert_eq!(p.shelf_count_for_place, 0);
    assert!(f.verdict().is_clean_leaf());
    assert_eq!(snapshot(f._tmp.path()), before);
    for _ in 0..6 {
        git(&f.child, &["commit", "--allow-empty", "-qm", "extra"]);
    }
    assert_eq!(f.preview().recent_commits.len(), 5);
}
#[cfg(unix)]
#[test]
fn external_drivers_hooks_and_filters_never_execute() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    f.commit();
    let marker = f._tmp.path().join("executed");
    let script = f._tmp.path().join("external");
    fs::write(
        &script,
        format!("#!/bin/sh\ntouch '{}'\nexit 1\n", marker.display()),
    )
    .unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    for key in [
        "diff.test.command",
        "diff.test.textconv",
        "diff.external",
        "core.fsmonitor",
    ] {
        git(&f.main, &["config", key, script.to_str().unwrap()]);
    }
    fs::write(f.common.join("info/attributes"), "file diff=test\n").unwrap();
    let hook = f.common.join("hooks/post-index-change");
    fs::copy(&script, &hook).unwrap();
    let before = snapshot(f._tmp.path());
    assert!(f.verdict().is_clean_leaf());
    assert!(
        f.preview()
            .diffstat_summary
            .unwrap()
            .contains("1 file changed")
    );
    assert_eq!(snapshot(f._tmp.path()), before);
    assert!(!marker.exists());
    git(
        &f.main,
        &["config", "filter.test.clean", script.to_str().unwrap()],
    );
    fs::write(
        f.common.join("info/attributes"),
        "file filter=test diff=test\n",
    )
    .unwrap();
    let before = snapshot(f._tmp.path());
    has(f.verdict(), "external Git filter");
    assert!(inspect_place_quick_preview(&f.child, &f.env, None).is_err());
    assert_eq!(snapshot(f._tmp.path()), before);
}
#[test]
fn pending_and_uncertain_metadata_are_never_clean() {
    let f = Fixture::new();
    // An uninitialized sibling fixture lets us publish a plain legacy snapshot.
    let tmp = tempfile::tempdir().unwrap();
    git(tmp.path(), &["init", "-qb", "main"]);
    git(tmp.path(), &["config", "user.name", "Tester"]);
    git(tmp.path(), &["config", "user.email", "test@example.org"]);
    git(tmp.path(), &["commit", "--allow-empty", "-qm", "base"]);
    let common = tmp.path().join(".git");
    let store = FamilyStore::new(&common);
    let mut doc = family::overlay_live_inventory(&store).unwrap();
    doc.revision = 1;
    doc.pending.insert(
        "pending".into(),
        family::PendingOp {
            op_id: "pending".into(),
            kind: family::PendingKind::Create,
            node_id: "wt1".into(),
            parent_id: Some("wt0".into()),
            expected_branch: Some("pending".into()),
            expected_path: tmp.path().join("future").to_string_lossy().into(),
            expected_oid: Some(git(tmp.path(), &["rev-parse", "HEAD"])),
            phase: family::PendingPhase::Reserved,
            created_at_ms: 1,
        },
    );
    doc.next_id = 2;
    doc.validate().unwrap();
    fs::create_dir_all(common.join("vwt")).unwrap();
    fs::write(
        common.join("vwt/family.json"),
        serde_json::to_vec(&doc).unwrap(),
    )
    .unwrap();
    has(
        classify_clean_leaf_place(tmp.path(), &f.env, None).unwrap(),
        "pending",
    );
    fs::write(f.child.join(".vwt.local.toml"), "broken = [").unwrap();
    has(f.verdict(), "uncertain resource");
}
#[test]
fn purge_now_removes_directory_without_retained_live_trash() {
    let f = Fixture::new();
    assert!(f.verdict().is_clean_leaf());
    let r = vibe_wt::ops_remove::run_remove_observed_with_purge(
        &f.main,
        &f.env,
        &f.options(),
        None,
        true,
        None,
    )
    .unwrap();
    assert!(r.purged_immediately);
    assert!(!f.child.exists());
    let rows = vibe_wt::ops_trash::trash_status(&f.common).unwrap();
    assert!(
        rows.as_array()
            .unwrap()
            .iter()
            .all(|r| r["phase"] == "done")
    );
}
