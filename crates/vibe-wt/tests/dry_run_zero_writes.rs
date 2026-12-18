#![cfg(unix)]
use clap::Parser;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::tempdir;
use vibe_wt::{ops_dry_run::*, *};
fn snapshot_tree(root: &Path) -> (BTreeSet<PathBuf>, BTreeMap<PathBuf, Vec<u8>>) {
    let (mut dirs, mut files) = (BTreeSet::new(), BTreeMap::new());
    for entry in fs::read_dir(root).unwrap() {
        let p = entry.unwrap().path();
        if p.is_symlink() {
            files.insert(
                p.clone(),
                fs::read_link(p)
                    .unwrap()
                    .as_os_str()
                    .as_encoded_bytes()
                    .to_vec(),
            );
        } else if p.is_dir() {
            let (d, f) = snapshot_tree(&p);
            dirs.insert(p);
            dirs.extend(d);
            files.extend(f);
        } else {
            files.insert(p.clone(), fs::read(p).unwrap());
        }
    }
    (dirs, files)
}
#[test]
fn direct() {
    let Ok(op) = env::var("PREVIEW_API") else {
        return;
    };
    let p = env::current_dir().unwrap();
    let e = WtEnv {
        offline: false,
        ..WtEnv::empty()
    };
    match op.as_str() {
        "switch" => assert!(
            preview_switch(
                &p,
                &e,
                &SwitchOptions {
                    target: "feat/new".into(),
                    create: true,
                    ..Default::default()
                }
            )
            .unwrap()
            .would_create_branch
        ),
        "merge" => assert!(
            preview_merge(&p, &e, &Default::default())
                .unwrap()
                .fast_forward_ready
        ),
        _ => {
            let alias = p.parent().unwrap().join("alias");
            let e = WtEnv {
                pwd: Some(alias.join("wt")),
                ..e
            };
            assert_eq!(
                preview_remove(&p, &e, &Default::default(), None)
                    .unwrap()
                    .cd_path,
                Some(alias.join("repo"))
            );
        }
    }
}
#[test]
fn switch_dry_run_zero_writes_modes_occupancy_slots_child_and_no_network() {
    exercise(true)
}
#[test]
fn remove_and_merge_dry_run_uninitialized_store_and_full_parity() {
    exercise(false)
}
fn exercise(switch: bool) {
    let (tmp, trace_tmp) = (tempdir().unwrap(), tempdir().unwrap());
    let root = tmp.path();
    let trace = trace_tmp.path();
    let (repo, wt) = (root.join("repo"), root.join("wt"));
    fs::create_dir(&repo).unwrap();
    let git = |dir: &Path, args: &str| {
        assert!(
            Command::new("git")
                .current_dir(dir)
                .args(args.split_whitespace())
                .status()
                .unwrap()
                .success(),
            "{args}"
        )
    };
    let g = |s| git(&repo, s);
    let w = |s| git(&wt, s);
    let put = |p: &Path, n: &str, s: &str| fs::write(p.join(n), s).unwrap();
    g("init -q -b main");
    g("config user.name Test");
    g("config user.email test@example.org");
    put(&repo, "f", "A");
    g("add .");
    g("commit -qm seed");
    g("remote add origin https://127.0.0.1:9/unreachable.git");
    let control = trace.join("control");
    Command::new("git")
        .current_dir(&repo)
        .env("GIT_TRACE2_EVENT", &control)
        .args(["ls-remote", "origin"])
        .output()
        .unwrap();
    assert!(fs::read_to_string(control).unwrap().contains("ls-remote"));
    let hook = trace.join("post-index-fired");
    let check = |dir: &Path, args: &str, error: &str| {
        let before = snapshot_tree(root);
        let log = trace.join(args.replace('/', "_"));
        let mut c = Command::new(env!("CARGO_BIN_EXE_vwt"));
        if let Some(api) = args.strip_prefix("api ") {
            c = Command::new(env::current_exe().unwrap());
            c.env("PREVIEW_API", api).args(["--exact", "direct"]);
        } else {
            if !args.starts_with('-') && error.is_empty() {
                c.arg("--json");
            }
            c.args(args.split_whitespace()).arg("--dry-run");
        }
        let out = c
            .current_dir(dir)
            .env("XDG_CONFIG_HOME", root.join("xdg"))
            .env("VWT_DIRECTIVE_CD_FILE", root.join("cd"))
            .env("GIT_TRACE2_EVENT", &log)
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success() == error.is_empty() && err.contains(error),
            "{args}: {err} {}",
            String::from_utf8_lossy(&out.stdout)
        );
        assert!(
            before == snapshot_tree(root) && !hook.exists(),
            "writes: {args}"
        );
        if error.is_empty() {
            let t = fs::read_to_string(log).unwrap();
            assert!(t.contains("cmd_name") && !t.contains("ls-remote") && !t.contains("\"fetch\""));
        }
        serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|_| serde_json::Value::from(String::from_utf8(out.stdout).unwrap()))
    };
    let r = |s| check(&repo, s, "");
    let j = |s| check(&wt, s, "");
    let bad = |s, e| {
        check(&wt, s, e);
    };
    let host = |dir: &Path, op: &str| {
        let before = snapshot_tree(root);
        let cli = WtCli::parse_from(["vwt", "-C", dir.to_str().unwrap(), op, "--dry-run"]);
        let mut cli = cli;
        if let WtCommand::Switch(c) = &mut cli.command {
            c.target = Some("main".into());
        }
        HostHooks {
            on_removed: Some(&|_, _| panic!()),
            ..Default::default()
        }
        .run_with_ready(cli, &WtEnv::empty(), &|_, _, _, _| panic!())
        .unwrap();
        assert!(before == snapshot_tree(root));
    };
    let install = || {
        let n = ".git/hooks/post-index-change";
        put(
            &repo,
            n,
            &format!("#!/bin/sh\ntouch '{}'\n", hook.display()),
        );
        fs::set_permissions(repo.join(n), fs::Permissions::from_mode(0o755)).unwrap();
    };
    if switch {
        put(
            &repo,
            ".vwt.toml",
            "worktree_path_template='../repo.{slot}'\n[[hydrate]]\npath='local'\nmode='copy'",
        );
        put(&repo, "local", "x");
        let a = r("switch -c feat/new");
        assert_eq!(a["slot"], 1);
        assert_eq!(a["would_create_worktree"], true);
        assert_eq!(a["would_create_branch"], true);
        assert_eq!(a["hydrated_entries"][0], "local");
        r("api switch");
        host(&repo, "switch");
        assert_eq!(r("switch main")["would_create_worktree"], false);
        check(&repo, "switch -c main", "already checked out");
        assert!(
            r("--plain switch -c feat/new")
                .as_str()
                .unwrap()
                .contains("Would create and switch to")
        );
        assert_eq!(r("-q switch -c feat/new"), "");
        check(&repo, "switch -c x --base=-bad", "must not start");
        check(&repo, "switch -c x --base deadbeef", "unknown base");
        g("branch unattached");
        let u = r("switch -c unattached");
        assert_eq!(u["would_create_branch"], false);
        assert_eq!(u["would_create_worktree"], true);
        SlotAllocator::new(&repo.join(".git"), "repo", 10)
            .allocate(&root.join("gone"), "gone", false, &[])
            .unwrap();
        let a = r("switch -c feat/new");
        assert_eq!(a["slot"], 1);
        assert!(a["target_path"].as_str().unwrap().ends_with("repo.1"));
        install();
        g("add local");
        fs::remove_file(&hook).unwrap();
        put(&repo, "local", "dirty");
        assert_eq!(
            r("switch --child child-preview")["hydrated_entries"],
            serde_json::json!([])
        );
        return;
    }
    symlink(root, root.join("alias")).unwrap();
    g("worktree add -qb feat/dirty-one ../wt");
    assert!(!repo.join(".git/vwt").exists());
    for op in ["api remove", "api merge"] {
        j(op);
    }
    host(&wt, "remove");
    for op in ["remove", "remove -D"] {
        assert_eq!(j(op)["would_delete_branch"], true);
    }
    let sync = "target_worktree_to_sync";
    let verified = "target_sync_overlap_verified";
    let squash = "merge --squash";
    let a = j("merge");
    assert!(a[sync].is_null());
    assert_eq!(a[verified], true);
    let a = j(squash);
    assert!(a[sync].is_string());
    assert_eq!(
        a["would_create_backup_ref"],
        "refs/vwt/backup/feat%2Fdirty-one/dry-run"
    );
    assert_eq!(a[verified], true);
    g("worktree add --force ../second feat/dirty-one");
    assert_eq!(j("remove --keep-branch")["would_delete_branch"], false);
    bad("remove -D", "branch-delete");
    bad("remove", "branch-delete");
    bad("remove --recursive", "branch-delete");
    g("worktree remove ../second");
    put(&wt, "f", "B");
    bad("remove", "has uncommitted changes");
    assert_eq!(
        j("remove --force")["would_create_backup_ref"],
        "refs/vwt/backup/feat%2Fdirty-one/dry-run"
    );
    w("restore f");
    put(&repo, "other", "t");
    g("add other");
    g("commit -qm target");
    // A source already contained in the target needs no advance.
    let plan = j("merge --keep");
    assert_eq!(plan["fast_forward_ready"], false);
    assert!(plan[sync].is_null());
    let execute = |args: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_vwt"))
            .current_dir(&wt)
            .env("XDG_CONFIG_HOME", root.join("xdg"))
            .args(["--json", "--offline"])
            .args(args.split_whitespace())
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    let receipt = execute("merge --keep");
    assert_eq!(receipt["no_changes"], true);
    assert_eq!(receipt["new_target_oid"], plan["target_oid"]);
    let a = j("merge --rebase");
    assert!(a[sync].is_null());
    assert_eq!(a[verified], true);
    put(&repo, "other", "edit");
    put(&wt, "f", "B");
    w("commit -qam source");
    let a = j("merge --rebase");
    assert!(a[sync].is_string());
    assert_eq!(a[verified], false);
    g("restore other");
    // Truly divergent tips still require explicit rebase.
    bad("merge", "fast-forwardable");
    let plan = j("merge --rebase --keep");
    assert_eq!(plan["fast_forward_ready"], false);
    assert_eq!(plan["would_rebase"], true);
    let receipt = execute("merge --rebase --keep");
    assert_eq!(receipt["rebased"], plan["would_rebase"]);
    assert_eq!(receipt["old_target_oid"], plan["target_oid"]);
    assert_eq!(receipt["target_worktree_synced"], plan[sync]);
    assert_eq!(
        receipt["worktree_removed"],
        plan["would_remove_source_worktree"]
    );
    assert_eq!(fs::read(repo.join("f")).unwrap(), b"B");
    w("switch -c feat/squash-me main");
    put(&wt, "f", "A");
    w("commit -qam advance");
    assert_eq!(j("merge")["fast_forward_ready"], true);
    install();
    put(&repo, "f", "edit");
    put(&wt, "f", "C");
    bad(squash, "overlapping");
    put(&wt, "f", "B");
    assert_eq!(j(squash)[verified], true);
}
