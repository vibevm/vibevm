use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::{
    env::WtEnv,
    ops_merge::{MergeOptions, run_merge},
};
use vibe_wt::{
    ops_switch::{SwitchOptions, run_switch},
    slots::SlotAllocator,
};
fn cmd(p: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_vwt"));
    c.current_dir(p)
        .arg("-C")
        .arg(p)
        .args(args)
        .env_remove("ORCA_TERMINAL_HANDLE")
        .env("HOME", p.parent().unwrap())
        .env("VWT_OFFLINE", "1");
    c
}
fn cli(p: &Path, args: &[&str]) -> String {
    let o = cmd(p, args).output().unwrap();
    assert!(
        o.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap()
}
fn fail(p: &Path, args: &[&str]) -> String {
    let o = cmd(p, args).output().unwrap();
    assert!(!o.status.success(), "{args:?}");
    String::from_utf8(o.stderr).unwrap()
}
fn json(p: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&cli(p, &[args, &["--json"]].concat())).unwrap()
}
fn change(w: &Path, n: &str) {
    fs::write(w.join(n), n).unwrap();
    commit(w, n)
}
fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}
fn trash(p: &Path) -> PathBuf {
    p.join(".git/vwt/trash")
}
fn payloads(p: &Path) -> Vec<PathBuf> {
    fs::read_dir(trash(p))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir() && !p.ends_with("ledger"))
        .collect()
}
#[test]
fn d1_and_d10_remove_and_merge_stage_24h_cache_free_trash_report_env_local_and_preserve_unmerged_branch_offline()
 {
    for machine in [false, true] {
        for merge in [false, true] {
            let (_t, p) = repo();
            fs::write(p.join(".gitignore"), "target/\n.env.local\n").unwrap();
            commit(&p, "ignore");
            let w = linked(&p, "feat-wip");
            change(&w, "one");
            change(&w, "two");
            fs::create_dir(w.join("target")).unwrap();
            fs::write(
                w.join("target/CACHEDIR.TAG"),
                "Signature: 8a477f597d28d172789f06886806bc55",
            )
            .unwrap();
            fs::write(w.join("target/big.bin"), [0; 8192]).unwrap();
            fs::write(w.join(".env.local"), "local").unwrap();
            let (cwd, args): (&Path, &[&str]) = if merge {
                (&w, &["merge"])
            } else {
                (&p, &["remove", "feat-wip"])
            };
            for dry in [true, false] {
                let mut a = args.to_vec();
                if dry {
                    a.push("--dry-run")
                }
                if machine {
                    let r = json(cwd, &a);
                    assert_eq!(r["preserved_outside_git"][0], ".env.local", "{r}");
                    if !merge {
                        let u = &r["unmerged_branch"];
                        assert_eq!(u["unmerged_commits"], 2);
                        assert_eq!(
                            u["remote_status"],
                            "no local tracking ref; push status unknown"
                        );
                        assert_eq!(u["reopen_command"], "vwt switch feat-wip");
                        assert_eq!(u["delete_command"], "git branch -D feat-wip");
                        assert_eq!(
                            r[if dry {
                                "would_delete_branch"
                            } else {
                                "branch_deleted"
                            }],
                            false
                        )
                    }
                } else {
                    let text = cli(cwd, &a);
                    assert!(text.contains(".env.local"), "{text}");
                    if !merge {
                        for phrase in [
                            "2 unmerged",
                            "vwt switch feat-wip",
                            "git branch -D feat-wip",
                            "no local tracking ref",
                        ] {
                            assert!(text.contains(phrase), "{text}")
                        }
                    }
                }
            }
            let staged = payloads(&p).pop().unwrap();
            assert!(!staged.join("target").exists() && staged.join(".env.local").exists());
            if !merge {
                assert!(!w.exists());
                git(&p, &["rev-parse", "--verify", "refs/heads/feat-wip"]);
                let d = linked(&p, "feat-force-del");
                change(&d, "unique");
                let tip = git(&d, &["rev-parse", "HEAD"]);
                let r = json(&p, &["remove", "feat-force-del", "-D", "--purge-now"]);
                assert_eq!(r["foreground_drained"], true);
                assert_eq!(r["branch_deleted"], true);
                assert_eq!(
                    {
                        let name = r["backup_ref"].as_str().unwrap();
                        assert!(name.starts_with("refs/vwt/backup/feat-force-del/"));
                        git(&p, &["rev-parse", name])
                    },
                    tip
                );
                assert_eq!(payloads(&p), [staged]);
                assert!(fail(&p, &["remove", "--purge-now", "--reap"]).contains("--reap"));
                let k = linked(&p, "kept");
                assert_eq!(
                    json(&k, &["merge", "--keep", "--purge-now"])["purged_immediately"],
                    false
                );
                assert!(k.join(".git").exists());
            }
        }
        let (_t, p) = repo();
        fs::write(p.join(".gitignore"), "notes_*\n").unwrap();
        commit(&p, "ignore");
        let w = linked(&p, "many");
        for i in 0..750 {
            fs::write(w.join(format!("notes_{i:03}_{}.txt", "x".repeat(60))), "").unwrap()
        }
        if machine {
            assert_eq!(
                json(&p, &["remove", "many"])["preserved_outside_git"]
                    .as_array()
                    .unwrap()
                    .len(),
                750
            )
        } else {
            assert!(cli(&p, &["remove", "many"]).contains("Preserved in trash outside Git (750):"))
        }
        let id = payloads(&p).pop().unwrap();
        let bytes = fs::read(
            trash(&p)
                .join("ledger")
                .join(id.file_name().unwrap())
                .with_extension("json"),
        )
        .unwrap();
        assert!(bytes.len() < 32768);
        assert_eq!(
            serde_json::from_slice::<Value>(&bytes).unwrap()["preserved_outside_git_total"],
            750
        );
    }
    branch_checks();
    filter_check();
}
fn branch_checks() {
    let (_t, p) = repo();
    let w = linked(&p, "dup");
    git(&p, &["worktree", "add", "--force", "../other", "dup"]);
    let e = fail(&p, &["remove", path(&w), "-D"]);
    assert!(
        e.contains("branch-delete") && e.contains("checked out in another worktree"),
        "{e}"
    );
    registered(&p, &w);
    let bare = p.with_file_name("bare");
    git(&p, &["clone", "--bare", ".", path(&bare)]);
    let b = p.with_file_name("bare-wt");
    git(
        &bare,
        &["worktree", "add", "-qb", "feat-bare-head", path(&b)],
    );
    git(
        &bare,
        &["symbolic-ref", "HEAD", "refs/heads/feat-bare-head"],
    );
    let e = fail(&bare, &["remove", path(&b), "-D"]);
    assert!(
        e.contains("branch-delete") && e.contains("bare repository HEAD points to it"),
        "{e}"
    );
    registered(&bare, &b);
    let (_t, p) = repo();
    let switch = |root: &Path, name: &str, child| {
        run_switch(
            root,
            &WtEnv::empty(),
            &SwitchOptions {
                target: name.into(),
                create: true,
                child,
                no_cd: true,
                ..Default::default()
            },
        )
        .unwrap()
        .target_path
    };
    let parent = switch(&p, "parent", false);
    change(&parent, "parent-file");
    let child = switch(&parent, "child", true);
    change(&child, "child-file");
    git(&p, &["merge", "--ff-only", "child"]);
    git(&p, &["worktree", "add", "--force", "../external", "parent"]);
    for dry in [true, false] {
        let mut a = vec!["remove", path(&parent), "--recursive"];
        if dry {
            a.push("--dry-run")
        };
        let e = fail(&p, &a);
        assert!(
            e.contains("branch-delete")
                && e.contains("parent")
                && e.contains("checked out in another worktree"),
            "{e}"
        );
        registered(&p, &parent);
        registered(&p, &child)
    }
}
fn registered(p: &Path, w: &Path) {
    assert!(w.exists() && git(p, &["worktree", "list", "--porcelain"]).contains(path(w)))
}
fn filter_check() {
    let (_t, p) = repo();
    fs::write(p.join(".gitattributes"), "*.flt filter=marker\n").unwrap();
    fs::write(p.join(".gitignore"), ".env.local\n").unwrap();
    change(&p, "x.flt");
    let w = linked(&p, "filtered");
    let sentinel = p.with_file_name("sentinel");
    git(
        &p,
        &[
            "config",
            "filter.marker.clean",
            &format!("touch {}; cat", sentinel.display()),
        ],
    );
    fs::write(w.join("x.flt"), "y.flt").unwrap();
    fs::write(w.join(".env.local"), "").unwrap();
    cli(&w, &["remove", "--force", "--dry-run"]);
    cli(&w, &["merge", "--squash", "--dry-run"]);
    assert!(!sentinel.exists());
}
fn poll(mut ready: impl FnMut() -> bool) {
    let start = std::time::Instant::now();
    while !ready() {
        assert!(start.elapsed().as_secs() < 5);
        std::thread::sleep(std::time::Duration::from_millis(20))
    }
}
struct Release(PathBuf);
impl Drop for Release {
    fn drop(&mut self) {
        let _ = fs::write(&self.0, "");
    }
}
fn hooks(p: &Path, h: &str) {
    fs::write(p.join(".vwt.toml"), format!("[hooks]\n{h}")).unwrap();
    commit(p, "hooks")
}
fn barrier(merge: bool) {
    let (t, p) = repo();
    let d = path(t.path());
    let phases = ["pre_remove", "post_remove", "pre_merge", "post_merge"];
    let phases = &phases[..if merge { 4 } else { 2 }];
    let pause = format!(
        "; touch {d}/entered; i=0; while [ ! -f {d}/release ]; do i=$((i+1)); [ $i -lt 500 ] || exit 1; sleep .02; done"
    );
    let mut h = String::new();
    for &phase in phases {
        let wait = if phase == "post_remove" { &pause } else { "" };
        h += &format!("{phase} = ['echo $VWT_SLOT:$VWT_PORT_OFFSET > {d}/{phase}{wait}']\n");
    }
    hooks(&p, &h);
    let w = linked(&p, "feat");
    change(&w, "file");
    let alloc = SlotAllocator::new(&p.join(".git"), "repo", 100);
    let sibling = t.path().join("sib");
    let take = |dir: &Path, name: &str, live: &[PathBuf]| alloc.allocate(dir, name, false, live);
    assert_eq!(take(&w, "feat", &[p.clone(), w.clone()]).unwrap().slot, 1);
    let mut child = if merge {
        cmd(&w, &["-y", "merge", "--background"])
    } else {
        cmd(&p, &["-y", "remove", path(&w)])
    }
    .spawn()
    .unwrap();
    let release = Release(t.path().join("release"));
    poll(|| t.path().join("entered").exists());
    for phase in phases {
        assert_eq!(
            fs::read_to_string(t.path().join(phase)).unwrap().trim(),
            "1:100"
        )
    }
    assert!(
        alloc
            .reclaim_vanished(std::slice::from_ref(&p))
            .unwrap()
            .is_empty()
    );
    let held = || alloc.list().unwrap().iter().any(|r| r.slot == 1);
    assert!(held());
    if !merge {
        assert!(!w.exists());
        fs::create_dir(&w).unwrap();
        assert!(
            matches!(take(&w,"replacement",&[p.clone(),w.clone()]),Err(vibe_wt::WtError::SafetyGate{gate,..}) if gate=="slot-releasing")
        );
        fs::remove_dir(&w).unwrap();
        fs::create_dir(&sibling).unwrap();
        assert_eq!(
            take(&sibling, "sibling", &[p.clone(), sibling.clone()])
                .unwrap()
                .slot,
            2
        );
    }
    drop(release);
    assert!(child.wait().unwrap().success());
    assert!(!held());
    if !merge {
        fs::create_dir(&w).unwrap();
        assert_eq!(
            take(&w, "replacement", &[p, sibling, w.clone()])
                .unwrap()
                .slot,
            1
        );
    }
}
#[cfg(unix)]
fn borrowers() {
    for merge in [false, true] {
        for late in [false, true] {
            let (_t, p) = repo();
            let w = p.with_file_name("donor");
            let link = p.join("borrow");
            if late {
                hooks(
                    &p,
                    &format!("pre_remove = ['ln -s {} {}']", w.display(), link.display()),
                )
            } else {
                std::os::unix::fs::symlink(&w, &link).unwrap()
            }
            linked(&p, "donor");
            change(&w, "feature");
            if merge {
                let r = json(&w, &["-y", "merge"]);
                assert!(
                    r["preserved_reason"].as_str().unwrap().contains("main"),
                    "{r}"
                );
                assert!(p.join("feature").exists())
            } else {
                let e = fail(&p, &["-y", "remove", "donor"]);
                assert!(e.contains("symlinks"), "{e}")
            };
            registered(&p, &w);
        }
    }
}
#[test]
fn l1_l2_l3_c1_and_dead_flags_across_remove_and_merge_cli() {
    for merge in [false, true] {
        barrier(merge)
    }
    let (_t, p) = repo();
    hooks(&p, "post_init = ['sleep 30']");
    let w = linked(&p, "wt-bg");
    json(&w, &["-y", "init", "--background"]);
    let idx = json(&p, &["hooks", "status"]);
    let id = idx["worktrees"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap()["latest"]
        .as_str()
        .unwrap();
    let status = || json(&p, &["hooks", "status", id]);
    poll(|| status()["state"] == "running");
    assert_eq!(
        json(&p, &["-y", "remove", "wt-bg"])["cancelled_hook_runs"][0],
        id
    );
    assert_eq!(status()["state"], "cancelled");
    let (_t, p) = repo();
    let w = linked(&p, "lease");
    for dir in [&p, &w] {
        let _lease =
            vibe_wt::lease::acquire_agent_lease(&p.join(".git"), dir, None, "tester").unwrap();
        for dry in [false, true] {
            for verb in ["merge", "remove"] {
                if dir == &p && verb == "remove" {
                    continue;
                }
                let mut a = vec![verb];
                if dry {
                    a.push("--dry-run")
                }
                let e = fail(&w, &a);
                assert!(e.contains("leased by agent"), "{e}");
            }
        }
    }
    assert_eq!(json(&w, &["merge"])["worktree_removed"], true);
    #[cfg(unix)]
    borrowers();
    let (t, p) = repo();
    linked(&p, "topic");
    let dest = t.path().join("moved-topic");
    let state = p.join(".git/vwt");
    assert!(!state.exists());
    for verb in ["promote", "relocate"] {
        let mut a = vec!["step", verb, "topic", "--dry-run", "--json"];
        if verb == "relocate" {
            a.extend(["--to", path(&dest), "--ownership-released"])
        }
        let o = cmd(&p, &a).output().unwrap();
        let e = String::from_utf8_lossy(&o.stderr);
        assert!(
            o.status.success()
                || e.contains("inspection blocked")
                    && (e.contains("coverage: Partial") || e.contains("coverage: Unavailable")),
            "{e}"
        );
        assert!(!state.exists() && !dest.exists());
    }
    for (verb, flag) in [
        ("remove", "--reap"),
        ("remove", "--background"),
        ("prune", "--background"),
        ("prune", "--wait"),
        ("step relocate", "--force"),
    ] {
        let mut a = verb.split_whitespace().collect::<Vec<_>>();
        a.push("--help");
        let h = cli(&p, &a);
        assert!(!h.contains(flag) && !h.contains("--verbose"), "{h}")
    }
    assert!(fail(&p, &["merge", "-m", "msg"]).contains("--squash"));
}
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
fn commit(p: &Path, msg: &str) {
    git(p, &["add", "-A"]);
    git(p, &["commit", "-qm", msg]);
}
fn repo() -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().canonicalize().unwrap().join("repo");
    fs::create_dir(&p).unwrap();
    git(&p, &["init", "-qb", "main"]);
    git(&p, &["config", "user.name", "Tester"]);
    git(&p, &["config", "user.email", "tester@example.org"]);
    fs::write(p.join("a.txt"), "base\n").unwrap();
    commit(&p, "base");
    (t, p)
}
fn linked(p: &Path, b: &str) -> PathBuf {
    let w = p.with_file_name(b);
    git(p, &["worktree", "add", "-qb", b, w.to_str().unwrap()]);
    w
}
#[test]
fn d2b_merge_rebase_squash_squashes_before_rebase_without_intermediate_conflict_or_snapshot_commit()
{
    for dirty in [false, true] {
        let (_t, p) = repo();
        let main_c0 = git(&p, &["rev-parse", "HEAD"]);
        let wt_feat = linked(&p, "feat");
        assert_eq!(git(&wt_feat, &["rev-parse", "HEAD"]), main_c0);
        fs::write(wt_feat.join("a.txt"), "temp-conflict\n").unwrap();
        commit(&wt_feat, "c1");
        fs::write(wt_feat.join("a.txt"), "base\n").unwrap();
        fs::write(wt_feat.join("b.txt"), "feature\n").unwrap();
        commit(&wt_feat, "c2");
        fs::write(p.join("a.txt"), "main-change\n").unwrap();
        commit(&p, "main change");
        let main_c1 = git(&p, &["rev-parse", "HEAD"]);
        if dirty {
            fs::write(wt_feat.join("c.txt"), "dirty").unwrap();
        }
        let res = run_merge(
            &wt_feat,
            &WtEnv::empty(),
            &MergeOptions {
                rebase: true,
                squash: true,
                message: Some("feat: clean squash".into()),
                ..MergeOptions::default()
            },
        );
        assert!(
            res.is_ok(),
            "expected squash->rebase to succeed without intermediate c1 conflict, got {res:?}"
        );
        assert_eq!(
            fs::read_to_string(p.join("a.txt")).unwrap(),
            "main-change\n"
        );
        assert_eq!(fs::read_to_string(p.join("b.txt")).unwrap(), "feature\n");
        assert_eq!(p.join("c.txt").exists(), dirty);
        assert_eq!(
            git(&p, &["log", "-1", "--format=%s", "main"]),
            "feat: clean squash"
        );
        assert_eq!(git(&p, &["log", "-1", "--format=%P", "main"]), main_c1);
        assert_eq!(git(&p, &["rev-list", "--count", "main"]), "3");
        assert!(!git(&p, &["reflog", "show", "--all"]).contains("pre-rebase squash snapshot"));
    }
}
