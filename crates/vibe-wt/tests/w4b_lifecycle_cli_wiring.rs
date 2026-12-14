#![deny(unsafe_code)]
use std::process::Command;

#[test]
fn step0_red_vwt_sleep_wake_resources_and_until_cli_commands_parse() {
    let vwt = env!("CARGO_BIN_EXE_vwt");
    for argv in [
        &["sleep", "--help"][..],
        &["wake", "--help"][..],
        &["resources", "--help"][..],
        &["switch", "--help"][..],
        &["status", "--help"][..],
    ] {
        let out = Command::new(vwt).args(argv).output().unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "expected `vwt {}` to succeed, got code {:?}: {}",
            argv.join(" "),
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        if matches!(argv[0], "switch" | "status") {
            assert!(
                stdout.contains("--until"),
                "expected `--until` in `vwt {}`: {stdout}",
                argv.join(" ")
            );
        }
    }
}

use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Output,
};
use vibe_wt::{WtEnv, lease, lifetime::*};
fn call(p: &Path, args: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vwt"))
        .current_dir(p)
        .env("HOME", p.parent().unwrap())
        .env("XDG_CONFIG_HOME", p.parent().unwrap())
        .args(args.split_whitespace())
        .output()
        .unwrap()
}
fn ok(p: &Path, a: &str) -> String {
    let o = call(p, a);
    assert!(o.status.success(), "{a}: {o:?}");
    String::from_utf8(o.stdout).unwrap()
}
fn json(p: &Path, a: &str) -> Value {
    serde_json::from_str(&ok(p, &format!("--json {a}"))).unwrap()
}
fn git(p: &Path, a: &str) -> String {
    let o = Command::new("git")
        .current_dir(p)
        .args(a.split_whitespace())
        .output()
        .unwrap();
    assert!(o.status.success(), "{a}: {o:?}");
    String::from_utf8(o.stdout).unwrap().trim().into()
}
fn put(p: &Path, file: &str, data: &str) {
    let f = p.join(file);
    fs::create_dir_all(f.parent().unwrap()).unwrap();
    fs::write(f, data).unwrap()
}
fn fixture() -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let m = t.path().canonicalize().unwrap().join("main");
    fs::create_dir(&m).unwrap();
    for a in [
        "init -qb main",
        "config user.name T",
        "config user.email t@example.org",
    ] {
        git(&m, a);
    }
    put(&m, ".gitignore", ".env*\ntarget/\ncache/\n");
    commit(&m);
    (t, m)
}
fn commit(p: &Path) {
    git(p, "add -A");
    git(p, "commit -qm base");
}
fn tree(m: &Path, n: &str) -> PathBuf {
    let path = m.with_file_name(n);
    ok(m, &format!("switch -c {n} --path ../{n} --no-cd"));
    assert!(path.is_dir());
    path
}
fn snap(p: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    walkdir::WalkDir::new(p)
        .into_iter()
        .map(|e| {
            let e = e.unwrap();
            (
                e.path().into(),
                if e.file_type().is_file() {
                    fs::read(e.path()).unwrap()
                } else {
                    vec![]
                },
            )
        })
        .collect()
}
#[test]
fn fresh_repo_zero_writes_across_status_and_dry_runs_plus_readonly_list_and_malicious_repo_config_isolation()
 {
    let (_t, m) = fixture();
    let c = m.join(".git");
    put(
        &m,
        ".vwt.toml",
        "[lifetime]\ndefault='bogus'\nauto_prune=true\nsleep_after='bad'\n",
    );
    commit(&m);
    git(&m, "worktree add -qb topic ../topic");
    let f = m.with_file_name("topic");
    let before = snap(&c);
    for a in [
        "status",
        "init --dry-run",
        "switch -c p --dry-run",
        "remove topic --dry-run",
        "merge main --dry-run",
        "prune --dry-run",
        "sleep --dry-run",
        "resources status",
        "undo --list",
    ] {
        let text = ok(if a.starts_with("merge") { &f } else { &m }, a);
        assert!(!text.contains("Some(") && !text.contains("Attached {"));
        assert!(snap(&c) == before, "{a}")
    }
    assert!(!call(&m, "switch pr:1 --dry-run").status.success());
    assert!(snap(&c) == before);
    #[cfg(unix)]
    if Command::new("id").arg("-u").output().unwrap().stdout != b"0\n" {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::metadata(&c).unwrap().permissions();
        fs::set_permissions(&c, fs::Permissions::from_mode(0o555)).unwrap();
        for a in ["list --json", "list --disk --json"] {
            let out = call(&m, a);
            assert!(
                out.status.success() && String::from_utf8_lossy(&out.stderr).contains("read-only"),
                "{out:?}"
            );
            assert!(snap(&c) == before && !c.join("vwt").exists())
        }
        fs::set_permissions(&c, perms).unwrap()
    }
    ok(&m, "list");
    assert!(c.join("vwt").exists());
    assert_eq!(json(&m, "status")["lifetime"]["policy"], "manual");
}
fn expired(m: &Path, f: &Path) {
    record_policy_on_create(&m.join(".git"), f, &WtEnv::empty(), Some("1s"), None).unwrap();
    let path = m.join(".git/vwt/lifetimes.json");
    let mut v = read(&path);
    for r in v["entries"].as_array_mut().unwrap() {
        if r["worktree_path"] == f.to_str().unwrap() {
            r["created_at_epoch_secs"] = 1.into()
        }
    }
    fs::write(path, v.to_string()).unwrap()
}
fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}
fn blocked(m: &Path, f: &Path, reason: &str, cmd: &str) {
    let r = json(m, "prune --dry-run --min-age 0s");
    let s = r["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["worktree_path"] == f.to_str().unwrap())
        .unwrap();
    assert_eq!(s["reason"], reason);
    assert!(s["expired_reason"].is_string());
    assert_eq!(s["remedy"], cmd)
}
#[test]
fn until_lifetimes_early_preflight_all_prune_remedies_under_guard_revalidation_and_auto_prune() {
    let (_t, m) = fixture();
    let c = m.join(".git");
    put(&m, ".vwt.toml", "[hooks]\npre_switch=['touch ran']\n");
    for a in ["switch main --until 7d", "switch -c bad --until bogus"] {
        assert!(!call(&m, &format!("--yes {a}")).status.success() && !m.join("ran").exists())
    }
    fs::remove_file(m.join(".vwt.toml")).unwrap();
    let f = tree(&m, "topic");
    let path = f.display();
    let status = format!("vwt -C {path} status");
    let sel = format!("path:{path}");
    expired(&m, &f);
    put(&f, "dirty", "x");
    blocked(&m, &f, "dirty working tree", &status);
    fs::remove_file(f.join("dirty")).unwrap();
    git(&m, "worktree lock ../topic");
    blocked(
        &m,
        &f,
        "locked on disk",
        &format!("git -C {} worktree unlock {path}", m.display()),
    );
    git(&m, "worktree unlock ../topic");
    git(&f, "switch --detach");
    blocked(&m, &f, "detached HEAD", &status);
    git(&f, "switch topic");
    let l = lease::acquire_agent_lease(&c, &f, None, "worker").unwrap();
    blocked(
        &m,
        &f,
        &format!("leased by agent `worker` (pid {})", std::process::id()),
        &format!("vwt status {sel}"),
    );
    assert_eq!(
        json(&m, "prune --min-age 0s")["dead_agent_leases_reaped"],
        0
    );
    let file = fs::read_dir(c.join("vwt/leases"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().unwrap() == "json")
        .unwrap();
    let bytes = fs::read(&file).unwrap();
    drop(l);
    ok(&m, "status topic --until manual");
    fs::write(&file, bytes).unwrap();
    assert_eq!(
        json(&m, "prune --min-age 0s")["dead_agent_leases_reaped"],
        1
    );
    assert!(f.exists());
    ok(&m, "status topic --until merged");
    let r = json(&m, "prune --dry-run");
    assert!(
        r["skipped"][0]["reason"]
            .as_str()
            .unwrap()
            .starts_with("younger than min-age (")
    );
    assert_eq!(r["skipped"][0]["remedy"], "vwt prune --min-age 0s");
    expired(&m, &f);
    git(&f, "worktree add -qb nested nested");
    blocked(
        &m,
        &f,
        "contains nested worktree",
        &format!("vwt remove path:{path}/nested"),
    );
    git(&f, "worktree remove nested");
    put(&f, "ahead", "a");
    commit(&f);
    blocked(
        &m,
        &f,
        "not integrated into default branch",
        &format!("vwt remove {sel}"),
    );
    ok(&f, "switch --child sub --path ../sub");
    blocked(
        &m,
        &f,
        "has living children",
        &format!("vwt remove {sel} --reparent"),
    );
    let sub = m.with_file_name("sub");
    put(&sub, "other", "b");
    commit(&sub);
    expired(&m, &sub);
    blocked(
        &m,
        &sub,
        "not integrated into parent branch `topic`",
        &format!("vwt remove path:{}", sub.display()),
    );
    more_blockers();
    let a = tree(&m, "auto");
    expired(&m, &a);
    put(
        m.parent().unwrap(),
        "vwt/config.toml",
        "[lifetime]\nauto_prune=true\n",
    );
    ok(&m, "--quiet switch main");
    assert!(a.exists());
    let o = call(&m, "switch main");
    assert!(
        o.status.success()
            && !a.exists()
            && String::from_utf8_lossy(&o.stderr).contains(&format!(
                "vwt undo {}",
                vibe_wt::ops_journal::list_entries(&c)
                    .unwrap()
                    .last()
                    .unwrap()
                    .op_id
            )),
        "{o:?}"
    );
}
fn cache(p: &Path) {
    put(
        p,
        "target/CACHEDIR.TAG",
        std::str::from_utf8(vibe_wt::ops_trash::CACHEDIR_TAG_SIGNATURE).unwrap(),
    );
    put(p, "target/debug/bin", "binary")
}
#[test]
fn sleep_wake_cli_idle_revalidation_and_list_with_and_without_disk() {
    let (_t, m) = fixture();
    let f = tree(&m, "topic");
    cache(&m);
    cache(&f);
    ok(&m, "sleep topic --dry-run");
    assert!(f.join("target").exists());
    ok(&m, "sleep topic");
    assert!(!f.join("target").exists());
    let l = ok(&m, "list");
    assert!(
        l.contains("[sleeping]") && l.contains("lifetime=merged"),
        "{l}"
    );
    let r = json(&m, "list --disk");
    let row = r["worktrees"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["branch"] == "topic")
        .unwrap();
    assert_eq!(row["sleep_reclaimable_bytes"], 0);
    ok(&m, "wake topic");
    assert_eq!(json(&m, "status topic")["sleeping"], false);
}
const RESOURCE: &str = "[[resource]]\nname='db'\nup='echo up'\ndown='echo down'\n";
#[test]
fn resources_dry_run_parity_fallback_child_overlay_quarantine_retry_and_undo_recovery() {
    let (_t, m) = fixture();
    git(&m, "branch older");
    put(&m, ".vwt.toml", RESOURCE);
    commit(&m);
    assert!(!call(&m, "switch older").status.success());
    assert!(!m.join(".git/vwt").exists());
    for a in ["switch -c topic --dry-run", "init --dry-run"] {
        assert_eq!(json(&m, a)["planned_resources"][0]["name"], "db")
    }
    ok(&m, "--yes switch -c topic --path ../topic");
    let f = m.with_file_name("topic");
    for a in [
        "remove topic --dry-run",
        "remove topic --recursive --dry-run",
        "merge main --dry-run",
    ] {
        assert_eq!(
            json(if a.starts_with("merge") { &f } else { &m }, a)["planned_resources"][0]["name"],
            "db"
        )
    }
    assert_eq!(
        json(&m, "prune --dry-run --min-age 0s")["candidates"][0]["planned_resources"][0]["name"],
        "db"
    );
    ok(&m, "--yes remove topic");
    let list = ok(&m, "undo --list");
    assert!(
        list.contains("#1  just now")
            && list.contains(&format!(
                "[{}]",
                vibe_wt::ops_journal::list_entries(&m.join(".git"))
                    .unwrap()
                    .last()
                    .unwrap()
                    .op_id
            )),
        "{list}"
    );
    assert_eq!(
        json(&m, "undo #1 --dry-run")["planned_resources"][0]["name"],
        "db"
    );
    assert!(!call(&m, "undo 1").status.success() && !f.exists());
    ok(&m, "--yes undo #1");
    assert!(f.exists());
    put(&f, "ahead", "a");
    commit(&f);
    ok(&f, "--yes switch -c pinned --path ../pinned");
    assert_eq!(git(&m, "rev-parse pinned"), git(&m, "rev-parse HEAD"));
    let (_t, m) = fixture();
    put(
        &m,
        ".vwt.toml",
        "[[resource]]\nname='db'\nup='true'\ndown='test -f ../released'\n",
    );
    commit(&m);
    ok(&m, "--yes switch -c topic --path ../topic");
    ok(&m, "--yes remove topic");
    assert_eq!(json(&m, "resources status")["unreleased"][0]["slot"], 1);
    assert_eq!(json(&m, "switch -c other --dry-run")["slot"], 2);
    put(m.parent().unwrap(), "released", "");
    ok(&m, "--yes resources down 1");
    assert_eq!(json(&m, "switch -c other --dry-run")["slot"], 1);
    more_resources();
    pending();
}
fn pending() {
    use vibe_wt::{
        UndoMergeFailpoints, ops_trash::TrashRestoreFailpoint as F, run_undo_with_merge_failpoints,
    };
    let (_t, m) = fixture();
    let f = tree(&m, "topic");
    put(&f, "feature", "one");
    commit(&f);
    ok(&f, "merge main");
    let common = m.join(".git");
    let fp = UndoMergeFailpoints {
        trash: F::IndeterminateLedgerReloadAfterSaveError,
        ..Default::default()
    };
    assert!(run_undo_with_merge_failpoints(&m, &WtEnv::empty(), &Default::default(), fp).is_err());
    let marker = common.join("vwt/journal/undo-merge.json");
    let v = read(&marker);
    assert_eq!(v["phase"], "active");
    let p = common.join(format!(
        "vwt/trash/ledger/{}.json",
        v["trash_id"].as_str().unwrap()
    ));
    let orig = read(&p);
    let target = git(&m, "rev-parse HEAD");
    for key in ["head_oid", "id"] {
        let mut bad = orig.clone();
        bad[key] = "substituted".into();
        fs::write(&p, bad.to_string()).unwrap();
        for a in ["undo #1 --dry-run", "undo 1"] {
            assert!(!call(&m, a).status.success());
            assert_eq!(git(&m, "rev-parse HEAD"), target)
        }
    }
    fs::write(&p, orig.to_string()).unwrap();
    let reject = || {
        for a in ["undo #1 --dry-run", "undo 1"] {
            assert!(!call(&m, a).status.success());
            assert_eq!(git(&m, "rev-parse HEAD"), target)
        }
    };
    let save = f.with_file_name("saved");
    fs::rename(&f, &save).unwrap();
    fs::create_dir(&f).unwrap();
    fs::copy(save.join(".git"), f.join(".git")).unwrap();
    assert_eq!(git(&f, "rev-parse HEAD"), git(&save, "rev-parse HEAD"));
    reject();
    fs::remove_dir_all(&f).unwrap();
    fs::rename(&save, &f).unwrap();
    let link = f.join(".git");
    let bytes = fs::read(&link).unwrap();
    fs::write(&link, "gitdir: broken").unwrap();
    reject();
    fs::write(&link, bytes).unwrap();
    let head = git(&f, "rev-parse HEAD");
    git(&f, "update-ref refs/heads/topic HEAD^");
    reject();
    git(&f, &format!("update-ref refs/heads/topic {head}"));
    ok(&m, "undo #1 --dry-run");
    ok(&m, &format!("undo {}", v["op_id"].as_str().unwrap()));
    assert_eq!(read(&p)["phase"], "restored");
}

fn more_blockers() {
    let (_t, m) = fixture();
    let f = tree(&m, "donor");
    expired(&m, &f);
    #[cfg(unix)]
    {
        fs::create_dir_all(f.join("target/pkg")).unwrap();
        std::os::unix::fs::symlink("../donor/target", m.join("target")).unwrap();
        blocked(
            &m,
            &f,
            "borrowed via symlink (main:target -> donor:target)",
            &format!("vwt -C {} init --force", m.display()),
        );
        fs::remove_file(m.join("target")).unwrap();
    }
    let index = PathBuf::from(git(&f, "rev-parse --absolute-git-dir")).join("index");
    let bytes = fs::read(&index).unwrap();
    fs::write(&index, b"bad").unwrap();
    blocked(
        &m,
        &f,
        "cannot inspect working tree status",
        &format!("vwt -C {} status", f.display()),
    );
    fs::write(index, bytes).unwrap();
    git(&m, "remote add origin .");
    git(&m, "update-ref refs/remotes/origin/donor HEAD");
    git(
        &m,
        "symbolic-ref refs/remotes/origin/HEAD refs/remotes/origin/donor",
    );
    blocked(
        &m,
        &f,
        "default branch",
        &format!("vwt -C {} status --until manual", f.display()),
    );
}
fn more_resources() {
    let (_t, m) = fixture();
    put(&m, ".vwt.local.toml", RESOURCE);
    commit(&m);
    fs::remove_file(m.join(".vwt.local.toml")).unwrap();
    assert_eq!(
        json(&m, "switch --child clean --dry-run")["planned_resources"],
        serde_json::json!([])
    );
    ok(&m, "switch --child clean --path ../clean");
    let (_t, m) = fixture();
    put(
        &m,
        ".vwt.toml",
        "[hooks]\npost_init=['sleep 0.1; touch ../ready']\n[[resource]]\nname='db'\nup='test -f ../ready'\ndown='true'\n",
    );
    commit(&m);
    ok(&m, "--yes switch -c child --background --path ../child");
    let f = m.with_file_name("child");
    fs::remove_file(f.join(".vwt.toml")).unwrap();
    assert_eq!(
        json(&f, "switch --child nested --dry-run")["planned_resources"][0]["name"],
        "db"
    );
    assert!(!call(&f, "switch --child nested").status.success());
    let (_t, m) = fixture();
    let f = tree(&m, "parent");
    for n in ["a", "b"] {
        ok(&f, &format!("switch --child {n} --path ../{n}"));
    }
    let b = m.with_file_name("b");
    put(&b, ".vwt.toml", RESOURCE);
    commit(&b);
    put(&m.with_file_name("a"), "dirty", "a");
    let err = call(&m, "remove parent --recursive");
    let msg = String::from_utf8_lossy(&err.stderr);
    assert!(
        !err.status.success() && msg.contains("dirty") && msg.contains("resource"),
        "{msg}"
    );
    let (_t, m) = fixture();
    let f = tree(&m, "topic");
    put(&f, "topic", "new");
    commit(&f);
    ok(&m, "swap topic");
    let fail =
        vibe_wt::run_undo_with_swap_phase_hook(&m, &WtEnv::empty(), &Default::default(), |s| {
            if s == "switch-a" {
                Err(vibe_wt::WtError::InvalidInput {
                    field: "test".into(),
                    reason: "stop".into(),
                })
            } else {
                Ok(())
            }
        });
    assert!(fail.is_err());
    ok(&m, "undo 1");
    use vibe_wt::ops_journal::*;
    for (id, age) in [("op-old", 120000), ("op-now", 0)] {
        let mut e = JournalEntry::new(JournalVerb::Squash, true, "sample");
        e.created_at_ms -= age;
        e.op_id = id.into();
        append_entry(&m.join(".git"), &e).unwrap();
    }
    let l = ok(&m, "undo --list");
    assert!(
        l.contains("#1  just now  sample  [op-now]") && l.contains("#2  2m ago  sample  [op-old]"),
        "{l}"
    );
}
