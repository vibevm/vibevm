use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
use vibe_wt::{error::WtError, git::RepoContext, lease::acquire_agent_lease, ops_promote::promote};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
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
fn commit(dir: &Path, file: &str, text: &str) {
    fs::write(dir.join(file), text).unwrap();
    git(dir, &["add", file]);
    git(dir, &["commit", "-m", file]);
}
fn init(base: &Path) -> PathBuf {
    let root = base.canonicalize().unwrap().join("root");
    fs::create_dir(&root).unwrap();
    git(&root, &["init", "-b", "main"]);
    git(&root, &["config", "user.name", "Tester"]);
    git(&root, &["config", "user.email", "tester@example.invalid"]);
    commit(&root, ".gitignore", "node_modules\n");
    root
}
fn linked(root: &Path, branch: &str) -> PathBuf {
    let path = root.with_file_name(format!("wt_{branch}"));
    git(
        root,
        &["worktree", "add", "-b", branch, path.to_str().unwrap()],
    );
    path
}
use std::collections::{BTreeMap, BTreeSet};
use vibe_wt::{
    env::WtEnv,
    ops_relocate::{Ownership, relocate},
    ops_remove::{PruneOptions, PruneReport, run_prune},
    ops_switch::{SwitchOptions, run_switch},
};

#[derive(Default, Debug, PartialEq)]
struct Snapshot {
    dirs: BTreeSet<PathBuf>,
    files: BTreeMap<PathBuf, Vec<u8>>,
}
fn snapshot(root: &Path) -> Snapshot {
    let mut snap = Snapshot::default();
    let mut todo = vec![root.to_owned()];
    while let Some(dir) = todo.pop() {
        snap.dirs.insert(dir.strip_prefix(root).unwrap().to_owned());
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                todo.push(path);
            } else {
                snap.files.insert(
                    path.strip_prefix(root).unwrap().to_owned(),
                    fs::read(path).unwrap(),
                );
            }
        }
    }
    snap
}
fn completed<T>(result: Result<T, WtError>) -> bool {
    match result {
        Ok(_) => true,
        Err(WtError::SafetyGate { gate, reason, .. })
            if gate == "worktree-preflight"
                && (reason.contains("coverage: Partial")
                    || reason.contains("coverage: Unavailable")) =>
        {
            false
        }
        Err(e) => panic!("unexpected refusal: {e:?}"),
    }
}
fn crash(common: &Path, path: &Path) -> PathBuf {
    let lease = acquire_agent_lease(common, path, None, "agent").unwrap();
    let record = fs::read_dir(common.join("vwt/leases"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|x| x == "json"))
        .unwrap();
    let bytes = fs::read(&record).unwrap();
    drop(lease);
    fs::write(&record, bytes).unwrap();
    record
}
#[test]
fn promote_and_relocate_refuse_live_leased_worktrees_in_dry_run_and_apply_and_allow_dead_leases() {
    let t = tempfile::tempdir().unwrap();
    let root = init(t.path());
    let wt_topic = linked(&root, "topic");
    commit(&wt_topic, "topic.txt", "topic\n");
    let repo = RepoContext::discover(&root).unwrap();
    let common = &repo.git_common_dir;
    let vwt = common.join("vwt");
    let before = snapshot(&vwt);
    let dest = root.with_file_name("dest");
    let exchange = |dry| promote(&repo, &repo.repo_root, &wt_topic, dry, Duration::ZERO);
    let move_tree = |dry| {
        relocate(
            &repo,
            &wt_topic,
            &dest,
            Ownership::AttestedRelease,
            dry,
            false,
            Duration::ZERO,
            None,
        )
    };
    completed(exchange(true));
    assert_eq!(before, snapshot(&vwt));
    completed(move_tree(true));
    assert_eq!(before, snapshot(&vwt));
    assert!(!dest.exists());
    let lease = acquire_agent_lease(
        &repo.git_common_dir,
        &wt_topic,
        Some("topic"),
        "claude-agent",
    )
    .unwrap();
    let res = promote(&repo, &repo.repo_root, &wt_topic, false, Duration::ZERO);
    assert!(
        matches!(res,Err(WtError::WorktreeLeased {ref agent,..}) if agent=="claude-agent"),
        "expected WorktreeLeased for claude-agent, got {res:?}"
    );
    assert!(matches!(
        exchange(true),
        Err(WtError::WorktreeLeased { .. })
    ));
    for dry in [true, false] {
        assert!(matches!(
            move_tree(dry),
            Err(WtError::WorktreeLeased { .. })
        ));
        assert!(!dest.exists());
    }
    drop(lease);
    let branch = |path: &Path| git(path, &["branch", "--show-current"]);
    assert_eq!(branch(&root), "main");
    assert_eq!(branch(&wt_topic), "topic");
    let primary = acquire_agent_lease(common, &root, Some("main"), "agent").unwrap();
    for dry in [true, false] {
        assert!(matches!(exchange(dry), Err(WtError::WorktreeLeased { .. })));
        assert_eq!(branch(&root), "main");
        assert_eq!(branch(&wt_topic), "topic");
    }
    drop(primary);
    let record = crash(common, &wt_topic);
    completed(exchange(true));
    assert!(record.exists());
    if completed(exchange(false)) {
        assert_eq!(branch(&root), "topic");
        assert_eq!(branch(&wt_topic), "main");
    }
    assert!(!record.exists());
    let record = crash(common, &wt_topic);
    completed(move_tree(true));
    assert!(record.exists());
    if completed(move_tree(false)) {
        assert!(!wt_topic.exists() && dest.is_dir());
    }
    assert!(!record.exists());
}

