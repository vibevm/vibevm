specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use vibe_wt::ops_merge::{
    MergeBatchItem, MergeBatchReport, MergeTargetChoice, resolve_merge_target_choice,
    run_merge_batch, run_merge_branch,
};

#[test]
fn p4a_coordinated_merge_exports_exist() {
    let _ = (
        std::any::type_name::<MergeTargetChoice>(),
        std::any::type_name::<MergeBatchItem>(),
        std::any::type_name::<MergeBatchReport>(),
        resolve_merge_target_choice as usize,
        run_merge_branch as usize,
        run_merge_batch as usize,
    );
}

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::family::{self, FamilyStore};
use vibe_wt::ops_merge::{MergeBranchOptions, MergeOptions, run_merge};
use vibe_wt::{InPlaceSwitchOptions, RepoContext, UndoOptions, WtEnv};

fn git(path: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .current_dir(path)
        .args(args)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap().trim().into()
}
struct Fixture {
    _dir: tempfile::TempDir,
    main: PathBuf,
    source: PathBuf,
    repo: RepoContext,
}
impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("main");
        let source = dir.path().join("topic");
        fs::create_dir(&main).unwrap();
        git(&main, &["init", "-q", "-b", "main"]);
        git(&main, &["config", "user.name", "Tester"]);
        git(&main, &["config", "user.email", "tester@example.org"]);
        fs::write(main.join("base"), "base").unwrap();
        git(&main, &["add", "base"]);
        git(&main, &["commit", "-qm", "base"]);
        git(
            &main,
            &["worktree", "add", "-b", "topic", source.to_str().unwrap()],
        );
        let repo = RepoContext::discover(&main).unwrap();
        family::ensure_initialized(&repo.git_common_dir).unwrap();
        family::reconcile(&FamilyStore::new(&repo.git_common_dir)).unwrap();
        Self {
            _dir: dir,
            main,
            source,
            repo,
        }
    }
    fn commit(&self, path: &Path, file: &str) -> String {
        fs::write(path.join(file), file).unwrap();
        git(path, &["add", file]);
        git(path, &["commit", "-qm", file]);
        git(path, &["rev-parse", "HEAD"])
    }
    fn switch(&self, branch: &str) {
        vibe_wt::run_switch_in_place(
            &self.source,
            &WtEnv::empty(),
            &InPlaceSwitchOptions {
                target: branch.into(),
                in_place: None,
                create: false,
                base: None,
                execute: vec![],
                no_cd: true,
                yes: false,
                is_tty: false,
            },
        )
        .unwrap();
    }
    fn undo(&self, id: Option<String>) {
        vibe_wt::run_undo(
            &self.main,
            &WtEnv::empty(),
            &UndoOptions {
                op_id: id,
                ..Default::default()
            },
        )
        .unwrap();
    }
    fn merge(&self, keep: bool) -> vibe_wt::ops_merge::MergeReport {
        run_merge(
            &self.source,
            &WtEnv::empty(),
            &MergeOptions {
                keep,
                target: Some("main".into()),
                ..Default::default()
            },
        )
        .unwrap()
    }
}

#[test]
fn p4a_merge_b2_target_divergence_refuses_with_two_commands_and_accepts_explicit_target() {
    let f = Fixture::new();
    git(&f.main, &["branch", "other"]);
    vibe_wt::run_branch_set_target(&f.main, &WtEnv::empty(), "topic", "other", false, false)
        .unwrap();
    f.commit(&f.source, "topic-file");
    let e = run_merge(&f.source, &WtEnv::empty(), &MergeOptions::default())
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("vwt merge --target main") && e.contains("vwt merge --target other"),
        "{e}"
    );
    let r = f.merge(true);
    assert_eq!(r.target_branch, "main");
}

#[test]
fn p4a_merge_place_fate_deletes_other_integrated_branches_or_retains_place_and_switches_to_unmerged()
 {
    for unmerged in [false, true] {
        let f = Fixture::new();
        git(&f.source, &["branch", "other"]);
        f.switch("other");
        if unmerged {
            f.commit(&f.source, "other-file");
        }
        f.switch("topic");
        f.commit(&f.source, "topic-file");
        let old = git(&f.main, &["rev-parse", "main"]);
        let r = f.merge(false);
        if unmerged {
            assert!(!r.worktree_removed);
            assert_eq!(r.switched_to_branch.as_deref(), Some("other"));
            assert_eq!(git(&f.source, &["branch", "--show-current"]), "other");
        } else {
            assert_eq!(r.also_deleted_branches, ["other"]);
            assert!(r.worktree_removed);
        }
        f.undo(r.undo_id);
        assert_eq!(git(&f.main, &["rev-parse", "main"]), old);
        assert_eq!(git(&f.source, &["branch", "--show-current"]), "topic");
        git(&f.main, &["rev-parse", "--verify", "other"]);
    }
}

