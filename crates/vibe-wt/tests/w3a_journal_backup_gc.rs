#![deny(unsafe_code)]
use clap::Parser;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, UNIX_EPOCH},
};
use vibe_wt::{
    display::DisplayPolicy,
    ops_journal::{backup_refs::*, *},
    ops_promote::promote,
    *,
};
fn git(p: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(p)
        .env("GIT_COMMITTER_DATE", "2020-01-01T00:00:00Z")
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?} {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn commit(p: &Path, file: &str, text: &str) -> String {
    fs::write(p.join(file), text).unwrap();
    git(p, &["add", file]);
    git(p, &["commit", "-m", text]);
    git(p, &["rev-parse", "HEAD"])
}
fn fixture() -> (tempfile::TempDir, PathBuf, WtEnv, RepoContext) {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().canonicalize().unwrap().join("repo");
    fs::create_dir(&p).unwrap();
    git(&p, &["init", "-b", "main"]);
    git(&p, &["config", "user.name", "Tester"]);
    git(&p, &["config", "user.email", "t@e.st"]);
    commit(&p, "base", "base");
    let home = p.with_file_name("home");
    fs::create_dir_all(home.join("vwt")).unwrap();
    let mut env = WtEnv::empty();
    env.home = Some(home.clone());
    env.xdg_config_home = Some(home);
    env.offline = true;
    let repo = RepoContext::discover(&p).unwrap();
    (tmp, p, env, repo)
}
fn snapshot(p: &Path) -> BTreeMap<PathBuf, (std::time::SystemTime, Vec<u8>)> {
    let mut map = BTreeMap::new();
    for e in fs::read_dir(p).unwrap() {
        let path = e.unwrap().path();
        let m = path.metadata().unwrap();
        let bytes = if m.is_dir() {
            map.extend(snapshot(&path));
            vec![]
        } else {
            fs::read(&path).unwrap()
        };
        map.insert(path, (m.modified().unwrap(), bytes));
    }
    map
}
fn step_run(p: &Path, args: &[&str]) -> WtResult<Value> {
    let cli =
        WtCli::try_parse_from(["vwt", "step"].into_iter().chain(args.iter().copied())).unwrap();
    let WtCommand::Step(a) = cli.command else {
        unreachable!()
    };
    step::run(p, &a.action, DisplayPolicy::Json)
}
fn linked(p: &Path) -> PathBuf {
    let q = p.with_file_name("topic");
    git(p, &["worktree", "add", "-b", "feat/a", q.to_str().unwrap()]);
    q
}
fn pending(c: &Path) {
    let path = c.join("vwt/journal/promote.json");
    let mut j: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(j["phase"], "done");
    j["phase"] = json!("switch-b");
    fs::write(path, j.to_string()).unwrap()
}
#[test]
fn journal_records_squash_rebase_advance_and_swap_with_zero_write_dry_runs() {
    let (_tmp, p, env, repo) = fixture();
    let c = &repo.git_common_dir;
    let q = linked(&p);
    assert_eq!(
        serde_json::from_str::<JournalVerb>("\"move\"").unwrap(),
        JournalVerb::Relocate
    );
    let rows = || list_entries(c).unwrap();
    let swap = |dry| promote(&repo, &p, &q, dry, Duration::ZERO).unwrap();
    let opts = |b: &str| AdvanceOptions {
        target: Some(b.into()),
        ..Default::default()
    };
    let advance = |b: &str| run_advance(&q, &env, &opts(b)).unwrap();
    let step = |verb| step_run(&q, &[verb, "main"]).unwrap();
    assert!(advance("main").undo_id.is_none());
    commit(&q, "topic", "first");
    assert!(step("squash")["undo_id"].is_null());
    assert!(step("rebase")["undo_id"].is_null());
    assert!(rows().is_empty());
    let first = commit(&q, "topic", "second");
    let before = snapshot(c);
    preview_advance(&q, &env, &opts("main")).unwrap();
    swap(true);
    gc_expired_history(&repo, 0, true).unwrap();
    list_all_backup_refs(&repo).unwrap();
    step_run(&q, &["squash", "main", "--dry-run"]).unwrap();
    assert!(before == snapshot(c));
    let sq = step("squash");
    let old = commit(&p, "base", "updated");
    git(&p, &["branch", "release", "main"]);
    let before = snapshot(c);
    step_run(&q, &["rebase", "main", "--dry-run"]).unwrap();
    assert!(before == snapshot(c));
    let rb = step("rebase");
    let new = git(&q, &["rev-parse", "HEAD"]);
    let main = advance("main");
    let release = advance("release");
    let other = commit(&q, "topic", "third");
    let sw = swap(false);
    let all = rows();
    assert_eq!(all.len(), 5);
    for e in &all {
        assert_eq!(e.schema, 1);
        assert!(e.undoable && e.created_at_ms > 0 && !e.summary.is_empty());
        assert_eq!(
            e.backup_refs.len(),
            if e.verb == JournalVerb::Swap { 2 } else { 1 }
        );
    }
    for (e, verb, result, prior) in [
        (&all[0], JournalVerb::Squash, &sq, first.as_str()),
        (
            &all[1],
            JournalVerb::Rebase,
            &rb,
            sq["new"].as_str().unwrap(),
        ),
    ] {
        assert_eq!(e.verb, verb);
        assert_eq!(e.op_id, result["undo_id"]);
        assert_eq!(e.before_oid.as_deref(), Some(prior));
        assert_eq!(e.after_oid.as_deref(), result["new"].as_str());
        assert_eq!(e.backup_refs[0], result["backup"]);
        assert_eq!(git(&p, &["rev-parse", &e.backup_refs[0]]), prior);
    }
    for (e, b, r, path) in [
        (&all[2], "main", main, Some(&p)),
        (&all[3], "release", release, None),
    ] {
        assert_eq!(e.verb, JournalVerb::Advance);
        assert_eq!(Some(&e.op_id), r.undo_id.as_ref());
        assert_eq!(e.target_branch.as_deref(), Some(b));
        assert_eq!(e.before_oid.as_ref(), Some(&new));
        assert_eq!(e.after_oid, e.before_oid);
        assert_eq!(e.target_before_oid.as_ref(), Some(&old));
        assert_eq!(e.target_after_oid, e.after_oid);
        assert_eq!(e.target_worktree_path.as_ref(), path);
        assert_eq!(r.backup_ref.as_ref(), e.backup_refs.first());
    }
    for e in &all[..4] {
        assert_eq!(e.branch.as_deref(), Some("feat/a"));
        assert_eq!(e.worktree_path.as_ref(), Some(&q));
        if e.verb != JournalVerb::Advance {
            assert_eq!(e.target_branch.as_deref(), Some("main"));
        }
    }
    let e = &all[4];
    assert_eq!(e.verb, JournalVerb::Swap);
    assert_eq!(e.op_id, sw["undo_id"]);
    assert_eq!(e.worktree_path.as_ref(), Some(&p));
    assert_eq!(e.swap_other_path.as_ref(), Some(&q));
    assert_eq!(e.branch.as_deref(), Some("main"));
    assert_eq!(e.swap_other_branch.as_deref(), Some("feat/a"));
    assert_eq!(e.before_oid.as_ref(), Some(&new));
    assert_eq!(e.after_oid.as_ref(), Some(&other));
    assert_eq!(e.swap_other_oid, e.after_oid);
    assert_eq!(
        e.idempotency_key,
        Some(format!("promote:{}", sw["id"].as_str().unwrap()))
    );
    pending(c);
    gc_expired_history(&repo, 3600, false).unwrap();
    assert_eq!(swap(false)["undo_id"], e.op_id);
    assert_eq!(rows(), all);
    let mut bad = e.clone();
    bad.op_id = next_op_id();
    bad.branch = None;
    assert!(append_entry(c, &bad).is_err());
    swap(false);
    assert_eq!(rows().len(), 6);
    commit(&p, "base", "left");
    commit(&q, "base", "right");
    assert!(step_run(&q, &["rebase", "main"]).is_err());
    git(&q, &["rebase", "--abort"]);
    assert_eq!(rows().len(), 6);
    let (_iso, p, _, repo) = fixture();
    let q = linked(&p);
    let c = &repo.git_common_dir;
    let run = || promote(&repo, &p, &q, false, Duration::ZERO).unwrap();
    run();
    pending(c);
    let saved = list_entries(c).unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(
        gc_expired_history(&repo, 0, false)
            .unwrap()
            .protected_active_refs,
        4
    );
    assert_eq!(list_entries(c).unwrap(), saved);
    for name in &saved[0].backup_refs {
        git(&p, &["update-ref", "-d", name]);
    }
    assert_eq!(run()["undo_id"], saved[0].op_id);
    assert_eq!(list_all_backup_refs(&repo).unwrap().len(), 4);
}
#[test]
fn user_only_undo_history_ignores_repo_vwt_toml_and_preserves_fresh_symbolic_malformed_and_noncanonical_backups()
 {
    let (_tmp, p, env, repo) = fixture();
    let c = &repo.git_common_dir;
    let home = env.home.as_ref().unwrap();
    fs::write(home.join("vwt/config.toml"), "[undo]\nhistory = \"7d\"\n").unwrap();
    fs::write(p.join(".vwt.toml"), "[undo]\nhistory = \"0s\"\n").unwrap();
    assert_eq!(
        config::load_user_prefs(&env).unwrap().undo_history_secs,
        7 * 86400
    );
    let oid = git(&p, &["rev-parse", "HEAD"]);
    let zero = "0".repeat(oid.len());
    let create = |name: &str| {
        git(&p, &["update-ref", name, &oid]);
    };
    let logs = c.join("logs/refs/vwt-backup");
    fs::create_dir_all(&logs).unwrap();
    let packed = [
        (
            "matched-log",
            format!("{zero} {oid} Tester <t@e.st> 1577836800 +0000"),
        ),
        (
            "mismatched-log",
            format!("{zero} {zero} Tester <t@e.st> 1577836800 +0000"),
        ),
        ("malformed-hdr", format!("junk {oid} 1 junk")),
        (
            "malformed-ident",
            format!("{zero} {oid} Tester <a> junk <b> 1577836800 +0000"),
        ),
        (
            "malformed-ctrl",
            format!("{zero} {oid} Tester <a>\x0c 1577836800 +0000"),
        ),
    ];
    for (n, h) in packed {
        create(&format!("refs/vwt-backup/packed-{n}"));
        fs::write(logs.join(format!("packed-{n}")), format!("{h}\tbackup\n")).unwrap();
    }
    create("refs/vwt/backups/20200101T000000/non-timestamp-leaf");
    git(&p, &["pack-refs", "--all", "--prune"]);
    let sym = "refs/vwt/backup/feat/20200101T000000.000000000Z-9-9";
    git(&p, &["symbolic-ref", sym, "refs/heads/main"]);
    let keep = "refs/vwt/backup/keep/20200101T000000.000000000Z-1-0";
    let aged = [
        "refs/vwt-backup/aged-flat",
        "refs/vwt/backup/feat/20200101T000000.000000000Z-1-0",
        "refs/vwt/backup/promote/20200101T000000.000000000Z-1-0",
        "refs/vwt/backup/promote/20200101T000000.000000000Z-1/a",
        "refs/vwt/backups/feat/20200101T000000",
        "refs/vwt-backup/packed-matched-log",
    ];
    for name in &aged[..5] {
        create(name)
    }
    for name in [
        keep,
        "refs/vwt-backup/fresh-on-2020-commit",
        "refs/vwt/backup/feat.bad/20200101T000000.000000000Z-1-0",
        "refs/vwt/backup/feat/20200101T000000garbage",
    ] {
        create(name)
    }
    fs::File::open(c.join(aged[0]))
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(1577836800))
        .unwrap();
    let mut row = JournalEntry::new(JournalVerb::Remove, true, "active");
    row.backup_refs.push(keep.into());
    append_entry(c, &row).unwrap();
    let mut old = JournalEntry::new(JournalVerb::Relocate, false, "old");
    old.created_at_ms = 1;
    append_entry(c, &old).unwrap();
    for n in [6, 0] {
        if n == 0 {
            fs::write(
                logs.join("packed-malformed-ctrl"),
                format!("{zero} {oid} Tester <a> 1577836800 +0000\r\n"),
            )
            .unwrap();
        }
        let before = snapshot(c);
        let dry = run_prune(
            &p,
            &env,
            &PruneOptions {
                dry_run: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(before == snapshot(c));
        assert_eq!(dry.expired_backup_refs_pruned, n);
        assert_eq!(dry.expired_journal_entries_pruned, usize::from(n > 0));
        assert!(dry.preserved_unknown_age_backup_refs >= 8);
        let out = Command::new(env!("CARGO_BIN_EXE_vwt"))
            .current_dir(&p)
            .env("HOME", home)
            .env("XDG_CONFIG_HOME", home)
            .args(["--json", "prune"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let live: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(live["expired_backup_refs_pruned"], n, "{live}");
        assert_eq!(list_entries(c).unwrap(), [row.clone()]);
        let refs = list_all_backup_refs(&repo).unwrap();
        assert_eq!(refs.len(), 10);
        assert!(refs.iter().all(|r| !aged.contains(&r.refname.as_str())));
        assert!(refs.iter().any(|r| r.refname == sym && r.is_symbolic));
        for suffix in ["ident", "ctrl"] {
            let name = format!("refs/vwt-backup/packed-malformed-{suffix}");
            assert_eq!(git(&p, &["rev-parse", &name]), oid);
            assert!(
                refs.iter()
                    .any(|r| r.refname == name && r.created_at_epoch_secs.is_none())
            );
        }
    }
}
#[test]
fn corrupted_journal_invalid_pending_promote_and_symlinked_ancestors_block_gc_before_deletion() {
    let (_tmp, p, _, repo) = fixture();
    let c = &repo.git_common_dir;
    let oid = git(&p, &["rev-parse", "HEAD"]);
    let name = create_unified_backup_ref_at_common(c, "feat", &oid).unwrap();
    let mut e = JournalEntry::new(JournalVerb::Relocate, false, "test");
    append_entry(c, &e).unwrap();
    let file = c.join("vwt/ops-journal.jsonl");
    let bytes = fs::read(&file).unwrap();
    assert!(append_entry(c, &e).is_err());
    e.op_id = next_op_id();
    e.schema = 2;
    assert!(append_entry(c, &e).is_err());
    e.schema = 1;
    e.op_id.clear();
    assert!(append_entry(c, &e).is_err());
    assert_eq!(fs::read(&file).unwrap(), bytes);
    let blocked = || {
        let before = fs::read(&file).unwrap();
        assert!(gc_expired_history(&repo, 0, false).is_err());
        assert_eq!(fs::read(&file).unwrap(), before);
        assert_eq!(git(&p, &["rev-parse", &name]), oid);
    };
    fs::write(&file, b"{").unwrap();
    blocked();
    fs::write(&file, bytes).unwrap();
    let dir = c.join("vwt/journal");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("promote.json");
    fs::write(
        &path,
        r#"{"id":"bad","phase":"done","a":{"branch":"a"},"b":{"branch":"b"}}"#,
    )
    .unwrap();
    blocked();
    let ep = |b: &str| json!({"branch":b,"oid":oid,"root":p.join(b),"admin":c.join(b)});
    fs::write(
        &path,
        json!({"id":"20200101T000000.000000000Z-1","phase":"unknown","a":ep("a"),"b":ep("b")})
            .to_string(),
    )
    .unwrap();
    blocked();
    fs::remove_file(path).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        for rel in ["logs/refs/vwt-backup", "refs/vwt-backup"] {
            let path = c.join(rel);
            symlink(&p, &path).unwrap();
            blocked();
            fs::remove_file(path).unwrap();
        }
        let dest = c.join("saved");
        fs::rename(&file, &dest).unwrap();
        symlink(dest, &file).unwrap();
        blocked();
    }
}