fn prune(root: &Path, dry_run: bool) -> PruneReport {
    run_prune(
        root,
        &WtEnv::empty(),
        &PruneOptions {
            dry_run,
            min_age_secs: 0,
            foreground: !dry_run,
            ..Default::default()
        },
    )
    .unwrap()
}
fn reason<'a>(report: &'a PruneReport, path: &Path) -> &'a str {
    &report
        .skipped
        .iter()
        .find(|skip| skip.worktree_path == path)
        .unwrap_or_else(|| panic!("missing {} in {report:?}", path.display()))
        .reason
}
#[test]
fn prune_skips_leased_and_symlink_borrowed_worktrees_and_honors_living_family_parent_target() {
    let t = tempfile::tempdir().unwrap();
    let root = init(t.path());
    let donor = linked(&root, "donor");
    fs::create_dir_all(donor.join("node_modules/pkg")).unwrap();
    let borrower = linked(&root, "borrower");
    commit(&borrower, "borrower.txt", "wip\n");
    #[cfg(unix)]
    std::os::unix::fs::symlink("../wt_donor/node_modules", borrower.join("node_modules")).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir("../wt_donor/node_modules", borrower.join("node_modules"))
        .unwrap();
    for path in [&donor, &borrower] {
        assert!(git(path, &["status", "--porcelain"]).is_empty());
    }
    let leased = linked(&root, "leased");
    let free = linked(&root, "free");
    let repo = RepoContext::discover(&root).unwrap();
    let _lease =
        acquire_agent_lease(&repo.git_common_dir, &leased, Some("leased"), "agent").unwrap();
    for dry in [true, false] {
        let report = prune(&root, dry);
        assert_eq!(report.candidates.len(), 1, "{report:?}");
        assert_eq!(report.candidates[0].worktree_path, free);
        assert_eq!(free.exists(), dry);
        assert!(reason(&report, &leased).contains("leased by agent"));
        let why = reason(&report, &donor);
        assert!(
            why.contains("borrowed via symlink") && why.contains("node_modules"),
            "{why}"
        );
        assert_eq!(
            reason(&report, &borrower),
            "not integrated into default branch"
        );
        assert!(leased.exists() && donor.exists() && borrower.exists());
        assert!(borrower.join("node_modules/pkg").is_dir());
    }
    let family = tempfile::tempdir().unwrap();
    let main = init(family.path());
    let switch = |cwd: &Path, target: &str, child| {
        run_switch(
            cwd,
            &WtEnv::empty(),
            &SwitchOptions {
                target: target.into(),
                child,
                create: true,
                no_cd: true,
                ..Default::default()
            },
        )
        .unwrap()
        .target_path
    };
    let parent = switch(&main, "parent-feat", false);
    commit(&parent, "parent.txt", "parent v1\n");
    let child = switch(&parent, "child-feat", true);
    commit(&child, "child.txt", "child v1\n");
    git(&parent, &["merge", "--ff-only", "child-feat"]);
    let first = prune(&main, false);
    let [cand] = first.candidates.as_slice() else {
        panic!("{first:?}")
    };
    assert_eq!(cand.branch, "child-feat");
    assert_eq!(cand.worktree_path, child);
    assert!(!child.exists());
    assert_eq!(reason(&first, &parent), "has living children");
    assert!(parent.exists());
    let second = prune(&main, false);
    assert!(second.candidates.is_empty());
    assert_eq!(
        reason(&second, &parent),
        "not integrated into default branch"
    );
    assert!(parent.exists());
}

#[cfg(unix)]
#[test]
fn prune_catches_late_pre_remove_borrower_from_remove_exec_into_skipped() {
    let t = tempfile::tempdir().unwrap();
    let root = init(t.path());
    let late_borrower = root.with_file_name("wt_late_borrower");
    let hook = format!(
        "ln -s ../wt_donor/node_modules '{}'",
        late_borrower.join("node_modules").display()
    );
    let mut cfg = vibe_wt::config::WtConfigLayer::default();
    cfg.hooks.pre_remove.push(hook);
    commit(&root, ".vwt.toml", &toml::to_string(&cfg).unwrap());
    let donor = linked(&root, "donor");
    fs::create_dir_all(donor.join("node_modules/pkg")).unwrap();
    let borrower = linked(&root, "late_borrower");
    assert_eq!(borrower, late_borrower);
    commit(&borrower, "wip.txt", "unmerged\n");
    let report = run_prune(
        &root,
        &WtEnv::empty(),
        &PruneOptions {
            min_age_secs: 0,
            foreground: true,
            yes: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(report.candidates.is_empty(), "{report:?}");
    assert!(donor.exists() && borrower.join("node_modules/pkg").is_dir());
    let why = reason(&report, &donor);
    assert!(
        why.contains("borrowed via symlink") && why.contains("late_borrower"),
        "{why}"
    );
}
