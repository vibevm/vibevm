#![deny(unsafe_code)]
use std::{fs, path::Path};
use vibe_wt::{
    RepoContext, WtEnv,
    git::run_git,
    ops_archive::{self, Host, Record, git_host::GitHost},
    ops_sleep::lifecycle::Workspace,
    recipe::{
        self,
        import::WritePlan,
        lifecycle::{Phase, run},
    },
    sparse,
    standby::*,
};
fn git(dir: &Path, args: &[&str]) -> String {
    let out = run_git(dir, args, &[], None).unwrap();
    assert!(
        out.success,
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout_trimmed()
}
fn fixture() -> (tempfile::TempDir, RepoContext) {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("project");
    fs::create_dir(&root).unwrap();
    git(&root, &["init", "-b", "main"]);
    for dir in ["a", "b"] {
        fs::create_dir(root.join(dir)).unwrap();
        fs::write(root.join(dir).join("file"), dir).unwrap();
    }
    git(&root, &["add", "."]);
    git(
        &root,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "commit",
            "-m",
            "base",
        ],
    );
    (d, RepoContext::discover(&root).unwrap())
}
#[test]
fn sparse_git_cone_and_archive_restore() {
    let (d, repo) = fixture();
    let root = &repo.repo_root;
    let path = d.path().canonicalize().unwrap().join("feature");
    sparse::create_git(&repo, &path, "feature", Some("main"), &["a".into()]).unwrap();
    assert!(sparse::detected(&path));
    assert!(path.join("a/file").exists());
    assert!(!path.join("b/file").exists());
    let key = Workspace {
        host: "local".into(),
        id: "w".into(),
    };
    let r = Record {
        workspace: key.clone(),
        path: path.clone(),
        head: git(root, &["rev-parse", "main"]),
        branch: "feature".into(),
        archived_ms: 1,
    };
    let mut host = GitHost::bind(&repo, key.clone(), &path).unwrap();
    let calls = std::cell::Cell::new(0);
    let hook = |_: &Record, setup| {
        if setup {
            calls.set(calls.get() + 1)
        }
        Ok(())
    };
    host.hook = &hook;
    git(root, &["worktree", "lock", path.to_str().unwrap()]);
    assert!(ops_archive::archive(&host, &r).is_err());
    assert!(host.record(&key).unwrap().is_none());
    git(root, &["worktree", "unlock", path.to_str().unwrap()]);
    ops_archive::archive(&host, &r).unwrap();
    assert!(!path.exists());
    assert_eq!(git(root, &["rev-parse", "feature"]), r.head);
    fs::create_dir(&path).unwrap();
    assert_eq!(
        ops_archive::restore(&host, &key, 3, true),
        Err(ops_archive::Error::Replacement)
    );
    fs::remove_dir(&path).unwrap();
    ops_archive::restore(&host, &key, 4, true).unwrap();
    assert_eq!(calls.get(), 1);
    assert!(host.record(&key).unwrap().is_none());
    assert!(path.join("a/file").exists());
}
#[test]
fn export_preserves_comments_and_generation_refuses_replay() {
    let (d, repo) = fixture();
    let root = &repo.repo_root;
    let mut env = WtEnv::empty();
    env.xdg_config_home = Some(d.path().join("config"));
    let path = root.join(recipe::WORKSPACE);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let raw =
        "# workspace\nworkspace_version = 1\n[lifecycle] # keep\nsetup  = ['first'] # exact\n";
    fs::write(&path, raw).unwrap();
    let mut w: recipe::Workspace = toml::from_str(raw).unwrap();
    w.lifecycle.init = vec!["second".into()];
    w.lifecycle.refresh = vec!["third".into()];
    w.lifecycle.archive = vec!["fourth".into()];
    let local = WritePlan::user_local(root, &env, w.clone()).unwrap();
    let hash = local.plan_hash();
    local.apply(&hash).unwrap();
    let save = WritePlan::repository(root, w.clone()).unwrap();
    let hash = save.plan_hash();
    save.save_to_repository(&env, &hash).unwrap();
    assert!(
        fs::read_to_string(path)
            .unwrap()
            .contains("setup  = ['first'] # exact")
    );
    assert_eq!(git(root, &["diff", "--cached", "--name-only"]), "");
    assert!(run(root, &env, "1", Phase::Archive, |_, _| panic!()).is_err());
    let mut store = vibe_wt::config::ApprovalsStore::default();
    for s in w.scripts() {
        store
            .approve(repo.git_common_dir.to_str().unwrap(), s)
            .unwrap();
    }
    store.save(&env.approvals_path().unwrap()).unwrap();
    let mut steps = vec![];
    assert!(
        run(root, &env, "1", Phase::Archive, |_, s| {
            steps.push(s.to_owned());
            if s == "second" {
                Err(vibe_wt::WtError::InvalidInput {
                    field: "test".into(),
                    reason: "stop".into(),
                })
            } else {
                Ok(())
            }
        })
        .is_err()
    );
    assert_eq!(steps, ["first", "second"]);
    assert!(run(root, &env, "1", Phase::Archive, |_, _| panic!()).is_err());
    steps.clear();
    for phase in [
        Phase::Setup,
        Phase::Init,
        Phase::Refresh,
        Phase::Archive,
        Phase::Archive,
    ] {
        run(root, &env, "2", phase, |_, s| {
            steps.push(s.to_owned());
            Ok(())
        })
        .unwrap()
    }
    assert_eq!(steps, ["first", "second", "third", "fourth"]);
}
#[test]
fn approved_directory_is_split() {
    let (d, repo) = fixture();
    let root = &repo.repo_root;
    let target = d.path().join("target");
    git(
        root,
        &["worktree", "add", "--detach", target.to_str().unwrap()],
    );
    fs::write(root.join(".gitignore"), "cache/\n").unwrap();
    fs::write(root.join(".worktreeinclude"), "cache/\n").unwrap();
    fs::create_dir(root.join("cache")).unwrap();
    for name in ["yes", "no", ".vwt.toml"] {
        fs::write(root.join("cache").join(name), name).unwrap()
    }
    let mut cfg = vibe_wt::config::ResolvedConfig::defaults_for(false);
    cfg.approved_files = Some(["cache/yes".into(), "cache/.vwt.toml".into()].into());
    let report = vibe_wt::hydrate::hydrate_worktree(
        &repo,
        root,
        &target,
        &cfg,
        &[],
        &vibe_reflink::CapabilityCache::new(),
    )
    .unwrap();
    assert_eq!(report.entries.len(), 1);
    assert!(target.join("cache/yes").is_file());
    assert!(!target.join("cache/no").exists());
    assert!(!target.join("cache/.vwt.toml").exists());
}
#[test]
fn companion_failure_restores_removed_worktree_and_rechecks_submodule_store() {
    use recipe::task::{Member, materialize};
    let (d, first) = fixture();
    let (_other, second) = fixture();
    let members = [&first, &second].map(|r| Member {
        source: r.repo_root.clone(),
        relative: "source".into(),
        base: None,
        folder: false,
    });
    let root = d.path().canonicalize().unwrap().join("task");
    let mut task = materialize(&root, "topic", &members).unwrap();
    let first_path = task.members[0].path.clone();
    let path = first_path.to_str().unwrap();
    git(&first.repo_root, &["worktree", "lock", path]);
    assert!(task.teardown_companions().is_err());
    assert!(task.members.iter().all(|m| m.path.join("a/file").is_file()));
    git(&first.repo_root, &["worktree", "unlock", path]);
    let admin = git(&first_path, &["rev-parse", "--absolute-git-dir"]);
    let modules = Path::new(&admin).join("modules");
    fs::create_dir(&modules).unwrap();
    assert!(task.teardown_companions().is_err());
    fs::remove_dir(&modules).unwrap();
    task.teardown_companions().unwrap();
    assert!(task.members.iter().all(|m| !m.path.exists()));
}
#[test]
fn standby_retarget_evict_and_orphan() {
    let (d, repo) = fixture();
    let root = d.path().canonicalize().unwrap();
    let src = &repo.repo_root;
    let pool = Pool::default();
    fs::create_dir(root.join(".vwt-preparations")).unwrap();
    let mut owner = Owner {
        machine: "local".into(),
        session: "session".into(),
        pid: 99999999,
        uuid: "12345678-0000-4000-8000-0123456789ab".into(),
        identity: "pending".into(),
    };
    let path = owner.checkout(&root).unwrap();
    let p = path.to_str().unwrap();
    let oid = git(src, &["rev-parse", "HEAD"]);
    git(src, &["branch", "other"]);
    for turn in 0..3 {
        pool.reserve("repo".into(), path.clone(), "main".into(), 0, true, false)
            .unwrap();
        git(
            src,
            &[
                "worktree",
                "add",
                "--detach",
                "--lock",
                "--reason",
                &owner.reason(),
                p,
                "main",
            ],
        );
        owner.identity = identity(&path).unwrap();
        pool.ready("repo", &path, oid.clone(), 100).unwrap();
        let admin = git(&path, &["rev-parse", "--absolute-git-dir"]);
        owner.publish(&root, Path::new(&admin)).unwrap();
        let prepared = Prepared {
            repo: &repo,
            root: &root,
            owner: &owner,
        };
        if turn == 0 {
            let (_, reset) = prepared.claim(&pool, "repo", "other", 101).unwrap();
            assert_eq!(reset, Reset::Retargeted);
            assert_eq!(git(&path, &["branch", "--show-current"]), "other");
            git(src, &["worktree", "remove", p]);
        } else if turn == 1 {
            prepared.evict(&pool, "repo").unwrap();
        } else {
            fs::remove_dir_all(admin).unwrap();
            assert!(
                !owner
                    .reclaim(&root, "local", |_| false, |_| Ok(false))
                    .unwrap()
            );
            assert!(
                owner
                    .reclaim(
                        &root,
                        "local",
                        |pid| pid == 99999999,
                        |q| Ok(repo
                            .list_worktrees()
                            .unwrap()
                            .iter()
                            .any(|w| w.path.starts_with(q)))
                    )
                    .unwrap()
            );
            assert!(!path.exists())
        }
    }
}
