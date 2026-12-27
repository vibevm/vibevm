#![deny(unsafe_code)]
use std::path::{Path, PathBuf};
use std::{fs, process::Command};
use vibe_wt::{
    SwitchOptions, WtEnv, WtError,
    forge::*,
    git::RepoContext,
    lease::acquire_agent_lease,
    lifetime::{LifetimeEvalStatus::*, LifetimePolicy::*, *},
    ops_sleep::*,
    run_switch,
};
fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
fn put(root: &Path, name: &str, data: &str) {
    let p = root.join(name);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}
fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf, WtEnv) {
    let tmp = tempfile::tempdir().unwrap();
    let main = tmp.path().canonicalize().unwrap().join("main");
    let child = main.with_file_name("child");
    fs::create_dir(&main).unwrap();
    git(&main, &["init", "-qb", "main"]);
    git(&main, &["config", "user.name", "T"]);
    git(&main, &["config", "user.email", "t@e.st"]);
    put(&main, "tracked", "base");
    put(
        &main,
        ".gitignore",
        "target/\nnode_modules/\ncache_blob/\nshared_link\npersonal_ignored_link\n.env.local\ndonor_note.txt\n",
    );
    put(
        &main,
        ".worktreeinclude",
        ".env.local\ndonor_note.txt\ncache_blob/\nshared_link\n",
    );
    put(
        &main,
        ".vwt.toml",
        r#"[[hydrate]]
path = "cache_blob"
cache = true
[[hydrate]]
path = "shared_link"
mode = "symlink"
"#,
    );
    git(&main, &["add", "."]);
    git(&main, &["commit", "-qm", "base"]);
    git(&main, &["worktree", "add", "-qb", "child", "../child"]);
    let mut env = WtEnv::empty();
    env.offline = true;
    (tmp, main, child, env)
}
struct Mock(ReviewState);
impl ForgeProvider for Mock {
    fn parse(&self, _: &str) -> Option<u32> {
        panic!()
    }
    fn resolve(
        &self,
        _: u32,
        _: bool,
        _: Option<&dyn CliTransport>,
        _: Option<&dyn HttpTransport>,
    ) -> Result<Review, ForgeError> {
        panic!()
    }
    fn review_state(
        &self,
        n: u32,
        offline: bool,
        cli: Option<&dyn CliTransport>,
        _: Option<&dyn HttpTransport>,
    ) -> Result<ReviewState, ForgeError> {
        assert_eq!(n, 42);
        assert!(!offline && cli.is_none());
        Ok(self.0)
    }
}
#[test]
fn lifetime_policies_grammar_reused_path_reset_and_offline_vs_mock_forge_evaluation() {
    for raw in ["0s", "0", "", "pr-closed:42", "pr-closed:pr:42"] {
        assert!(LifetimePolicy::parse(raw).is_err());
    }
    for (raw, expected) in [
        ("merged", Merged),
        ("agent-exit", AgentExit),
        ("pr-closed", PrClosed { number: None }),
        ("manual", Manual),
        ("7d", DurationSecs(604800)),
    ] {
        assert_eq!(LifetimePolicy::parse(raw).unwrap(), expected);
    }
    let (_tmp, main, child, env) = fixture();
    let repo = RepoContext::discover(&main).unwrap();
    let common = &repo.git_common_dir;
    let wt = repo
        .list_worktrees()
        .unwrap()
        .into_iter()
        .find(|w| w.path == child)
        .unwrap();
    let state = common.join("vwt");
    if state.exists() {
        fs::remove_dir_all(&state).unwrap();
    }
    let eval = |t| evaluate_worktree_lifetime(&repo, &env, &wt, "main", t).unwrap();
    assert!(read_lifetimes_readonly(common).unwrap().is_empty());
    assert!(matches!(eval(0), Active { policy: Manual, .. }));
    assert!(!clear_sleep_record(common, &child).unwrap());
    assert!(!state.exists());
    vibe_wt::run_init(&child, &env, &Default::default()).unwrap();
    let read = |path: &Path| {
        get_worktree_lifetime_readonly(common, path)
            .unwrap()
            .unwrap()
    };
    let r = read(&child);
    assert_eq!(r.policy, Manual);
    let t = r.created_at_epoch_secs;
    let set = |policy| set_worktree_lifetime(common, &child, policy, t + 1).unwrap();
    set(DurationSecs(10));
    assert!(matches!(eval(t + 9), Active { .. }));
    assert!(matches!(eval(t + 10), Expired { .. }));
    set(Merged);
    assert!(matches!(eval(t), Expired { .. }));
    set(AgentExit);
    let lease = acquire_agent_lease(common, &child, Some("child"), "worker").unwrap();
    assert!(matches!(eval(t), Active { .. }));
    drop(lease);
    assert!(matches!(eval(t),Expired{reason,..} if reason=="agent exited without an exit choice"));
    mark_agent_exit_choice_recorded(common, &child).unwrap();
    assert!(matches!(eval(t), Active { .. }));
    set(PrClosed { number: None }.with_review_number(Some(42)));
    assert!(matches!(eval(t), UnknownOffline { .. }));
    let mut online = env.clone();
    online.offline = false;
    struct Injected;
    impl HttpTransport for Injected {
        fn get(
            &self,
            _: &url::Url,
            _: &str,
            _: Option<&vibe_wt::env::SecretToken>,
        ) -> Result<Reply, ForgeError> {
            panic!("mock provider does not use HTTP")
        }
    }
    let missing = evaluate_worktree_lifetime_with_forge(
        &repo,
        &online,
        &wt,
        "main",
        t,
        Some(&Mock(ReviewState::Open)),
        None,
        None,
    )
    .unwrap();
    assert!(
        matches!(missing, UnknownOffline{summary,..} if summary.contains("vibe-net transport unavailable"))
    );
    let probe = |p: Option<&dyn ForgeProvider>| {
        evaluate_worktree_lifetime_with_forge(
            &repo,
            &online,
            &wt,
            "main",
            t,
            p,
            None,
            Some(&Injected),
        )
        .unwrap()
    };
    assert!(
        matches!(probe(None),UnknownOffline{summary,..} if summary.contains("unbound or untrusted forge origin"))
    );
    assert!(matches!(
        probe(Some(&Mock(ReviewState::Open))),
        Active { .. }
    ));
    assert!(matches!(
        probe(Some(&Mock(ReviewState::ClosedOrMerged))),
        Expired { .. }
    ));
    assert!(remove_worktree_lifetime(common, &child).unwrap());
    assert!(!remove_worktree_lifetime(common, &child).unwrap());
    let create = || {
        run_switch(
            &main,
            &env,
            &SwitchOptions {
                target: "reuse".into(),
                create: true,
                no_cd: true,
                ..Default::default()
            },
        )
        .unwrap()
        .target_path
    };
    let p = create();
    assert_eq!(read(&p).policy, Merged);
    remove_worktree_lifetime(common, &p).unwrap();
    set_worktree_lifetime(common, &p, Manual, 1).unwrap();
    seed(&main, &p, &[]);
    git(
        &main,
        &["worktree", "remove", "--force", p.to_str().unwrap()],
    );
    git(&main, &["branch", "-D", "reuse"]);
    assert_eq!(create(), p);
    assert!(read(&p).created_at_epoch_secs > 1);
    assert_eq!(read(&p).policy, Merged);
    assert!(inspect_sleep_readonly(common, &p).unwrap().is_none());
}
fn seed(main: &Path, p: &Path, dirs: &[&str]) {
    let row = SleepRecord {
        worktree_path: p.into(),
        branch: None,
        slept_at_epoch_secs: 1,
        reclaimed_bytes: 0,
        evicted_dirs: dirs.iter().map(|s| s.to_string()).collect(),
        evicted_symlinks: vec![],
    };
    put(
        main,
        ".git/vwt/sleep.json",
        &serde_json::json!({"schema":1,"entries":[row]}).to_string(),
    );
}
#[cfg(unix)]
use std::os::unix::fs::{PermissionsExt, symlink};
#[cfg(unix)]
fn caches(p: &Path) {
    put(
        p,
        "target/CACHEDIR.TAG",
        std::str::from_utf8(vibe_wt::ops_trash::CACHEDIR_TAG_SIGNATURE).unwrap(),
    );
    put(p, "target/debug/art.bin", "compiled");
    put(p, "cache_blob/data.bin", "cache");
}
#[cfg(unix)]
fn snapshot(p: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    walkdir::WalkDir::new(p)
        .into_iter()
        .map(|e| {
            let e = e.unwrap();
            let path = e.path();
            (
                path.into(),
                if e.file_type().is_file() {
                    fs::read(path).unwrap()
                } else if e.file_type().is_symlink() {
                    fs::read_link(path)
                        .unwrap()
                        .as_os_str()
                        .as_encoded_bytes()
                        .to_vec()
                } else {
                    vec![]
                },
            )
        })
        .collect()
}
#[cfg(unix)]
#[test]
fn sleep_and_wake_preserve_user_content_and_personal_ignored_links_refuse_active_locks_and_auto_wake_before_exec()
 {
    let (tmp, main, child, env) = fixture();
    let common = main.join(".git");
    for p in [&main, &child] {
        caches(p);
        put(p, "node_modules/pkg/index.js", "js");
    }
    put(&main, ".env.local", "DONOR_SECRET=1");
    put(&main, "donor_note.txt", "DONOR_ONLY");
    put(&main, "shared_link", "shared");
    put(&child, ".env.local", "CHILD_SECRET=keep-me");
    put(&child, "tracked", "dirty");
    put(&child, "note", "user");
    for name in ["shared_link", "personal_ignored_link"] {
        symlink(main.join("shared_link"), child.join(name)).unwrap();
    }
    let sleep = |dry_run| {
        run_sleep(
            &child,
            &env,
            &SleepOptions {
                target: None,
                dry_run,
            },
        )
    };
    let before = snapshot(tmp.path());
    assert!(sleep(true).unwrap().reclaimed_bytes > 0);
    assert_eq!(before, snapshot(tmp.path()));
    let lease = acquire_agent_lease(&common, &child, Some("child"), "test").unwrap();
    assert!(matches!(sleep(false), Err(WtError::WorktreeLeased { .. })));
    drop(lease);
    let lock = fs::File::create(child.join("target/.cargo-lock")).unwrap();
    lock.lock().unwrap();
    assert!(matches!(sleep(false),Err(WtError::SafetyGate{gate,..}) if gate=="worktree-busy"));
    drop(lock);
    let report = sleep(false).unwrap();
    assert!(report.reclaimed_bytes > 0);
    for d in ["target", "node_modules", "cache_blob", "shared_link"] {
        assert!(child.join(d).symlink_metadata().is_err(), "{d}: {report:?}");
    }
    let preserved = || {
        assert!(child.join("personal_ignored_link").is_symlink());
        for (name, value) in [
            (".env.local", "CHILD_SECRET=keep-me"),
            ("tracked", "dirty"),
            ("note", "user"),
        ] {
            assert_eq!(fs::read_to_string(child.join(name)).unwrap(), value);
        }
        assert!(!child.join("donor_note.txt").exists());
    };
    preserved();
    assert!(sleep(false).unwrap().already_sleeping);
    let rep = run_switch(
        &main,
        &env,
        &SwitchOptions {
            target: "child".into(),
            no_cd: true,
            execute: vec!["test".into(), "-f".into(), "cache_blob/data.bin".into()],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(rep.executed_exit_code, Some(0));
    preserved();
    for f in [
        "target/debug/art.bin",
        "node_modules/pkg/index.js",
        "shared_link",
    ] {
        assert!(child.join(f).is_file());
    }
    assert!(inspect_sleep_readonly(&common, &child).unwrap().is_none());
    assert!(!run_wake(&child, &env, None).unwrap().was_sleeping);
}
#[cfg(unix)]
#[test]
fn sleep_filter_fsmonitor_suppression_shortfall_merging_and_wake_outside_or_symlink_ancestor_safety()
 {
    let (tmp, main, child, env) = fixture();
    let common = main.join(".git");
    caches(&child);
    caches(&main);
    let sentinel = tmp.path().join("called");
    let script = tmp.path().join("probe");
    put(
        tmp.path(),
        "probe",
        &format!("#!/bin/sh\ntouch '{}'\n", sentinel.display()),
    );
    let chmod = |p: &Path, m| fs::set_permissions(p, fs::Permissions::from_mode(m)).unwrap();
    chmod(&script, 0o700);
    git(
        &child,
        &["config", "core.fsmonitor", script.to_str().unwrap()],
    );
    git(
        &child,
        &["config", "filter.lfs.clean", script.to_str().unwrap()],
    );
    put(&child, ".gitattributes", "tracked filter=lfs\n");
    let sleep = || run_sleep(&child, &env, &Default::default());
    assert!(matches!(sleep(),Err(WtError::SafetyGate{gate,..}) if gate=="active-clean-filter"));
    assert!(!sentinel.exists());
    git(&child, &["config", "--unset", "filter.lfs.clean"]);
    // End the filter fixture too: a system LFS process can still match this attribute.
    fs::remove_file(child.join(".gitattributes")).unwrap();
    let nonroot = Command::new("id").arg("-u").output().unwrap().stdout != b"0\n";
    let blocked = child.join("cache_blob/nested");
    if nonroot {
        put(&blocked, "file", "x");
        chmod(&blocked, 0o500);
    }
    let first = sleep().unwrap();
    assert!(!sentinel.exists());
    git(&child, &["config", "--unset", "core.fsmonitor"]);
    let record = || inspect_sleep_readonly(&common, &child).unwrap().unwrap();
    if nonroot {
        chmod(&blocked, 0o700);
        assert!(first.eviction_warning.is_some());
        assert_eq!(record().evicted_dirs, ["target"]);
        sleep().unwrap();
    }
    assert_eq!(record().evicted_dirs, ["cache_blob", "target"]);
    fs::remove_dir_all(main.join("cache_blob")).unwrap();
    let incomplete = || {
        assert!(
            matches!(run_wake(&child,&env,None),Err(WtError::SafetyGate{gate,..}) if gate=="wake-incomplete")
        )
    };
    incomplete();
    assert!(child.join("target/debug/art.bin").exists());
    assert_eq!(record().evicted_dirs, ["cache_blob"]);
    fs::remove_dir_all(child.join("target")).unwrap();
    put(&child, "target", "conflict");
    seed(&main, &child, &["target"]);
    incomplete();
    assert_eq!(record().evicted_dirs, ["target"]);
    assert_eq!(
        fs::read_to_string(child.join("target")).unwrap(),
        "conflict"
    );
    let mut r = record();
    r.evicted_dirs.clear();
    r.evicted_symlinks
        .push(vibe_wt::ops_trash::EvictedSymlinkRecord {
            rel_path: "shared_link".into(),
            target: "missing".into(),
        });
    put(
        &common,
        "vwt/sleep.json",
        &serde_json::json!({"schema":1,"entries":[r]}).to_string(),
    );
    for p in [&child, &main] {
        symlink("missing", p.join("shared_link")).unwrap();
    }
    incomplete();
    assert_eq!(record(), r);
    assert!(child.join("shared_link").is_symlink());
    fs::remove_file(child.join("shared_link")).unwrap();
    incomplete();
    assert_eq!(record(), r);
    assert!(!child.join("shared_link").is_symlink());
    let outside = tmp.path().join("outside_existing");
    fs::create_dir_all(outside.join("inner")).unwrap();
    symlink(&outside, child.join("sub")).unwrap();
    let before = snapshot(&outside);
    for bad in [
        outside.to_str().unwrap(),
        "../outside_existing",
        "sub/inner/cache_blob",
    ] {
        seed(&main, &child, &["cache_blob", bad]);
        let old = record();
        if nonroot && bad.starts_with("sub") {
            chmod(&outside, 0);
            assert_eq!(
                fs::symlink_metadata(child.join("sub/inner"))
                    .unwrap_err()
                    .kind(),
                std::io::ErrorKind::PermissionDenied
            );
        }
        let result = run_wake(&child, &env, None);
        chmod(&outside, 0o700);
        assert!(
            matches!(result,Err(WtError::InvalidInput{ref field,..}) if field=="wake"),
            "{result:?}"
        );
        assert_eq!(old, record());
        assert_eq!(snapshot(&outside), before);
    }
    seed(&main, &main, &["target"]);
    let prior = read_sleep_records_readonly(&common).unwrap();
    assert!(
        matches!(run_wake(&main,&env,None),Err(WtError::SafetyGate{gate,..}) if gate=="wake-no-donor")
    );
    assert_eq!(read_sleep_records_readonly(&common).unwrap(), prior);
}

#[test]
fn step0_red_switch_create_records_worktree_lifetime_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    for args in [
        &["init", "-qb", "main"][..],
        &["config", "user.name", "T"][..],
        &["config", "user.email", "t@e.st"][..],
        &["commit", "--allow-empty", "-qm", "base"][..],
    ] {
        assert!(
            Command::new("git")
                .current_dir(&repo)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let mut env = WtEnv::empty();
    env.offline = true;
    let rep = run_switch(
        &repo,
        &env,
        &SwitchOptions {
            target: "feat/lt".into(),
            create: true,
            no_cd: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(rep.created);
    assert!(
        repo.join(".git/vwt/lifetimes.json").is_file(),
        "expected .git/vwt/lifetimes.json after switch -c"
    );
}
