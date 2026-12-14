use std::{fs, path::Path, process::Command};

fn git(p: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(p)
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

fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = &tmp.path().join("root");
    fs::create_dir(root).unwrap();
    git(root, &["init", "-qb", "main"]);
    git(root, &["config", "user.name", "Tester"]);
    git(root, &["config", "user.email", "tester@example.invalid"]);
    fs::write(root.join("notes.txt"), "base").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    tmp
}

#[test]
fn family_and_list_report_real_port_slot_and_primary_virtual_slot_zero() {
    let tmp = fixture();
    let root = &tmp.path().join("root");
    let list = vibe_wt::run_list(root, &vibe_wt::WtEnv::empty(), false).unwrap();
    assert_eq!(list.worktrees[0].slot, vibe_wt::Tri::Known(0));
    assert_eq!(json(root, &["--json", "list"])["worktrees"][0]["slot"], 0);
    assert_eq!(rows(root)[0]["slot"], 0);
    assert_eq!(vwt(root, &["eval", "{{ slot }}:{{ port_offset }}"]), "0:0");
    assert_eq!(switch_plan(root, "@").slot, Some(0));
    let cmd = python(
        "import os,sys,json; assert os.environ['VWT_SLOT']==os.environ['VWT_PORT_OFFSET']=='0' and json.load(sys.stdin)['slot']==0",
    );
    assert!(run_for_each(root, &WtEnv::empty(), &cmd).unwrap().results[0].success);
    for (name, id, slot) in [("wt_a", "wt1", 1), ("wt_b", "wt2", 2), ("wt_c", "wt3", 1)] {
        if name == "wt_c" {
            vwt(root, &["remove", "wt_a", "--foreground"]);
        }
        let p = create(root, name, false);
        let row = row_at(root, &p);
        assert_eq!(row["id"], id);
        assert_eq!(row["slot"], slot);
    }
    let raw = link(root, "wt_raw");
    let row = row_at(root, &raw);
    assert!(row["slot"].is_null());
    assert!(
        vwt(root, &["family", "--flat"])
            .lines()
            .any(|l| l.contains("slot=- ") && l.ends_with("wt_raw"))
    );
    let bare = &tmp.path().join(".bare");
    git(root, &["clone", "--bare", ".", bare.to_str().unwrap()]);
    let first = link(bare, "first");
    let list = run_list(&first, &WtEnv::empty(), false).unwrap();
    assert_eq!(
        list.worktrees
            .iter()
            .find(|w| w.path == first)
            .unwrap()
            .slot,
        Tri::Null
    );
    assert_eq!(
        vwt(
            &first,
            &["eval", "{{ primary_worktree_path | default('NONE') }}"]
        ),
        "NONE"
    );
}
use serde_json::Value;
use std::{path::PathBuf, process::Output, time::Duration};
use vibe_wt::{
    ops_dry_run::{preview_remove, preview_switch},
    *,
};
fn call(p: &Path, args: &[&str]) -> Output {
    let home = p.parent().unwrap().join("home");
    fs::create_dir_all(&home).unwrap();
    Command::new(env!("CARGO_BIN_EXE_vwt"))
        .current_dir(p)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", &home)
        .args(args)
        .output()
        .unwrap()
}
fn vwt(p: &Path, args: &[&str]) -> String {
    let out = call(p, args);
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn json(p: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&vwt(p, args)).unwrap()
}
fn rows(p: &Path) -> Vec<Value> {
    vwt(p, &["family", "--format", "json"])
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}
fn row_at(p: &Path, wt: &Path) -> Value {
    rows(p)
        .into_iter()
        .find(|r| r["path"] == wt.to_str().unwrap())
        .unwrap()
}
fn link(root: &Path, name: &str) -> PathBuf {
    let p = root.parent().unwrap().join(name);
    git(root, &["worktree", "add", "-qb", name, p.to_str().unwrap()]);
    p
}
fn create(root: &Path, name: &str, child: bool) -> PathBuf {
    let flag = if child { "--child" } else { "-c" };
    let r = json(root, &["--json", "switch", flag, name, "--no-cd"]);
    PathBuf::from(r["target_path"].as_str().unwrap())
}
fn switch_plan(root: &Path, name: &str) -> ops_dry_run::SwitchDryRunReport {
    preview_switch(
        root,
        &WtEnv::empty(),
        &SwitchOptions {
            target: name.into(),
            ..Default::default()
        },
    )
    .unwrap()
}
fn commit(p: &Path, file: &str) {
    fs::write(p.join(file), "feature").unwrap();
    git(p, &["add", "-A"]);
    git(p, &["commit", "-qm", file]);
}
fn target(name: &str) -> AdvanceOptions {
    AdvanceOptions {
        target: Some(name.into()),
        ..Default::default()
    }
}
fn oid(p: &Path, r: &str) -> String {
    git(p, &["rev-parse", r])
}
fn index(p: &Path) -> Vec<u8> {
    fs::read(p.join(git(p, &["rev-parse", "--git-path", "index"]))).unwrap()
}
fn collisions(root: &Path) {
    let hints = |msg: &str| {
        for hint in ["id:wt1", "branch:wt1", "path:wt1"] {
            assert!(msg.contains(hint), "{msg}")
        }
    };
    for args in [
        "remove wt1 --dry-run",
        "switch wt1 --dry-run",
        "--json step diff wt1 --dry-run",
        "--json step diff wt1",
    ] {
        let out = call(root, &args.split_whitespace().collect::<Vec<_>>());
        assert!(!out.status.success(), "{args}");
        hints(&format!("{out:?}"));
    }
    hints(
        &preview_advance(root, &WtEnv::empty(), &target("wt1"))
            .unwrap_err()
            .to_string(),
    );
    assert_eq!(switch_plan(root, "id:wt1").branch.as_deref(), Some("alpha"));
}
#[test]
fn selectors_resolve_at_prefixes_and_bare_node_ids_with_collision_disambiguation_and_zero_preview_writes()
 {
    let tmp = fixture();
    let root = &tmp.path().join("root");
    let env = &WtEnv::empty();
    let alpha = create(root, "alpha", false);
    commit(root, "main_ahead.txt");
    let main_oid = oid(root, "main");
    let alpha_oid = oid(root, "alpha");
    let logs = || {
        ["commands.jsonl", "commands.jsonl.old"]
            .map(|n| fs::read(root.join(".git/vwt/logs").join(n)).ok())
    };
    let before = logs();
    let dry = json(root, &["--json", "step", "diff", "wt1", "--dry-run"]);
    assert_eq!(logs(), before);
    assert_eq!(dry["dry_run"], true);
    assert_eq!(dry["base"], alpha_oid);
    assert_eq!(dry["source"], main_oid);
    let live = json(root, &["--json", "step", "diff", "wt1"]);
    assert!(live["diff"].as_str().unwrap().contains("main_ahead.txt"));
    for name in ["wt1", "wt1/"] {
        assert_eq!(
            json(root, &["--json", "switch", name, "--no-cd"])["branch"],
            "alpha"
        );
    }
    assert_eq!(
        switch_plan(root, &format!("path:{}", alpha.display())).target_path,
        alpha
    );
    vwt(root, &["remove", "wt1", "--dry-run"]);
    assert_eq!(
        preview_advance(root, env, &target("wt1"))
            .unwrap()
            .target_branch,
        "alpha"
    );
    fs::create_dir(root.join("wt1")).unwrap();
    collisions(root);
    fs::remove_dir(root.join("wt1")).unwrap();
    git(root, &["branch", "wt1"]);
    collisions(root);
    vwt(root, &["switch", "branch:wt1", "--no-cd"]);
    assert_eq!(
        row_at(root, &switch_plan(root, "branch:wt1").target_path)["id"],
        "wt2"
    );
    assert_eq!(json(root, &["--json", "step", "diff", "@"])["diff"], "");
    git(root, &["branch", "--set-upstream-to=alpha", "main"]);
    for name in ["@{u}", "main@{u}"] {
        assert_eq!(
            json(root, &["--json", "step", "diff", name])["base"],
            alpha_oid
        );
    }
    let alias = fixture();
    let p = &alias.path().join("root");
    let wt = create(p, "wt1", false);
    let repo = RepoContext::discover(p).unwrap();
    let resolve = |q| resolve_worktree_selector(&repo, p, Some(q));
    let reason = resolve("wt1").unwrap_err().to_string();
    for hint in ["id:wt1", "branch:wt1", "path:wt1"] {
        assert!(reason.contains(hint));
    }
    for q in ["id:wt1", "branch:wt1"] {
        assert_eq!(resolve(q).unwrap().path, wt);
    }
    for q in ["", "id:", "branch:", "path:"] {
        assert!(matches!(resolve(q), Err(WtError::InvalidInput { .. })));
    }
    let fresh = fixture();
    let p = &fresh.path().join("root");
    let topic = link(p, "topic");
    for path in [p, &topic] {
        fs::File::options()
            .write(true)
            .open(path.join("notes.txt"))
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + Duration::from_secs(12345))
            .unwrap();
    }
    let common = p.join(".git");
    let snapshot = || {
        assert!(!common.join("vwt").exists());
        [index(p), index(&topic)]
    };
    let before = snapshot();
    assert!(
        family::overlay_live_inventory(&family::FamilyStore::new(&common))
            .unwrap()
            .nodes
            .contains_key("wt1")
    );
    let opts = RemoveOptions {
        target: Some("wt1".into()),
        ..Default::default()
    };
    assert_eq!(
        preview_remove(p, env, &opts, None).unwrap().worktree_path,
        topic
    );
    assert_eq!(switch_plan(p, "wt1").target_path, topic);
    for name in ["@", "id:wt1"] {
        preview_advance(p, env, &target(name)).unwrap();
    }
    assert_eq!(snapshot(), before);
}
fn snapshot(p: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut entries = vec![];
    for entry in fs::read_dir(p).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            entries.extend(snapshot(&path));
        } else {
            entries.push((path.clone(), fs::read(path).unwrap()));
        }
    }
    entries.sort();
    entries
}
fn append_exclude(common: &Path, rule: &str) {
    use std::io::Write;
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(common.join("info/exclude"))
        .unwrap()
        .write_all(rule.as_bytes())
        .unwrap();
}
fn blocked(root: &Path, source: &Path) {
    let backups = || git(root, &["for-each-ref", "refs/vwt/backup"]);
    let before = backups();
    let old = oid(root, "main");
    for action in [preview_advance, run_advance] {
        let result = action(source, &WtEnv::empty(), &target("main"));
        assert!(
            matches!(result, Err(WtError::MergePrecondition { .. })),
            "{result:?}"
        );
        assert_eq!(oid(root, "main"), old);
        assert_eq!(backups(), before);
    }
}
#[test]
fn advance_fast_forwards_open_checked_out_target_worktree_honors_family_parent_leases_and_protects_ignored_obstructions()
 {
    let tmp = fixture();
    let root = &tmp.path().join("root");
    let common = &root.join(".git");
    let env = &WtEnv::empty();
    let opts = &AdvanceOptions::default();
    let parent = &create(root, "parent-feat", false);
    let child = &create(parent, "child-feat", true);
    fs::write(root.join("notes.txt"), "dirty").unwrap();
    commit(child, "feature.txt");
    let old = oid(root, "main");
    let feature = oid(child, "HEAD");
    let state = || (snapshot(&common.join("vwt")), index(child), index(parent));
    let before = state();
    assert_eq!(
        preview_advance(child, env, opts).unwrap().target_branch,
        "parent-feat"
    );
    assert_eq!(before, state());
    for p in [child, parent] {
        let _lease = lease::acquire_agent_lease(common, p, None, "tester").unwrap();
        for action in [preview_advance, run_advance] {
            assert!(matches!(
                action(child, env, opts),
                Err(WtError::WorktreeLeased { .. })
            ));
        }
    }
    {
        let _guard = lease::acquire_mutation_lease_guard(common, parent, "wait").unwrap();
        assert!(matches!(
            preview_advance(child, env, opts),
            Err(WtError::WorktreeLeased { .. })
        ));
    }
    let stale = AdvanceOptions {
        expected_target_oid: Some("0".repeat(40)),
        ..Default::default()
    };
    assert!(matches!(
        run_advance(child, env, &stale),
        Err(WtError::MergePrecondition { .. })
    ));
    let r = run_advance(child, env, opts).unwrap();
    assert_eq!(r.target_worktree_synced.as_ref(), Some(parent));
    assert_eq!(oid(root, "parent-feat"), feature);
    assert_eq!(fs::read(parent.join("feature.txt")).unwrap(), b"feature");
    assert!(child.exists());
    let backup = r.backup_ref.unwrap();
    assert!(backup.starts_with("refs/vwt/backup/"));
    assert_eq!(oid(root, &backup), old);
    let out = call(parent, &["step", "push", "main"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("checked out"));
    let main = &target("main");
    commit(parent, "notes.txt");
    assert!(
        matches!(run_advance(parent,env,main),Err(WtError::MergePrecondition{reason}) if reason.contains("overlapping"))
    );
    assert_eq!(oid(root, "main"), old);
    git(
        parent,
        &[
            "restore",
            "--source",
            &feature,
            "--staged",
            "--worktree",
            "notes.txt",
        ],
    );
    git(parent, &["commit", "-qm", "restore notes"]);
    commit(parent, "conflict_entry");
    append_exclude(common, "\nconflict_entry/\n");
    let dir = root.join("conflict_entry");
    fs::create_dir(&dir).unwrap();
    let blocker = dir.join("blocker.bin");
    fs::write(&blocker, "ignored").unwrap();
    blocked(root, parent);
    assert_eq!(fs::read(&blocker).unwrap(), b"ignored");
    assert_eq!(fs::read(root.join("notes.txt")).unwrap(), b"dirty");
    fs::remove_dir_all(&dir).unwrap();
    run_advance(parent, env, main).unwrap();
    assert_eq!(oid(root, "main"), oid(parent, "HEAD"));
    for f in ["feature.txt", "conflict_entry"] {
        assert_eq!(fs::read(root.join(f)).unwrap(), b"feature");
    }
    assert_eq!(fs::read(root.join("notes.txt")).unwrap(), b"dirty");
}
#[test]
fn obstruction_refuses_tracked_symlink_to_tree_and_ignored_descendant_in_tracked_tree() {
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let tmp = fixture();
        let root = &tmp.path().join("root");
        let outside = tmp.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("child.txt"), "outside").unwrap();
        symlink(&outside, root.join("ext")).unwrap();
        symlink("loop_link", root.join("loop_link")).unwrap();
        git(root, &["add", "ext", "loop_link"]);
        git(root, &["commit", "-qm", "links"]);
        let sym = link(root, "sym-branch");
        for name in ["loop_link", "ext"] {
            let p = sym.join(name);
            fs::remove_file(&p).unwrap();
            fs::create_dir(&p).unwrap();
            fs::write(p.join("child.txt"), "new").unwrap();
            git(&sym, &["add", "-A"]);
            git(&sym, &["commit", "-qm", name]);
            blocked(root, &sym);
            assert!(root.join(name).symlink_metadata().unwrap().is_symlink());
        }
        assert!(root.join("ext").symlink_metadata().unwrap().is_symlink());
        assert_eq!(fs::read(outside.join("child.txt")).unwrap(), b"outside");
    }
    let tmp = fixture();
    let root = &tmp.path().join("root");
    fs::create_dir(root.join("tracked_dir")).unwrap();
    commit(root, "tracked_dir/old.txt");
    append_exclude(&root.join(".git"), "\n*.local\n");
    let secret = root.join("tracked_dir/.env.local");
    fs::write(&secret, "local").unwrap();
    let wt = link(root, "dir-to-file");
    fs::remove_dir_all(wt.join("tracked_dir")).unwrap();
    commit(&wt, "tracked_dir");
    blocked(root, &wt);
    assert_eq!(fs::read(secret).unwrap(), b"local");
}
fn python(code: &str) -> Vec<String> {
    vec!["python3".into(), "-c".into(), code.into()]
}
fn capture(root: &Path, code: &str) -> ForEachEntryResult {
    run_for_each_with_capture(root, &WtEnv::empty(), &python(code), true, true)
        .unwrap()
        .results
        .remove(0)
}
#[test]
fn for_each_capture_drains_large_stderr_first_without_deadlock_and_truncates_clean_utf8_at_256k() {
    let tmp = fixture();
    let root = tmp.path().join("root");
    let p = root.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        tx.send(capture(&p,"import sys; sys.stderr.buffer.write(b'E'*524288); sys.stderr.buffer.flush(); _ = sys.stdin.buffer.read(); sys.stdout.buffer.write(b'O'*300000); sys.stdout.buffer.flush()")).unwrap()
    });
    let r = rx.recv_timeout(Duration::from_secs(10)).unwrap();
    worker.join().unwrap();
    assert!(r.success && r.stdout_truncated && r.stderr_truncated);
    assert_eq!(r.stderr.unwrap().len(), 256 * 1024);
    assert_eq!(r.stdout.unwrap().len(), 256 * 1024);
    let r = capture(
        &root,
        r#"import sys; sys.stdout.buffer.write(b'a'*262143 + ('\U0001f980'*100).encode('utf-8'))"#,
    );
    assert!(r.success && r.stdout_truncated);
    let out = r.stdout.unwrap();
    assert_eq!(out.len(), 262143);
    assert!(!out.contains('\u{FFFD}'));
    let r = capture(
        &root,
        r#"import sys; sys.stdout.buffer.write(b'\xff'*100000)"#,
    );
    assert!(r.success && r.stdout_truncated);
    assert_eq!(r.stdout.unwrap().len(), 262143);
}
