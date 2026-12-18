#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
use vibe_wt::{
    UndoMergeFailpoints as Fault, ops_journal::*, ops_trash::TrashRestoreFailpoint as F, *,
};
fn cmd(p: &Path, args: &[&str], ok: bool) -> String {
    let (exe, args) = if args[0] == "git" {
        ("git", &args[1..])
    } else {
        (env!("CARGO_BIN_EXE_vwt"), args)
    };
    let o = Command::new(exe)
        .env_remove("ORCA_TERMINAL_HANDLE")
        .env("HOME", p.parent().unwrap())
        .env("XDG_CONFIG_HOME", p.parent().unwrap())
        .current_dir(p)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(o.status.success(), ok, "{args:?} {o:?}");
    String::from_utf8(if ok { o.stdout } else { o.stderr })
        .unwrap()
        .trim_end()
        .into()
}
fn run(p: &Path, a: &[&str]) -> String {
    cmd(p, a, true)
}
fn refuse(p: &Path) {
    assert!(!cmd(p, &["undo"], false).is_empty())
}
fn oid(p: &Path, b: &str) -> String {
    run(p, &["git", "rev-parse", b])
}
fn put(p: &Path, n: &str, v: &str) {
    fs::write(p.join(n), v).unwrap()
}
fn add(p: &Path, n: &str, v: &str) {
    put(p, n, v);
    run(p, &["git", "add", "--", n]);
    run(p, &["git", "commit", "-m", v]);
}
fn jsonfile(p: &Path) -> Value {
    serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
}
fn save(p: &Path, v: &Value) {
    fs::write(p, v.to_string()).unwrap()
}
fn rows(m: &Path) -> Vec<JournalEntry> {
    list_entries(&m.join(".git")).unwrap()
}
fn fixture(cross: bool) -> (tempfile::TempDir, tempfile::TempDir, PathBuf, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let u = if cross {
        tempfile::tempdir_in("/dev/shm").unwrap()
    } else {
        tempfile::tempdir_in(t.path()).unwrap()
    };
    let m = t.path().join("main");
    let f = u.path().join("topic");
    run(t.path(), &["git", "init", "-b", "main", "main"]);
    run(&m, &["git", "config", "user.name", "T"]);
    run(&m, &["git", "config", "user.email", "t@example.org"]);
    add(&m, ".gitignore", ".env*\ncache/\n");
    run(
        &m,
        &[
            "switch",
            "-c",
            "topic",
            "--no-cd",
            "--path",
            f.to_str().unwrap(),
        ],
    );
    (t, u, m, f)
}
fn snap(p: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for ent in fs::read_dir(p).unwrap() {
        let f = ent.unwrap().path();
        let data = if f.is_symlink() {
            format!("link:{:?}", fs::read_link(&f).unwrap()).into_bytes()
        } else if f.is_dir() {
            out.extend(snap(&f));
            vec![0]
        } else {
            let mut b = vec![1];
            b.extend(fs::read(&f).unwrap());
            b
        };
        out.insert(f, data);
    }
    out
}
fn footer(p: &Path, mode: &str, a: &[&str]) {
    let mut args = vec![];
    if !mode.is_empty() {
        args.push(mode)
    }
    args.extend_from_slice(a);
    let s = run(p, &args);
    assert_eq!(s.contains("Undo: vwt undo"), mode.is_empty(), "{s}");
    if mode == "--json" {
        assert!(serde_json::from_str::<Value>(&s).unwrap()["undo_id"].is_string())
    }
}
const MODES: [&str; 4] = ["", "--plain", "--quiet", "--json"];
fn fault() -> WtResult<()> {
    Err(WtError::InvalidInput {
        field: "test".into(),
        reason: "stop".into(),
    })
}
fn gc(m: &Path) {
    let repo = RepoContext::discover(m).unwrap();
    let e = rows(m).pop().unwrap();
    gc_expired_history(&repo, 0, false).unwrap();
    assert_eq!(rows(m), [e.clone()]);
    assert!(!e.backup_refs.is_empty());
    for b in e.backup_refs {
        oid(m, &b);
    }
}
#[test]
fn undo_restores_squash_rebase_advance_and_swap_with_footer_modes_preview_snapshots_and_crash_recovery()
 {
    for mode in MODES {
        let (t, _u, m, f) = fixture(false);
        let (m, f) = (&*m, &*f);
        add(f, "feat", "1");
        add(f, "feat", "2");
        let old = oid(f, "HEAD");
        footer(f, mode, &["squash", "main", "-m", "sq"]);
        add(m, "base", "new");
        let base = oid(m, "HEAD");
        footer(f, mode, &["rebase", "main"]);
        footer(f, mode, &["advance", "main"]);
        footer(m, mode, &["swap", "topic"]);
        let before = snap(t.path());
        run(t.path(), &["status"]);
        run(m, &["status"]);
        run(m, &["undo", "--list"]);
        run(m, &["undo", "--dry-run"]);
        assert!(before == snap(t.path()));
        for e in rows(m).iter().rev() {
            run(m, &["undo", &e.op_id]);
        }
        assert_eq!(oid(f, "HEAD"), old);
        assert_eq!(oid(m, "HEAD"), base);
    }
    for phase in ["switch-a", "before-done"] {
        let (_t, _u, m, f) = fixture(false);
        let m = &*m;
        add(&f, "topic", "new");
        run(m, &["swap", "topic"]);
        let mut hit = false;
        let r = run_undo_with_swap_phase_hook(m, &WtEnv::empty(), &Default::default(), |s| {
            if s == phase {
                hit = true;
                fault()
            } else {
                Ok(())
            }
        });
        assert!(hit && r.is_err(), "{r:?}");
        gc(m);
        assert!(
            ops_promote::promote(
                &RepoContext::discover(m).unwrap(),
                m,
                &f,
                false,
                Duration::ZERO
            )
            .is_err()
        );
        run(m, &["undo"]);
        assert_eq!(rows(m).len(), 1);
        assert_eq!(
            jsonfile(&m.join(".git/vwt/journal/promote.json"))["phase"],
            "done"
        );
    }
}
fn ledger(m: &Path) -> (PathBuf, PathBuf) {
    let e = rows(m).pop().unwrap();
    let n = &e.removed_nodes[0];
    let id = n.trash_id.as_ref().unwrap();
    let root = m.join(".git/vwt/trash");
    let p = root.join(format!("ledger/{id}.json"));
    let staged = if jsonfile(&p)["sibling_parent_trash"] == true {
        n.worktree_path
            .with_file_name(".vwt-trash")
            .join(id)
            .join("payload")
    } else {
        root.join(id)
    };
    (p, staged)
}
fn family(m: &Path) -> family::FamilyDocument {
    family::FamilyStore::new(&m.join(".git")).read().unwrap()
}
fn dispose(merge: bool) {
    for (cross, purge) in [(false, false), (true, false), (false, true)] {
        let (_t, _u, m, f) = fixture(cross);
        let (m, f) = (&*m, &*f);
        add(f, "feat", "1");
        let old = oid(f, "HEAD");
        let mut args = if merge {
            vec!["merge", "main"]
        } else {
            vec!["remove", "topic", "-D"]
        };
        if purge {
            args.push("--purge-now")
        }
        run(if merge { f } else { m }, &args);
        let (p, staged) = ledger(m);
        if !purge {
            let original = jsonfile(&p);
            fs::write(&p, "{").unwrap();
            refuse(m);
            for (k, v) in [
                ("branch", "other"),
                ("phase", "restored"),
                ("phase", "done"),
            ] {
                let mut bad = original.clone();
                bad[k] = json!(v);
                save(&p, &bad);
                refuse(m);
            }
            if cross {
                assert_eq!(original["sibling_parent_trash"], true);
                #[cfg(unix)]
                substitute(m, &staged);
                #[cfg(not(unix))]
                let _ = &staged;
            }
            save(&p, &original);
            run(m, &["trash", "empty", "--yes"]);
        }
        assert_eq!(jsonfile(&p)["phase"], "done");
        let report: Value = serde_json::from_str(&run(m, &["--json", "undo"])).unwrap();
        assert_eq!(report["expired_trash_paths"], json!([f]));
        assert_eq!(oid(m, "topic"), old);
    }
}
#[cfg(unix)]
fn substitute(m: &Path, staged: &Path) {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let d = staged.parent().unwrap();
    let tmp = d.with_extension("hidden");
    let mode = |n| fs::set_permissions(d, fs::Permissions::from_mode(n)).unwrap();
    mode(0o755);
    refuse(m);
    mode(0o700);
    fs::rename(d, &tmp).unwrap();
    symlink(&tmp, d).unwrap();
    refuse(m);
    fs::remove_file(d).unwrap();
    fs::rename(tmp, d).unwrap();
}
#[test]
fn undo_restores_single_reparent_and_recursive_subtree_removals_and_expired_trash_branch_fallback()
{
    for mode in MODES {
        let (_t, _u, m, f) = fixture(false);
        let (m, f) = (&*m, &*f);
        let before = family(m);
        for p in [m, f] {
            fs::create_dir_all(p.join("cache")).unwrap();
            put(
                p,
                "cache/CACHEDIR.TAG",
                "Signature: 8a477f597d28d172789f06886806bc55\n",
            );
            put(p, "cache/data", if p == m { "donor" } else { "old" });
        }
        put(m, ".worktreeinclude", "cache/\n");
        put(f, ".env.local", "local");
        footer(m, mode, &["remove", "topic"]);
        let hold = lease::acquire_mutation_lease_guard(&m.join(".git"), f, "test").unwrap();
        let now = Instant::now();
        refuse(m);
        assert!(now.elapsed() <= Duration::from_secs(5));
        drop(hold);
        run(m, &["undo"]);
        assert_eq!(fs::read(f.join(".env.local")).unwrap(), b"local");
        assert_eq!(fs::read(f.join("cache/data")).unwrap(), b"donor");
        assert_eq!(
            family(m).nodes.keys().collect::<Vec<_>>(),
            before.nodes.keys().collect::<Vec<_>>()
        );
        assert_eq!(oid(f, "HEAD"), oid(m, "topic"));
        assert!(f.join(".env.vwt").exists());
    }
    let (t, _u, m, f) = fixture(false);
    let m = &*m;
    let b = t.path().join("b");
    let c = t.path().join("c");
    for (name, path, parent) in [("b", &b, "topic"), ("c", &c, "b")] {
        run(
            m,
            &[
                "switch",
                "-c",
                name,
                "--no-cd",
                "--path",
                path.to_str().unwrap(),
            ],
        );
        run(m, &["family", "reparent", name, "--onto", parent]);
    }
    let edges = || {
        family(m)
            .nodes
            .into_values()
            .map(|n| (n.id, n.parent_id))
            .collect::<Vec<_>>()
    };
    let old = edges();
    run(m, &["remove", "b", "--reparent"]);
    run(m, &["undo"]);
    assert_eq!(edges(), old);
    for p in [&f, &b, &c] {
        add(p, "unique", p.to_str().unwrap());
        put(p, "dirty", "save");
    }
    run(m, &["remove", "topic", "--recursive", "-D", "--force"]);
    fs::create_dir(&c).unwrap();
    put(&c, "block", "x");
    refuse(m);
    assert!(!f.exists() && !b.exists());
    fs::remove_file(c.join("block")).unwrap();
    run(m, &["undo"]);
    for p in [&f, &b, &c] {
        assert_eq!(fs::read(p.join("dirty")).unwrap(), b"save");
    }
    assert_eq!(edges(), old);
    dispose(false);
}

