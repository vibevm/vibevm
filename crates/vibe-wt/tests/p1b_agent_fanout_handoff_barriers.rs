//! Continuous lock and proof-record witnesses across cleanup outcomes.
#![cfg(unix)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
use vibe_wt::{RepoContext, SwitchOptions, WtEnv, family::*, lease::*, ops_inspect::*, run_switch};
fn git(path: &Path, args: &[&str]) {
    let o = Command::new("git")
        .current_dir(path)
        .args(args)
        .output()
        .unwrap();
    assert!(o.status.success(), "{o:?}");
}
struct F {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    child: PathBuf,
    sibling: PathBuf,
    repo: RepoContext,
    id: String,
}
impl F {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap().join("repo");
        fs::create_dir(&root).unwrap();
        for a in [
            vec!["init", "-qb", "main"],
            vec!["config", "user.name", "T"],
            vec!["config", "user.email", "t@example.invalid"],
        ] {
            git(&root, &a);
        }
        fs::write(root.join(".gitignore"), ".env.vwt\nhook-artifact.ignored\n").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "base"]);
        let add = |name: &str| {
            run_switch(
                &root,
                &WtEnv::empty(),
                &SwitchOptions {
                    target: name.into(),
                    child: true,
                    create: true,
                    no_cd: true,
                    ..Default::default()
                },
            )
            .unwrap()
        };
        let child = add("child");
        let sibling = add("sibling").target_path;
        let repo = RepoContext::discover(&root).unwrap();
        Self {
            _tmp: tmp,
            root,
            child: child.target_path,
            sibling,
            repo,
            id: child.family_id.unwrap(),
        }
    }
    fn start(&self, run: &str, path: &Path, lease: &ActiveAgentLease) {
        record_agent_fanout_start(
            &self.repo.git_common_dir,
            AgentFanoutRecord {
                run_id: run.into(),
                agent: "probe".into(),
                parent_worktree_path: self.root.clone(),
                child_worktree_path: path.into(),
                child_branch: "child".into(),
                child_place_id: Some(self.id.clone()),
                owned_by_run: true,
                launcher_pid: std::process::id(),
                lease_proof_sha256: hash_lease_owner_proof(lease.owner_proof()),
                state: AgentFanoutState::Running,
                started_at_ms: 1,
                finished_at_ms: None,
                detail: None,
            },
        )
        .unwrap();
    }
    fn summary(&self) -> AgentFanoutSummary {
        read_parent_fanout_summary_readonly(&self.repo.git_common_dir, &self.root)
            .unwrap()
            .unwrap()
    }
    fn hook(&self, phase: &str, command: &str) {
        fs::write(
            self.child.join(".vwt.local.toml"),
            format!(
                "[hooks]\n{phase}=[{}]\n",
                serde_json::to_string(command).unwrap()
            ),
        )
        .unwrap();
    }
    fn baseline(&self) -> AgentLaunchBaseline {
        capture_agent_launch_baseline(
            &self.repo,
            &WtEnv::empty(),
            "r1",
            true,
            &self.child,
            "child",
        )
        .unwrap()
    }
    fn finish(&self, state: AgentFanoutState, detail: Option<String>) {
        finish_agent_fanout_run(&self.repo.git_common_dir, &self.root, "r1", state, detail)
            .unwrap();
    }
    fn branch(&self) -> bool {
        self.repo
            .git(
                &self.root,
                &["show-ref", "--verify", "--quiet", "refs/heads/child"],
            )
            .unwrap()
            .success
    }
    fn payload(&self) -> bool {
        let trash = self.repo.git_common_dir.join("vwt/trash");
        fs::read_dir(trash).is_ok_and(|es| {
            es.filter_map(Result::ok)
                .any(|e| e.path().join(".gitignore").is_file())
        })
    }
}
fn wait(path: &Path) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !path.exists() {
        assert!(Instant::now() < deadline, "missing {}", path.display());
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn assert_running(f: &F) {
    let s = f.summary();
    assert!(s.running >= 1);
    assert_eq!(s.interrupted, 0);
    assert_eq!(
        s.runs.iter().find(|r| r.run_id == "r1").unwrap().state,
        AgentFanoutState::Running
    );
}
#[test]
fn p1b_handoff_retains_liveness_record_across_concurrent_status_sibling_writes_post_hook_retention_cleanup_error_and_relaunch()
 {
    let f = F::new();
    let ready = f.root.join(".git/ready");
    let release = f.root.join(".git/release");
    f.hook("pre_remove", &format!("touch '{}'; i=0; while [ ! -f '{}' ]; do i=$((i+1)); [ $i -lt 1000 ] || exit 1; sleep 0.01; done",ready.display(),release.display()));
    let b = f.baseline();
    let common = &f.repo.git_common_dir;
    let mut lease = acquire_agent_lease(common, &f.child, Some("child"), "probe").unwrap();
    let mut env = WtEnv::empty();
    env.lease_owners = Some(lease.owner_proof().into());
    f.start("r1", &f.child, &lease);
    let other = acquire_agent_lease(common, &f.sibling, Some("sibling"), "sibling").unwrap();
    let held = lease.try_handoff_to_mutation_guard(common).unwrap();
    assert_running(&f);
    f.start("s1", &f.sibling, &other);
    assert_running(&f);
    assert!(acquire_agent_lease(common, &f.child, None, "competitor").is_err());
    std::thread::scope(|scope| {
        let (sent, received) = std::sync::mpsc::channel();
        let f = &f;
        let env = &env;
        let competitor = scope.spawn(move || {
            let res = acquire_owner_serialized_lease_guard(
                common,
                &f.child,
                env,
                Duration::from_secs(10),
                "wait",
            )
            .map(drop);
            sent.send(res).unwrap();
        });
        let b = &b;
        let cleanup = scope.spawn(move || {
            let result =
                run_remove_unchanged_autoclean(&f.repo, env, &held, b, Some(&f.id), true, None)
                    .unwrap();
            (result, held)
        });
        wait(&ready);
        assert_running(&f);
        f.start("s2", &f.sibling, &other);
        assert_running(&f);
        assert!(received.try_recv().is_err());
        fs::write(&release, "").unwrap();
        let (result, held) = cleanup.join().unwrap();
        assert!(
            matches!(result, AutocleanRemoveOutcome::Removed(_)),
            "{result:?}"
        );
        assert_running(&f);
        f.start("s3", &f.sibling, &other);
        assert_running(&f);
        assert!(received.try_recv().is_err());
        f.finish(AgentFanoutState::UnchangedRemoved, None);
        assert_eq!(f.summary().unchanged_removed, 1);
        drop(held);
        let comp_res = received.recv_timeout(Duration::from_secs(5)).unwrap();
        competitor.join().unwrap();
        assert!(
            matches!(&comp_res, Err(vibe_wt::WtError::InvalidInput { reason, .. }) if reason.contains("worktree changed while acquiring lease"))
        );
        assert!(acquire_mutation_lease_guard(common, &f.child, "released").is_ok());
    });
    for mode in [
        "mutate", "preerr", "posterr", "partial", "reflock", "ledger",
    ] {
        outcome(mode);
    }
    let f = F::new();
    let common = &f.repo.git_common_dir;
    let r1 = acquire_agent_lease(common, &f.child, None, "r1").unwrap();
    f.start("r1", &f.child, &r1);
    drop(r1);
    let r2 = acquire_agent_lease(common, &f.child, None, "r2").unwrap();
    let s = f.summary();
    assert_eq!((s.running, s.interrupted), (0, 1));
    f.start("r2", &f.child, &r2);
    let s = f.summary();
    assert_eq!((s.running, s.interrupted), (1, 1));
}
fn outcome(mode: &str) {
    use AutocleanRemoveOutcome as O;
    let f = F::new();
    let common = &f.repo.git_common_dir;
    let reflock = common.join("refs/heads/child.lock");
    let familylock = common.join("vwt/family.lock");
    match mode {
        "mutate" => f.hook("pre_remove", "printf changed > hook-artifact.ignored"),
        "preerr" => f.hook("pre_remove", "exit 1"),
        "posterr" => f.hook("post_remove", "exit 1"),
        "partial" => f.hook(
            "post_remove",
            &format!(
                "rm -f '{}' && mkdir '{}'; exit 1",
                familylock.display(),
                familylock.display()
            ),
        ),
        "reflock" => f.hook("pre_remove", &format!("touch '{}'", reflock.display())),
        _ => {}
    }
    let b = f.baseline();
    let mut lease = acquire_agent_lease(common, &f.child, Some("child"), "probe").unwrap();
    f.start("r1", &f.child, &lease);
    let held = lease.try_handoff_to_mutation_guard(common).unwrap();
    let result = run_remove_unchanged_autoclean(
        &f.repo,
        &WtEnv::empty(),
        &held,
        &b,
        Some(&f.id),
        true,
        None,
    )
    .unwrap();
    assert_running(&f);
    let doc = FamilyStore::new(common).read().unwrap();
    match mode {
        "mutate" | "preerr" => {
            assert!(f.child.is_dir() && f.branch() && !f.payload());
            assert!(doc.places.contains_key(&f.id) && doc.pending.is_empty());
            if mode == "mutate" {
                assert!(matches!(result, O::RetainedChanged { .. }), "{result:?}");
            } else {
                assert!(
                    matches!(result, O::RetainedPreStageError { .. }),
                    "{result:?}"
                );
            }
            f.finish(AgentFanoutState::Changed, Some(format!("{result:?}")));
            let s = f.summary();
            assert_eq!((s.changed, s.unchanged_removed, s.interrupted), (1, 0, 0));
        }
        "posterr" => {
            assert!(!f.child.exists() && !f.branch() && f.payload());
            assert!(!doc.places.contains_key(&f.id) && doc.pending.is_empty());
            let O::RemovedWithPostError { detail } = result else {
                panic!("{result:?}")
            };
            f.finish(
                AgentFanoutState::UnchangedRemoved,
                Some(format!("removed with post-remove error: {detail}")),
            );
            let s = f.summary();
            assert_eq!((s.unchanged_removed, s.changed, s.interrupted), (1, 0, 0));
            assert!(s.runs[0].detail.as_ref().unwrap().contains("post-remove"));
        }
        "partial" | "reflock" => {
            assert!(!f.child.exists() && f.payload());
            if mode == "partial" {
                assert!(!f.branch());
                assert!(doc.pending.values().any(|p| p.node_id == f.id
                    && p.kind == PendingKind::Remove
                    && p.phase == PendingPhase::Reserved));
            } else {
                assert!(f.branch() && !doc.places.contains_key(&f.id) && doc.pending.is_empty());
                assert_eq!(doc.branches["refs/heads/child"].home, BranchHome::Shelved);
            }
            let O::PartialRemoval { detail } = result else {
                panic!("{result:?}")
            };
            f.finish(
                AgentFanoutState::Interrupted,
                Some(format!(
                    "{detail}; inspect with vwt doctor or vwt trash list"
                )),
            );
            let s = f.summary();
            assert_eq!((s.interrupted, s.changed, s.unchanged_removed), (1, 0, 0));
            if mode == "partial" {
                fs::remove_dir(familylock).unwrap();
            } else {
                fs::remove_file(reflock).unwrap();
            }
        }
        "ledger" => {
            assert!(matches!(result, O::Removed(_)), "{result:?}");
            use sha2::{Digest, Sha256};
            let hash = format!(
                "{:x}",
                Sha256::digest(f.root.as_os_str().as_encoded_bytes())
            );
            let lock = common
                .join("vwt/fanout")
                .join(format!("{}.lock", &hash[..16]));
            fs::remove_file(&lock).unwrap();
            fs::create_dir(&lock).unwrap();
            assert!(
                finish_agent_fanout_run(
                    common,
                    &f.root,
                    "r1",
                    AgentFanoutState::UnchangedRemoved,
                    None
                )
                .is_err()
            );
            drop(held);
            assert_eq!(f.summary().interrupted, 1);
            assert!(acquire_mutation_lease_guard(common, &f.child, "released").is_ok());
            return;
        }
        _ => unreachable!(),
    }
    drop(held);
}
