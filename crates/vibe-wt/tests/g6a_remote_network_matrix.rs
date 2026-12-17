use std::path::Path;
use vibe_wt::git::remote_exec::{
    RemoteExecOptions, build_non_interactive_ssh_command, run_git_remote,
};
use vibe_wt::git_client::{
    FetchOptions, PullMode, PullOptions, PushPreviewOptions, PushRemoteOptions, fetch_remote,
    preview_push, pull_remote, push_remote,
};

#[test]
fn step0_api_surface_witness() {
    let _ssh = build_non_interactive_ssh_command(None, 15);
    let _exec: fn(
        &Path,
        &[&str],
        &RemoteExecOptions,
        Option<&vibe_wt::git::audit::CommandAuditLog>,
    ) -> vibe_wt::WtResult<vibe_wt::git::GitCommandOutput> = run_git_remote;
    let _fetch: fn(&Path, &FetchOptions) -> vibe_wt::WtResult<vibe_wt::git_client::FetchReport> =
        fetch_remote;
    let _pull: fn(&Path, &PullOptions) -> vibe_wt::WtResult<vibe_wt::git_client::PullReport> =
        pull_remote;
    let _preview: fn(
        &Path,
        &PushPreviewOptions,
    ) -> vibe_wt::WtResult<vibe_wt::git_client::PushPreview> = preview_push;
    let _push: fn(&Path, &PushRemoteOptions) -> vibe_wt::WtResult<vibe_wt::git_client::PushReport> =
        push_remote;
    let _modes = (PullMode::Merge, PullMode::Rebase);
}

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use vibe_wt::{
    RepoContext, WtError,
    family::FamilyStore,
    git::audit::without_preview_writes,
    git_client::{abort_in_progress_op as abort, continue_in_progress_op as resume},
    ops_journal::{self, JournalVerb},
};
fn git(p: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(p)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn head(p: &Path) -> String {
    git(p, &["rev-parse", "HEAD"])
}
fn commit(p: &Path, file: &str, value: &str) -> String {
    fs::write(p.join(file), value).unwrap();
    git(p, &["add", file]);
    git(p, &["commit", "-qm", value]);
    head(p)
}
fn pair() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let url = format!("file://{}/bare", root.display());
    git(root, &["init", "--bare", "-b", "main", "bare"]);
    for name in ["one", "two"] {
        git(root, &["clone", &url, name]);
        let p = root.join(name);
        git(&p, &["config", "user.name", "Tester"]);
        git(&p, &["config", "user.email", "tester@example.invalid"]);
        git(&p, &["config", "commit.gpgsign", "false"]);
        if name == "one" {
            commit(&p, "a", "base");
            git(&p, &["push", "-u", "origin", "main"]);
        }
    }
    let p = root.join("one");
    let q = root.join("two");
    (d, p, q)
}
fn advance(q: &Path, file: &str, value: &str) -> String {
    let oid = commit(q, file, value);
    git(q, &["push"]);
    oid
}
fn family(p: &Path) -> FamilyStore {
    FamilyStore::new(&p.join(".git"))
}
fn observed(p: &Path, oid: &str) {
    let tracking = "refs/remotes/origin/main";
    assert_eq!(git(p, &["rev-parse", tracking]), oid);
    assert!(
        family(p)
            .read()
            .unwrap()
            .branches
            .values()
            .filter_map(|b| b.remote_cache.as_ref())
            .any(|c| c.tracking_ref.as_deref() == Some(tracking)
                && c.remote_oid.as_deref() == Some(oid))
    );
}
fn snapshot(p: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut map = std::collections::BTreeMap::new();
    for entry in fs::read_dir(p).unwrap() {
        let f = entry.unwrap().path();
        if f.is_dir() {
            map.extend(snapshot(&f));
            map.insert(f, vec![]);
        } else {
            map.insert(f.clone(), fs::read(f).unwrap());
        }
    }
    map
}
#[cfg(unix)]
fn mock(p: &Path, body: &str) -> RemoteExecOptions {
    use std::os::unix::fs::PermissionsExt;
    let file = p.join("mock");
    fs::write(&file, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).unwrap();
    RemoteExecOptions {
        extra_env: vec![
            (
                "GIT_SSH_COMMAND".into(),
                format!("{} -o BatchMode=no -o ConnectTimeout=0", file.display()).into(),
            ),
            ("GIT_SSH_VARIANT".into(), "ssh".into()),
        ],
        ..Default::default()
    }
}
#[cfg(unix)]
#[test]
fn ssh_non_interactive_env_override_and_preview_veto() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let mut exec = mock(
        p,
        r#"printf '%s\n' "$*" "$GIT_TERMINAL_PROMPT:$GIT_ASKPASS:$SSH_ASKPASS_REQUIRE:$SSH_ASKPASS" > evidence
exit 1"#,
    );
    for k in [
        "GIT_TERMINAL_PROMPT",
        "GIT_ASKPASS",
        "SSH_ASKPASS_REQUIRE",
        "SSH_ASKPASS",
    ] {
        exec.extra_env.push((k.into(), "bad".into()));
    }
    let args = ["ls-remote", "mock:repo"];
    without_preview_writes(|| {
        for e in [
            run_git_remote(p, &args, &exec, None).unwrap_err(),
            fetch_remote(p, &Default::default()).unwrap_err(),
            pull_remote(p, &Default::default()).unwrap_err(),
            push_remote(p, &Default::default()).unwrap_err(),
        ] {
            assert!(matches!(e,WtError::SafetyGate{gate,..} if gate=="preview-no-network"));
        }
        Ok(())
    })
    .unwrap();
    assert!(!p.join("evidence").exists());
    run_git_remote(p, &args, &exec, None).unwrap();
    let s = fs::read_to_string(p.join("evidence")).unwrap();
    assert!(
        s.starts_with("-o BatchMode=yes -o ConnectTimeout=15 -o BatchMode=no"),
        "{s}"
    );
    assert!(s.ends_with("0::never:\n"));
    assert!(
        run_git_remote(
            p,
            &["-c", "alias.closed=!if read x; then exit 1; fi", "closed"],
            &exec,
            None
        )
        .unwrap()
        .success
    );
}
#[cfg(unix)]
#[test]
fn timeout_cancel_and_early_exit_kill_descendant_tree() {
    for case in 0..3 {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        let mut exec = mock(p, "sleep 30 &\necho $! > pid\nwait");
        let args = if case == 2 {
            vec![
                "-c",
                "alias.early=!sleep 30 & echo $! > pid; exit 0",
                "early",
            ]
        } else {
            vec!["ls-remote", "mock:repo"]
        };
        exec.timeout = Duration::from_millis(if case == 0 { 350 } else { 4000 });
        if case == 1 {
            let f = Arc::new(AtomicBool::new(false));
            exec.cancel = Some(f.clone());
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(300));
                f.store(true, Ordering::Release);
            });
        }
        let start = Instant::now();
        let result = run_git_remote(p, &args, &exec, None);
        match case {
            0 => assert!(matches!(result, Err(WtError::GitTimeout { .. }))),
            1 => assert!(
                matches!(result,Err(WtError::SafetyGate{gate,..}) if gate=="remote-cancelled")
            ),
            _ => assert!(result.unwrap().success),
        }
        assert!(start.elapsed() < Duration::from_secs(2));
        let pid = fs::read_to_string(p.join("pid")).unwrap();
        let state = Command::new("ps")
            .args(["-o", "stat=", "-p", pid.trim()])
            .output()
            .unwrap();
        assert!(
            state.stdout.is_empty()
                || String::from_utf8_lossy(&state.stdout)
                    .trim()
                    .starts_with('Z')
        );
    }
}
#[test]
fn offline_refusal_and_dry_run_precedence() {
    let (_d, p, _) = pair();
    let before = snapshot(&p);
    for dry_run in [true, false] {
        let path = if dry_run {
            p.clone()
        } else {
            p.join("missing")
        };
        let results = [
            fetch_remote(
                &path,
                &FetchOptions {
                    offline: true,
                    dry_run,
                    ..Default::default()
                },
            )
            .map(|r| r.dry_run),
            pull_remote(
                &path,
                &PullOptions {
                    offline: true,
                    dry_run,
                    ..Default::default()
                },
            )
            .map(|r| r.dry_run),
            push_remote(
                &path,
                &PushRemoteOptions {
                    offline: true,
                    dry_run,
                    ..Default::default()
                },
            )
            .map(|r| r.dry_run),
        ];
        for res in results {
            if dry_run {
                assert!(res.unwrap());
            } else {
                assert!(matches!(res,Err(WtError::SafetyGate{gate,..}) if gate=="offline"));
            }
        }
    }
    assert!(before == snapshot(&p));
}
#[test]
fn fetch_updates_refs_and_refreshes_remote_observation() {
    let (_d, p, q) = pair();
    let oid = advance(&q, "b", "next");
    let h = fetch_remote(&p, &Default::default()).unwrap();
    assert!(h.remote_observation_refreshed);
    assert!(h.updated_refs.contains(&"refs/remotes/origin/main".into()));
    observed(&p, &oid);
}
fn undo(p: &Path, id: &str) -> vibe_wt::WtResult<vibe_wt::UndoReport> {
    vibe_wt::run_undo(
        p,
        &vibe_wt::WtEnv::default(),
        &vibe_wt::UndoOptions {
            op_id: Some(id.into()),
            ..Default::default()
        },
    )
}
fn resolve(p: &Path, value: &str) {
    fs::write(p.join("a"), value).unwrap();
    git(p, &["add", "a"]);
}
fn marker(p: &Path) -> PathBuf {
    p.join(".git/vwt/pending-pull-op.json")
}
fn conflict(mode: PullMode) -> (tempfile::TempDir, PathBuf, vibe_wt::git_client::PullReport) {
    let (d, p, q) = pair();
    commit(&p, "a", "ours");
    if mode == PullMode::Rebase {
        commit(&p, "a", "second");
    }
    advance(&q, "a", "theirs");
    let h = pull_remote(
        &p,
        &PullOptions {
            mode,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(h.halted_conflict);
    assert_eq!(h.conflict_paths, ["a"]);
    assert!(marker(&p).exists());
    (d, p, h)
}
#[test]
fn pull_merge_rebase_undo_conflict_gc_and_recovery() {
    for mode in [PullMode::Merge, PullMode::Rebase] {
        let (_d, p, q) = pair();
        let old = commit(&p, "local", "mine");
        let target = advance(&q, "remote", "next");
        let h = pull_remote(
            &p,
            &PullOptions {
                mode,
                ..Default::default()
            },
        )
        .unwrap();
        assert_ne!(head(&p), old);
        observed(&p, &target);
        undo(&p, &h.op_id).unwrap();
        assert_eq!(head(&p), old);
        assert!(family(&p).read().unwrap().places.values().any(|place| {
            place.head_cursor.as_ref().and_then(|c| c.head_oid.as_ref()) == Some(&old)
        }));
    }
    let (_d, p, h) = conflict(PullMode::Merge);
    assert!(undo(&p, &h.op_id).is_err());
    ops_journal::gc_expired_history(&RepoContext::discover(&p).unwrap(), 0, false).unwrap();
    assert_eq!(
        git(&p, &["rev-parse", h.backup_ref.as_ref().unwrap()]),
        h.before_oid
    );
    resolve(&p, "resolved");
    resume(&p).unwrap();
    assert!(!marker(&p).exists());
    observed(&p, &git(&p, &["rev-parse", "HEAD^2"]));
    undo(&p, &h.op_id).unwrap();
    assert_eq!(head(&p), h.before_oid);
    let (_d, p, h) = conflict(PullMode::Rebase);
    resolve(&p, "first resolution");
    resume(&p).unwrap();
    assert!(marker(&p).exists());
    resolve(&p, "last resolution");
    resume(&p).unwrap();
    assert!(!marker(&p).exists());
    undo(&p, &h.op_id).unwrap();
    assert_eq!(head(&p), h.before_oid);
    let (_d, p, h) = conflict(PullMode::Rebase);
    let lock = p.join(".git/index.lock");
    fs::write(&lock, "").unwrap();
    assert!(abort(&p).is_err());
    assert!(marker(&p).exists());
    fs::remove_file(lock).unwrap();
    abort(&p).unwrap();
    assert_eq!(head(&p), h.before_oid);
    assert!(!marker(&p).exists());
    for publishing in [true, false] {
        let (_d, p, h) = conflict(PullMode::Merge);
        let file = marker(&p);
        let mut m: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        if publishing {
            resolve(&p, "resolved");
            git(&p, &["commit", "--no-edit"]);
            m["phase"] = "Publishing".into();
            m["after_oid"] = head(&p).into();
        } else {
            git(&p, &["merge", "--abort"]);
            commit(&p, "extra", "unrelated");
            m["phase"] = "Running".into();
        }
        let tip = head(&p);
        for _ in 0..2 {
            fs::write(&file, m.to_string()).unwrap();
            assert!(abort(&p).is_err());
            assert!(file.exists());
            assert_eq!(resume(&p).is_ok(), publishing);
            assert_eq!(file.exists(), !publishing);
            assert_eq!(head(&p), tip);
            assert_eq!(
                ops_journal::list_entries(&p.join(".git"))
                    .unwrap()
                    .iter()
                    .filter(|e| e.op_id == h.op_id && e.verb == JournalVerb::Pull)
                    .count(),
                usize::from(publishing)
            );
        }
    }
}
fn backups(p: &Path) -> String {
    git(p, &["for-each-ref", "refs/vwt/backup"])
}
#[test]
fn push_plain_preview_honest_force_with_lease_and_transport_faults() {
    let (_d, p, q) = pair();
    let old = head(&p);
    git(&p, &["branch", "--unset-upstream"]);
    let tip = commit(&p, "a", "publish");
    let before = snapshot(&p);
    let preview = preview_push(&p, &Default::default()).unwrap();
    assert!(before == snapshot(&p));
    assert_eq!((preview.ahead, preview.behind), (1, 0));
    assert_eq!(preview.outgoing_commits[0].oid, tip);
    assert_eq!(preview.expected_remote_oid, Some(old));
    assert!(preview.needs_upstream);
    for o in [
        PushRemoteOptions {
            expected_branch: Some("changed".into()),
            ..Default::default()
        },
        PushRemoteOptions {
            expected_local_oid: Some("bad".into()),
            ..Default::default()
        },
    ] {
        assert!(matches!(
            push_remote(&p, &o),
            Err(WtError::MergePrecondition { .. })
        ));
        assert!(backups(&p).is_empty());
    }
    push_remote(&p, &Default::default()).unwrap();
    assert_eq!(git(&p, &["rev-parse", "@{u}"]), tip);
    observed(&p, &tip);
    git(&q, &["pull", "--ff-only"]);
    commit(&p, "b", "ours");
    advance(&q, "c", "theirs");
    fetch_remote(&p, &Default::default()).unwrap();
    let preview = preview_push(&p, &Default::default()).unwrap();
    assert!(preview.needs_force_with_lease);
    assert_eq!((preview.ahead, preview.behind), (1, 1));
    let saved = backups(&p);
    assert!(push_remote(&p, &Default::default()).is_err());
    assert_eq!(saved, backups(&p));
    advance(&q, "d", "moved");
    fetch_remote(&p, &Default::default()).unwrap();
    let mut o = PushRemoteOptions {
        force_with_lease: true,
        expected_remote_oid: preview.expected_remote_oid,
        ..Default::default()
    };
    assert!(matches!(push_remote(&p, &o), Err(WtError::Git { .. })));
    assert_eq!(saved, backups(&p));
    o.expected_remote_oid = preview_push(&p, &Default::default())
        .unwrap()
        .expected_remote_oid;
    push_remote(&p, &o).unwrap();
    observed(&p, &head(&p));
    #[cfg(unix)]
    {
        let saved = backups(&p);
        git(&p, &["remote", "set-url", "origin", "mock:repo"]);
        o.exec = mock(&p, "exit 1");
        o.expected_remote_oid = Some(head(&p));
        assert!(
            push_remote(&p, &o)
                .unwrap_err()
                .to_string()
                .contains("vwt fetch")
        );
        assert_ne!(saved, backups(&p));
    }
}
#[test]
fn unreachable_remote_preserves_local_state() {
    let (_d, p, _) = pair();
    fetch_remote(&p, &Default::default()).unwrap();
    git(
        &p,
        &["remote", "set-url", "origin", "file:///nonexistent-vwt-g6a"],
    );
    let state = || {
        (
            head(&p),
            fs::read(p.join(".git/index")).unwrap(),
            fs::read(p.join("a")).unwrap(),
            serde_json::to_value(family(&p).read().unwrap()).unwrap(),
        )
    };
    let before = state();
    assert!(fetch_remote(&p, &Default::default()).is_err());
    assert!(pull_remote(&p, &Default::default()).is_err());
    assert_eq!(before, state());
    assert!(git(&p, &["for-each-ref", "refs/vwt/tmp-fetch"]).is_empty());
}

#[test]
fn new_branch_preview_and_fast_forward_pull() {
    let (_d, p, q) = pair();
    git(&p, &["switch", "-c", "fresh"]);
    let before = snapshot(&p);
    let v = preview_push(&p, &Default::default()).unwrap();
    assert_eq!(v.expected_remote_oid, None);
    assert_eq!((v.ahead, v.behind), (1, 0));
    assert!(before == snapshot(&p));
    git(&p, &["switch", "main"]);
    let target = advance(&q, "a", "advanced");
    let h = pull_remote(&p, &Default::default()).unwrap();
    assert!(h.fast_forward);
    assert_eq!(head(&p), target);
    let again = pull_remote(&p, &Default::default()).unwrap();
    assert!(again.already_up_to_date && again.backup_ref.is_none());
}