#[test]
fn p4a_merge_deferred_branch_moves_refs_without_touching_foreign_files_and_refuses_dirty_shelf() {
    let f = Fixture::new();
    git(&f.source, &["branch", "other"]);
    let tip = f.commit(&f.source, "topic-file");
    f.switch("other");
    fs::write(f.source.join("foreign.txt"), "do not touch").unwrap();
    let r = run_merge_branch(
        &f.main,
        &WtEnv::empty(),
        &MergeBranchOptions {
            source_branch: "topic".into(),
            target: Some("main".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(git(&f.main, &["rev-parse", "main"]), tip);
    assert_eq!(
        fs::read_to_string(f.source.join("foreign.txt")).unwrap(),
        "do not touch"
    );
    f.undo(r.undo_id);
    assert_eq!(git(&f.main, &["rev-parse", "topic"]), tip);
    assert_eq!(
        fs::read_to_string(f.source.join("foreign.txt")).unwrap(),
        "do not touch"
    );
    f.switch("topic");
    fs::write(f.source.join("shelved.txt"), "private").unwrap();
    f.switch("other");
    let e = run_merge_branch(
        &f.main,
        &WtEnv::empty(),
        &MergeBranchOptions {
            source_branch: "topic".into(),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(e.to_string().contains("shelved uncommitted changes"));
}

#[test]
fn p4a_merge_carry_outside_git_undo_reverses_and_refuses_post_merge_target_edit() {
    for (overwrite, squash) in [(false, false), (true, false), (false, true)] {
        let f = Fixture::new();
        f.commit(&f.source, "topic-file");
        fs::write(f.source.join("notes.txt"), "notes").unwrap();
        if overwrite {
            fs::write(f.main.join("notes.txt"), "original").unwrap();
        }
        let r = run_merge(
            &f.source,
            &WtEnv::empty(),
            &MergeOptions {
                target: Some("main".into()),
                carry_paths: vec!["notes.txt".into()],
                squash,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(r.carried_outside_git, ["notes.txt"]);
        assert!(git(&f.main, &["ls-tree", "main", "notes.txt"]).is_empty());
        assert_eq!(
            fs::read_to_string(f.main.join("notes.txt")).unwrap(),
            "notes"
        );
        fs::write(f.main.join("notes.txt"), "independent edit").unwrap();
        for dry_run in [true, false] {
            let e = vibe_wt::run_undo(
                &f.main,
                &WtEnv::empty(),
                &UndoOptions {
                    op_id: r.undo_id.clone(),
                    dry_run,
                    list: false,
                },
            )
            .unwrap_err();
            assert!(e.to_string().contains("carried target file changed"));
        }
        fs::write(f.main.join("notes.txt"), "notes").unwrap();
        f.undo(r.undo_id);
        if overwrite {
            assert_eq!(
                fs::read_to_string(f.main.join("notes.txt")).unwrap(),
                "original"
            );
        } else {
            assert!(!f.main.join("notes.txt").exists());
        }
        assert_eq!(
            fs::read_to_string(f.source.join("notes.txt")).unwrap(),
            "notes"
        );
    }
}

#[test]
fn p4a_deferred_target_is_not_deleted_and_rebased_noop_restores_source_tip() {
    for advance in [false, true] {
        let f = Fixture::new();
        git(&f.source, &["branch", "destination"]);
        f.switch("destination");
        f.switch("topic");
        if advance {
            f.commit(&f.source, "topic-file");
        }
        run_merge(
            &f.source,
            &WtEnv::empty(),
            &MergeOptions {
                target: Some("destination".into()),
                keep: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            git(&f.main, &["rev-parse", "destination"]),
            git(&f.source, &["rev-parse", "HEAD"])
        );
    }
    let f = Fixture::new();
    let old = git(&f.source, &["rev-parse", "HEAD"]);
    f.commit(&f.main, "target-file");
    let r = run_merge(
        &f.source,
        &WtEnv::empty(),
        &MergeOptions {
            target: Some("main".into()),
            keep: true,
            rebase: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(r.no_changes);
    f.undo(r.undo_id);
    assert_eq!(git(&f.source, &["rev-parse", "HEAD"]), old);
}

#[test]
fn p4a_merge_batch_sequential_continues_past_conflict_with_shared_group_id_and_remote_notice() {
    let f = Fixture::new();
    git(&f.main, &["branch", "bad"]);
    let bad = f._dir.path().join("bad");
    git(&f.main, &["worktree", "add", bad.to_str().unwrap(), "bad"]);
    f.commit(&bad, "bad-file");
    git(&f.main, &["worktree", "remove", bad.to_str().unwrap()]);
    f.commit(&f.source, "topic-file");
    family::reconcile(&FamilyStore::new(&f.repo.git_common_dir)).unwrap();
    let tip = git(&f.source, &["rev-parse", "HEAD"]);
    git(&f.main, &["update-ref", "refs/remotes/origin/topic", &tip]);
    family::record_cached_pr_observation(
        &FamilyStore::new(&f.repo.git_common_dir),
        "topic",
        family::PullRequestObservation {
            number: 42,
            state: "open".into(),
            head_oid: tip,
            base_ref: "refs/heads/main".into(),
            observed_at_ms: 0,
            last_error: None,
        },
    )
    .unwrap();
    let item = |branch: Option<&str>| MergeBatchItem {
        worktree_path: branch.is_none().then(|| f.source.clone()),
        branch: branch.map(str::to_owned),
        target: Some("main".into()),
        rebase: false,
        squash: false,
        keep: true,
        carry_paths: vec![],
    };
    let report = run_merge_batch(
        &f.main,
        &WtEnv::empty(),
        &[item(None), item(Some("bad")), item(None)],
    )
    .unwrap();
    assert!(report.results[0].outcome.is_ok());
    assert!(report.results[1].outcome.is_err());
    assert!(report.results[2].outcome.as_ref().unwrap().no_changes);
    for r in report
        .results
        .iter()
        .filter_map(|r| r.outcome.as_ref().ok())
    {
        assert_eq!(r.group_id.as_ref(), Some(&report.group_id));
        assert!(
            r.remote_notice
                .as_ref()
                .unwrap()
                .contains("cached remote observation")
        );
    }
    let journal = vibe_wt::ops_journal::list_entries(&f.repo.git_common_dir).unwrap();
    assert!(
        journal
            .iter()
            .any(|e| e.group_id.as_ref() == Some(&report.group_id))
    );
}

#[test]
fn p4a_merge_into_orchestrator_self_leased_parent_succeeds() {
    let f = Fixture::new();
    f.commit(&f.source, "topic-file");
    let _lease = vibe_wt::lease::acquire_agent_session_lease(
        &f.repo.git_common_dir,
        &f.main,
        Some("main"),
        "orchestrator",
    )
    .unwrap();
    assert_eq!(
        f.merge(true).target_worktree_synced.as_deref(),
        Some(f.main.as_path())
    );
}

fn cli(path: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_vwt"))
        .current_dir(path)
        .args(args)
        .output()
        .unwrap()
}
#[test]
fn p4a_merge_cli_dry_run_branch_carry_and_invalid_flag_combinations() {
    let f = Fixture::new();
    git(&f.main, &["branch", "deferred"]);
    let out = cli(
        &f.main,
        &["--json", "merge", "--dry-run", "--branch", "deferred"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["source_branch"], "deferred");
    f.commit(&f.source, "topic-file");
    fs::write(f.source.join("notes.txt"), "notes").unwrap();
    let args = ["merge", "--dry-run", "--carry", "notes.txt"];
    let out = cli(&f.source, &args);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("Carry outside Git: notes.txt"));
    let out = cli(
        &f.source,
        &["--json", "merge", "--dry-run", "--carry", "notes.txt"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["carry_paths"][0], "notes.txt");
    assert!(!f.main.join("notes.txt").exists());
    fs::write(f.source.join("base"), "dirty").unwrap();
    assert!(!cli(&f.source, &args).status.success());
    git(&f.source, &["restore", "base"]);
    for args in [
        vec!["merge", "--dry-run", "--carry", "../escape"],
        vec!["merge", "--dry-run", "--branch", "deferred", "--squash"],
        vec![
            "merge",
            "--dry-run",
            "--branch",
            "deferred",
            "--carry",
            "notes.txt",
        ],
    ] {
        assert!(!cli(&f.source, &args).status.success());
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("notes.txt", f.source.join("link")).unwrap();
        assert!(
            !cli(&f.source, &["merge", "--dry-run", "--carry", "link"])
                .status
                .success()
        );
    }
}
