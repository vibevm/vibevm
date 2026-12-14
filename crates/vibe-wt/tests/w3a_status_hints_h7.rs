#![deny(unsafe_code)]
use std::{
    collections::BTreeMap,
    fs,
    net::TcpListener,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
};
use vibe_wt::{display::*, ops_dry_run::preview_switch, ops_inspect::*, *};
fn git(p: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .current_dir(p)
        .args(args)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap().trim().into()
}
fn repo(tmp: &Path) -> PathBuf {
    let p = tmp.join("repo");
    fs::create_dir(&p).unwrap();
    git(&p, &["init", "-b", "main"]);
    git(&p, &["config", "user.name", "T"]);
    git(&p, &["config", "user.email", "t@e.st"]);
    p.canonicalize().unwrap()
}
fn commit(p: &Path, file: &str) {
    fs::write(p.join(file), file).unwrap();
    git(p, &["add", "-A"]);
    git(p, &["commit", "-m", file]);
}
fn env() -> WtEnv {
    let mut e = WtEnv::empty();
    e.offline = true;
    e
}
fn open(p: &Path, name: &str, child: bool) -> PathBuf {
    run_switch(
        p,
        &env(),
        &SwitchOptions {
            target: name.into(),
            create: !child,
            child,
            no_cd: true,
            ..Default::default()
        },
    )
    .unwrap()
    .target_path
}
#[test]
fn branch_vs_folder_drift_after_git_switch_c_reports_accurate_unchecked_out_and_occupied_path_remedies()
 {
    let t = tempfile::tempdir().unwrap();
    let p = repo(t.path());
    fs::write(
        p.join(".vwt.toml"),
        "worktree_path_template = \"../custom-{repo}-{branch_sanitized}\"\n",
    )
    .unwrap();
    commit(&p, "a");
    let a = open(&p, "feat/a", false);
    assert_eq!(
        a.file_name().unwrap().to_string_lossy(),
        format!("custom-repo-{}", sanitize_branch_name("feat/a"))
    );
    git(&a, &["switch", "-c", "feat/b"]);
    let r = RepoContext::discover(&p).unwrap();
    for q in ["feat/a", "branch:feat/a"] {
        let err = resolve_worktree_selector(&r, &p, Some(q)).unwrap_err();
        assert!(matches!(err, WtError::BranchNotCheckedOut { .. }));
        let text = format_user_error(&err);
        assert!(
            text.contains("exists locally")
                && text.contains("vwt switch feat/a")
                && !text.contains("--create")
        );
    }
    let mut opts = SwitchOptions {
        target: "feat/a".into(),
        ..Default::default()
    };
    for e in [
        preview_switch(&p, &env(), &opts).unwrap_err(),
        run_switch(&p, &env(), &opts).unwrap_err(),
    ] {
        assert!(
            matches!(&e,WtError::WorktreePathOccupied{occupant_branch:Some(b),..} if b=="feat/b"),
            "{e}"
        );
        let msg = format_user_error(&e);
        assert!(
            msg.contains("vwt switch feat/a --path")
                && msg.contains("vwt relocate ")
                && msg.contains("--reapply-template")
        );
    }
    opts.path = Some(p.join(".git/inside"));
    assert!(matches!(
        run_switch(&p, &env(), &opts),
        Err(WtError::PathOverlap { .. })
    ));
    opts.path = Some(p.parent().unwrap().join("alt-feat-a"));
    assert_eq!(
        run_switch(&p, &env(), &opts).unwrap().target_path,
        opts.path.unwrap()
    );
}
#[test]
fn format_user_error_covers_all_variants_preserves_multiline_newlines_and_strips_nested_spec_uris()
{
    use WtError::*;
    let t = tempfile::tempdir().unwrap();
    let path = || t.path().join("missing");
    let link = vibe_reflink::link_tree(
        &path(),
        &t.path().join("out"),
        vibe_reflink::LinkOptions::with_link_mode(vibe_reflink::LinkMode::Copy),
        &vibe_reflink::CapabilityCache::new(),
    )
    .unwrap_err();
    let io = || std::io::Error::other("failure (spec://inner)");
    let reason = || "wt1 (spec://one)\nwt2 spec://two; blocked".to_owned();
    let cases = [
        WorktreeLeased {
            worktree: "a".into(),
            agent: "tester".into(),
            pid: 1,
            since: "123".into(),
            remedy: "wait".into(),
        },
        IncomingSymlinkBorrowers {
            target: "donor".into(),
            borrowers: "borrower:path -> donor:path".into(),
            remedy: "use caller remedy".into(),
        },
        FeatureUnavailable {
            feature: "f",
            action: "a",
            hint: "h",
        },
        Io {
            path: path(),
            source: io(),
        },
        Git {
            args: "test".into(),
            stderr: reason(),
            code: Some(1),
        },
        GitTimeout {
            args: "fetch".into(),
            timeout_secs: 1,
        },
        NotAGitRepo { path: path() },
        InvalidBranchName {
            name: "-".into(),
            reason: reason(),
        },
        LivingChildren {
            target: "wt0".into(),
            children: "wt1".into(),
            reparent_to: "main".into(),
        },
        ConfigParse {
            path: path(),
            message: reason(),
        },
        ConfigSerialize {
            path: path(),
            message: reason(),
        },
        ApprovalWildcardRejected {
            repo_key: "*".into(),
        },
        PathOverlap {
            candidate: path(),
            existing: path(),
        },
        Link(link),
        SlotLock {
            path: path(),
            source: io(),
        },
        InvalidInput {
            field: "family".into(),
            reason: reason(),
        },
        HookApprovalRequired {
            repo_key: "r".into(),
            phase: "pre".into(),
            commands: vec!["cmd".into()],
        },
        HookFailed {
            phase: "pre".into(),
            command: "cmd".into(),
            code: None,
        },
        SafetyGate {
            gate: "g".into(),
            path: path(),
            reason: reason(),
        },
        DirtyWorktree {
            path: path(),
            detail: reason(),
        },
        MergePrecondition { reason: reason() },
        TargetSyncFailed {
            target: "main".into(),
            old_oid: "old".into(),
            rollback_ok: true,
            detail: reason(),
        },
        WorktreeNotFound {
            query: "feat/missing".into(),
        },
        NoSwitchHistory,
        TrashLock {
            path: path(),
            source: io(),
        },
        CommandExit {
            command: "cmd".into(),
            code: None,
        },
        BranchNotCheckedOut { branch: "b".into() },
        WorktreePathOccupied {
            requested_branch: "a".into(),
            path: path(),
            occupant_branch: None,
        },
    ];
    assert_eq!(cases.len(), 28);
    for e in cases {
        let m = format_user_error(&e);
        assert!(
            m.contains("\n  Why: ") && m.contains("\n  Fix: ") && !m.contains("spec://"),
            "{m}"
        );
        match e {
            Git { .. } | InvalidInput { .. } => assert!(m.contains("wt1\nwt2 ; blocked")),
            WorktreeLeased { .. } => assert!(m.contains("UTC") && m.contains("wait")),
            IncomingSymlinkBorrowers { .. } => assert!(
                m.contains("borrower:path -> donor:path") && m.contains("use caller remedy")
            ),
            WorktreeNotFound { .. } => assert!(m.contains("vwt switch -c feat/missing")),
            WorktreePathOccupied { .. } => assert!(m.contains("vwt relocate ")),
            HookApprovalRequired { .. } => assert!(m.contains("vwt hooks approve")),
            DirtyWorktree { .. } => assert!(m.contains("refs/vwt/backup/")),
            _ => {}
        }
    }
    for q in [
        "id:wt99",
        "wt2",
        "path:abc",
        "/no/such/path",
        "-bad",
        "./dir",
    ] {
        let m = format_user_error(&WorktreeNotFound { query: q.into() });
        assert!(
            m.ends_with("run `vwt list` to inspect open worktrees"),
            "{m}"
        );
    }
}
#[test]
fn c2_warning_and_nonquiet_hydration_progress_use_actionable_jargon_free_wording() {
    let t = tempfile::tempdir().unwrap();
    let p = repo(t.path());
    fs::write(
        p.join(".vwt.toml"),
        "[[hydrate]]\npath='cache_blobs'\nmode='copy'\n[[hydrate]]\npath='dir_link'\nmode='copy'\n",
    )
    .unwrap();
    commit(&p, "a");
    let d = p.join("cache_blobs");
    fs::create_dir(&d).unwrap();
    fs::write(d.join("blob"), [1; 16]).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&d, p.join("dir_link")).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(&d, p.join("dir_link")).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_vwt"))
        .current_dir(&p)
        .args(["switch", "-c", "feat/hyd", "--no-cd"])
        .output()
        .unwrap();
    let m = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{m}");
    for s in [
        "cache_blobs: cloned 0, hardlinked 0, copied 1 (16 B)",
        "skipped directory symlink 'dir_link'",
        "cannot overwrite a shared target",
        "vwt init --link-mode symlink --force",
    ] {
        assert!(m.contains(s), "{m}");
    }
    assert!(!m.contains("known logical bytes") && !m.contains("opaque trees"));
}
fn snapshot(p: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for entry in fs::read_dir(p).unwrap() {
        let f = entry.unwrap().path();
        if f.is_dir() {
            out.extend(snapshot(&f));
            out.insert(f, vec![]);
        } else {
            out.insert(f.clone(), fs::read(f).unwrap());
        }
    }
    out
}
fn hooks_trash(common: &Path, p: &Path) {
    use serde_json::json;
    let id = "run-0123456789abcdef";
    let h = common.join("vwt/hooks");
    let run = h.join("runs").join(id);
    fs::create_dir_all(&run).unwrap();
    fs::write(h.join("index.json"),json!({"schema":1,"worktrees":{(p.to_str().unwrap()):{"latest":id,"active":[id],"state":"running"}}}).to_string()).unwrap();
    fs::write(run.join("status.json"),json!({"schema":1,"run_id":id,"worktree":p,"state":"running","phase":"post-switch","digest":"abc","updated":1,"command":0,"lost_bytes":0}).to_string()).unwrap();
    let ledger = common.join("vwt/trash/ledger");
    fs::create_dir_all(&ledger).unwrap();
    fs::write(ledger.join("example.json"),json!({"id":"example","source":p,"identity":[1,1],"phase":"ready","logical":12,"preserved_outside_git":[".env.local"],"preserved_outside_git_total":1,"evicted_cache_bytes":9}).to_string()).unwrap();
}
fn local_hints(s: StatusReport, target: &str, arg: &str, diverged: bool) {
    assert_eq!(s.effective_target.as_deref(), Some(target));
    assert!(s.ahead_of_target > 0);
    assert_eq!(s.behind_target > 0, diverged);
    let h = s.next_step_hint;
    let (action, flag) = if diverged {
        ("rebase", "--rebase ")
    } else {
        ("diff", "")
    };
    assert!(
        h.contains(&format!("{action} {arg}"))
            && h.contains(&format!("merge {flag}--target {target}")),
        "{h}"
    );
}
#[test]
fn run_status_and_next_step_hint_are_pure_on_empty_and_populated_state_including_bisect_squash_and_noncurrent_target()
 {
    let t = tempfile::tempdir().unwrap();
    let main = repo(t.path());
    let m = main.as_path();
    let common = m.join(".git");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let n = hits.clone();
    let server = std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            use std::io::Read;
            let mut b = [0; 1];
            if stream.read(&mut b).unwrap() == 0 {
                break;
            }
            n.fetch_add(1, SeqCst);
        }
    });
    let mut e = WtEnv::empty();
    e.https_proxy = Some(format!("http://{addr}"));
    e.https_proxy_var = Some("https_proxy");
    git(
        m,
        &[
            "remote",
            "add",
            "origin",
            &format!("https://{addr}/remote.git"),
        ],
    );
    let out = Command::new("git")
        .current_dir(m)
        .env("https_proxy", e.https_proxy.as_ref().unwrap())
        .env("NO_PROXY", "")
        .env("no_proxy", "")
        .args(["ls-remote", "origin"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(hits.swap(0, SeqCst) >= 1);
    let status = |p: &Path, target: Option<&str>| {
        let s = run_status(p, &e, target).unwrap();
        assert_eq!(hits.load(SeqCst), 0);
        assert_eq!(s.next_step_hint, next_step_hint(&s));
        s
    };
    assert!(!status(t.path(), None).in_repository);
    git(t.path(), &["init", "--bare", "bare"]);
    let bare = status(&t.path().join("bare"), None);
    assert!(bare.in_repository && bare.worktree_path.is_none());
    let before = snapshot(&common);
    let s = status(m, None);
    assert!(s.is_primary && s.slot == Some(0));
    assert!(matches!(s.branch_state, StatusBranchState::Unborn { .. }));
    assert!(!common.join("vwt").exists());
    assert_eq!(before, snapshot(&common));
    commit(m, "init");
    let parent = open(m, "feat/parent", true);
    let leaf = open(&parent, "feat/leaf", true);
    commit(&leaf, "leaf");
    local_hints(status(&leaf, None), "feat/parent", "feat/parent", false);
    commit(&parent, "parent");
    local_hints(status(&leaf, None), "feat/parent", "feat/parent", true);
    git(&parent, &["switch", "--detach"]);
    local_hints(status(&leaf, None), "main", "main", false);
    commit(m, "main");
    local_hints(status(&leaf, None), "main", "main", true);
    let q = Some(parent.to_str().unwrap());
    let s = status(m, q);
    assert!(matches!(s.branch_state, StatusBranchState::Detached { .. }));
    assert!(!s.next_step_hint.contains("vwt switch ^"));
    let dir = PathBuf::from(git(&parent, &["rev-parse", "--absolute-git-dir"]));
    for (marker, cmd) in [
        ("BISECT_LOG", "bisect reset"),
        ("REBASE_HEAD", "rebase --abort"),
    ] {
        let f = dir.join(marker);
        fs::write(&f, "state").unwrap();
        let h = status(m, q).next_step_hint;
        assert!(
            h.contains(&format!("git -C {} {cmd}", parent.display())),
            "{h}"
        );
        fs::remove_file(f).unwrap();
    }
    let node = status(m, Some("id:wt2")).worktree_path.unwrap();
    let wt = open(m, "wt2", true);
    assert_ne!(node, wt);
    let under = open(&wt, "feat/under-wt2", true);
    commit(&under, "under");
    local_hints(status(&under, None), "wt2", "branch:wt2", false);
    commit(&wt, "advance");
    local_hints(status(&under, None), "wt2", "branch:wt2", true);
    let flt = open(m, "feat/flt", true);
    fs::write(flt.join(".gitattributes"), "*.flt filter=sentinel\n").unwrap();
    commit(&flt, "data.flt");
    git(m, &["merge", "--squash", "feat/flt"]);
    git(m, &["commit", "-m", "squash"]);
    let fired = t.path().join("fired");
    git(m, &["config", "extensions.worktreeConfig", "true"]);
    git(
        &flt,
        &[
            "config",
            "--worktree",
            "filter.sentinel.clean",
            &format!("touch '{}' && cat", fired.display()),
        ],
    );
    fs::write(flt.join("data.flt"), "changed").unwrap();
    let s = status(&flt, None);
    assert!(s.integrated_into_target && !fired.exists());
    assert!(matches!(s.dirty_state, StatusDirtyState::Unknown { .. }));
    assert!(!s.next_step_hint.contains("remove"));
    let c0 = git(m, &["rev-parse", "main"]);
    let origin = open(m, "feat/in-origin", true);
    commit(&origin, "origin");
    let ahead = open(m, "feat/ahead-of-origin", true);
    git(&ahead, &["merge", "--ff-only", "feat/in-origin"]);
    commit(&ahead, "ahead");
    git(m, &["config", "branch.main.remote", "origin"]);
    git(m, &["config", "branch.main.merge", "refs/heads/main"]);
    git(
        m,
        &["update-ref", "refs/remotes/origin/main", "feat/in-origin"],
    );
    assert_eq!(git(m, &["rev-parse", "main"]), c0);
    let s = status(&origin, None);
    assert_eq!(
        s.effective_target_ref.as_deref(),
        Some("refs/remotes/origin/main")
    );
    assert!(
        s.ahead_of_target == 0
            && s.integrated_into_target
            && s.next_step_hint.contains("integrated into `origin/main`")
    );
    let s = status(&ahead, None);
    assert!(s.ahead_of_target == 1 && !s.integrated_into_target);
    assert!(
        s.next_step_hint
            .contains("diff --base refs/remotes/origin/main")
            && !s.next_step_hint.contains("vwt merge --target")
    );
    let _lease = lease::acquire_agent_lease(&common, &parent, None, "tester").unwrap();
    hooks_trash(&common, &parent);
    let before = snapshot(&common);
    let s = status(m, q);
    assert!(
        s.active_lease.is_some()
            && s.next_step_hint.contains("tester")
            && !s.next_step_hint.contains("+child")
    );
    assert_eq!(s.hooks.active_recorded_count, 1);
    assert_eq!(s.hooks.latest_state.as_deref(), Some("running"));
    assert_eq!(
        (
            s.trash.ready_entries,
            s.trash.preserved_outside_git_files,
            s.trash.evicted_cache_bytes
        ),
        (1, 1, 9)
    );
    assert_eq!(before, snapshot(&common));
    drop(std::net::TcpStream::connect(addr).unwrap());
    server.join().unwrap();
    assert_eq!(hits.load(SeqCst), 0);
}