#[test]
fn undo_restores_merge_compensates_reconciles_protects_inflight_backups_and_replays_relocate() {
    for i in 0..6 {
        let cross = i == 3;
        let (_t, _u, m, f) = fixture(cross);
        let (m, f) = (&*m, &*f);
        add(f, "feature", "one");
        let old = oid(f, "HEAD");
        add(m, "main_only.txt", "main");
        add(m, " leading.txt", "leading");
        let base = oid(m, "HEAD");
        let mut args = vec!["merge", "main", "--rebase"];
        args.push(if i == 5 { "--keep" } else { "--squash" });
        footer(f, MODES[i % 4], &args);
        let after = oid(m, "HEAD");
        let history = rows(m);
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].verb, JournalVerb::Merge);
        assert!(
            run(
                m,
                &["git", "diff-tree", "-r", "--name-only", "-z", &after, &old]
            )
            .split_terminator(char::from(0))
            .any(|p| p == " leading.txt")
        );
        let marker = m.join(".git/vwt/journal/undo-merge.json");
        let fail = |fp| {
            run_undo_with_merge_failpoints(m, &WtEnv::empty(), &Default::default(), fp)
                .unwrap_err()
                .to_string()
        };
        if i == 5 {
            fail(Fault {
                stop_between_kept_cas_and_sync: true,
                ..Default::default()
            });
            assert_eq!(oid(f, "HEAD"), old);
            run(f, &["git", "switch", "--detach", &after]);
            refuse(m);
            assert_eq!(oid(f, "HEAD"), after);
            run(f, &["git", "symbolic-ref", "HEAD", "refs/heads/topic"]);
            run(m, &["undo"]);
            assert!(!f.join("main_only.txt").exists());
            continue;
        }
        let (p, d) = ledger(m);
        let file = d.join(".git");
        let bytes = fs::read(&file).unwrap();
        let identity = || vibe_reflink::dir_identity(&d).unwrap();
        let id = identity();
        put(&d, "extra", "saved");
        if i == 0 {
            let lead = d.join(" leading.txt");
            put(&d, " leading.txt", "modified");
            refuse(m);
            fs::remove_file(&lead).unwrap();
            fs::create_dir(&lead).unwrap();
            refuse(m);
            assert_eq!(oid(m, "HEAD"), after);
            fs::remove_dir(&lead).unwrap();
            put(&d, " leading.txt", "leading");
            fail(Fault {
                trash: F::AfterPublishBeforeCommit,
                ..Default::default()
            });
            assert_eq!(oid(m, "HEAD"), after);
            assert_eq!(jsonfile(&marker)["phase"], "done");
            assert_eq!(rows(m)[0].undone_at_ms, None);
            cmd(m, &["git", "rev-parse", "--verify", "topic"], false);
        }
        let error = fail(Fault {
            trash: match i {
                0 => F::AfterPublishBeforeCommit,
                1 => F::ReplaceAdminAfterPublishBeforeRollback,
                4 => F::None,
                _ => F::IndeterminateLedgerReloadAfterSaveError,
            },
            fail_compensate_target: i == 0,
            stop_stamped_before_done: i == 4,
            ..Default::default()
        });
        assert_eq!(jsonfile(&marker)["phase"], "active", "{error}");
        assert_eq!(oid(m, "HEAD"), base);
        if i <= 1 {
            assert!(!f.exists());
            assert_eq!(identity(), id);
            assert_eq!(fs::read(&file).unwrap(), bytes);
            assert!(d.join(" leading.txt").exists());
            assert_eq!(fs::read(d.join("extra")).unwrap(), b"saved");
            if i == 1 {
                assert!(error.contains("rollback halted"), "{error}");
                assert!(m.join(".git/worktrees/topic/sentinel.txt").exists());
                refuse(m);
                continue;
            }
            fs::write(&file, "edited").unwrap();
            refuse(m);
            fs::write(&file, bytes).unwrap();
            let src = f.to_str().unwrap();
            run(m, &["git", "worktree", "add", "-b", "topic", src, &old]);
            refuse(m);
            assert_eq!(jsonfile(&p)["phase"], "ready");
            run(m, &["git", "worktree", "remove", src]);
            run(m, &["git", "branch", "-D", "topic"]);
        } else {
            assert!(!d.exists());
            gc(m);
            #[cfg(unix)]
            if cross {
                substitute(m, &d)
            }
        }
        run(m, &["undo"]);
        assert_eq!(oid(f, "HEAD"), old);
        assert_eq!(fs::read(f.join("extra")).unwrap(), b"saved");
        assert_eq!(jsonfile(&marker)["phase"], "done");
    }
    dispose(true);
    for cross in [false, true] {
        let (t, _u, m, f) = fixture(cross);
        let m = &*m;
        let repo = RepoContext::discover(m).unwrap();
        let dst = t.path().join("dst");
        let path = m.join(".git/vwt/journal/relocate.json");
        let go = |hook| {
            ops_relocate::relocate_with_before_done(
                &repo,
                &f,
                &dst,
                ops_relocate::Ownership::AttestedRelease,
                false,
                Duration::ZERO,
                None,
                hook,
            )
        };
        let mut state = ops_relocate::relocate(
            &repo,
            &f,
            &dst,
            ops_relocate::Ownership::AttestedRelease,
            true,
            false,
            Duration::ZERO,
            None,
        )
        .unwrap();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        state["phase"] = json!("move");
        for id in [".vwt-stage-", ".vwt-stage-different", "bad-id"] {
            let mut bad = state.clone();
            bad[if id == "bad-id" { "id" } else { "stage" }] = json!(id);
            save(&path, &bad);
            let files = snap(&f);
            assert!(go(fault).is_err());
            assert!(snap(&f) == files && !dst.exists() && rows(m).is_empty());
            assert_eq!(jsonfile(&path), bad);
        }
        fs::remove_file(&path).unwrap();
        assert!(go(fault).is_err());
        let mut v = jsonfile(&path);
        assert_eq!(v["phase"], if cross { "quarantine" } else { "register" });
        v.as_object_mut().unwrap().remove("id");
        save(&path, &v);
        go(|| Ok(())).unwrap();
        assert_eq!(rows(m).len(), 1);
        assert!(cmd(m, &["undo"], false).contains("relocate"));
    }
    let (t, _u, m, f) = fixture(false);
    let origin = t.path().join("origin");
    let remote = origin.to_str().unwrap();
    run(&m, &["git", "init", "--bare", remote]);
    run(&m, &["git", "remote", "add", "origin", remote]);
    run(&f, &["publish"]);
    assert!(cmd(&m, &["undo"], false).contains("published"));
    let help = run(&m, &["move", "--help"]);
    assert!(help.contains("Move a subtree") && !help.contains("--ownership-released"));
    assert!(
        cmd(
            &m,
            &["move", "topic", "--to", "../moved", "--ownership-released"],
            false
        )
        .contains("--ownership-released")
    );
    run(&m, &["step", "relocate", "--help"]);
    let names = shell::complete(None, ShellKind::Fish, 0, &[]);
    for name in ["relocate", "status", "undo", "move"] {
        assert!(names.lines().any(|s| s == name), "{name}")
    }
}
#[test]
fn undo_refuses_anti_clobber_hazards_without_mutating_refs_or_worktrees() {
    for op in ["squash", "advance", "merge", "swap", "remove"] {
        let (_t, _u, m, f) = fixture(false);
        let (m, f) = (&*m, &*f);
        add(f, "feat", "1");
        add(f, "feat", "2");
        let check = |p: &Path| {
            let old = oid(p, "HEAD");
            refuse(m);
            assert_eq!(oid(p, "HEAD"), old)
        };
        if op == "remove" {
            run(m, &[op, "topic", "-D"]);
            let a = SlotAllocator::new(&m.join(".git"), "main", 100);
            let path = m.with_file_name("foreign");
            a.allocate(&path, "other", false, &[]).unwrap();
            check(m);
            a.release(&path).unwrap();
            let mut e = rows(m).pop().unwrap();
            e.op_id.push_str("-occupied");
            e.removed_nodes[0].node_id = Some("wt0".into());
            append_entry(&m.join(".git"), &e).unwrap();
            check(m);
            assert!(!f.exists());
            continue;
        }
        if op == "swap" {
            run(m, &[op, "topic"]);
            run(f, &["git", "switch", "-c", "other"]);
            check(m);
            run(f, &["git", "switch", "main"]);
            add(f, "later", "3");
            check(f);
            continue;
        }
        let p = if op == "squash" { f } else { m };
        run(f, &[op, "main"]);
        put(p, "feat", "edited");
        check(p);
        assert_eq!(fs::read(p.join("feat")).unwrap(), b"edited");
        add(p, "feat", "later");
        check(p);
    }
}
