#![deny(unsafe_code)]
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn run(root: &Path, exe: &str, args: &[&str]) -> Output {
    Command::new(exe)
        .current_dir(root)
        .env("VIBE_SETTINGS", root.join(".git/preferences"))
        .env("GIT_CONFIG_GLOBAL", root.join(".git/config-empty"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(args)
        .output()
        .unwrap()
}
fn git(root: &Path, args: &[&str]) -> Vec<u8> {
    let out = run(root, "git", args);
    assert!(out.status.success(), "{out:?}");
    out.stdout
}
fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    git(p, &["init", "-q", "-b", "main"]);
    git(p, &["config", "user.name", "Test"]);
    git(p, &["config", "user.email", "test@example.invalid"]);
    fs::write(p.join("f"), "one\ntwo\nthree\n").unwrap();
    git(p, &["add", "f"]);
    git(p, &["commit", "-qm", "base"]);
    fs::write(p.join("f"), "ONE\ntwo\nTHREE\n").unwrap();
    dir
}
const VWT: &str = env!("CARGO_BIN_EXE_vwt");
fn json(p: &Path, args: &[&str]) -> Value {
    let mut cmd = vec!["--json"];
    cmd.extend(args);
    let out = run(p, VWT, &cmd);
    assert!(out.status.success(), "{args:?} {out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}
#[test]
fn rejects_zero_without_mutation_and_preserves_busy_lock() {
    let dir = repo();
    let p = dir.path();
    let index = fs::read(p.join(".git/index")).unwrap();
    for args in [
        vec!["stage"],
        vec!["unstage"],
        vec!["commit", "-m", "test"],
        vec!["rollback"],
        vec!["shelf", "save"],
        vec!["changelist", "move", "changes"],
    ] {
        let mut cmd = args;
        cmd.extend(["--hunks", "f:0"]);
        let out = run(p, VWT, &cmd);
        assert!(!out.status.success(), "{cmd:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("one-based"),
            "{out:?}"
        );
    }
    assert!(!p.join(".git/vwt/changelists.json").exists());
    assert_eq!(fs::read(p.join(".git/index")).unwrap(), index);
    let lock = p.join(".git/index.lock");
    fs::write(&lock, "held").unwrap();
    let out = run(p, VWT, &["stage", "f", "--json"]);
    assert_eq!(out.status.code(), Some(73), "{out:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stderr).unwrap()["error"]["code"],
        "git-index-locked"
    );
    assert_eq!(fs::read(lock).unwrap(), b"held");
}
#[test]
fn active_list_commits_one_hunk_and_undo_restores_split() {
    let dir = repo();
    let p = dir.path();
    json(p, &["changelist", "create", "Docs"]);
    json(p, &["changelist", "move", "Docs", "--hunks", "f:1"]);
    json(p, &["changelist", "set-active", "Docs"]);
    let lists = json(p, &["changelist", "list"]);
    let status = json(p, &["changes"]);
    assert_eq!(status["generation"], lists["generation"]);
    assert_eq!(status["files"][0]["hunks"][0]["number"], 1);
    assert_eq!(
        status["files"][0]["hunks"][0]["list_id"],
        lists["active_id"]
    );
    assert_eq!(status["files"][0]["hunks"][1]["list_id"], "default");
    fs::write(
        p.join(".git/vwt/settings.toml"),
        "schema=1\n[vibe.git]\ncommit-mode='changelists'\n",
    )
    .unwrap();
    let r = json(p, &["commit", "-m", "partial"]);
    assert!(r["index_merge"]["conflicts"].as_array().unwrap().is_empty());
    assert_eq!(git(p, &["show", "HEAD:f"]), b"ONE\ntwo\nthree\n");
    json(p, &["undo"]);
    assert_eq!(json(p, &["changelist", "list"]), lists);
    json(p, &["changelist", "activate", "Изменения"]);
    assert_eq!(json(p, &["changelist", "list"])["active_id"], "default");
}
#[test]
fn selector_free_commit_uses_the_index_and_not_the_worktree() {
    let dir = repo();
    let p = dir.path();
    json(p, &["stage", "--hunks", "f:1"]);
    let index = fs::read(p.join(".git/index")).unwrap();
    let preview = json(p, &["commit", "--dry-run", "-m", "staged"]);
    assert!(preview["index_merge"].is_object());
    json(p, &["commit", "-m", "staged"]);
    assert_eq!(git(p, &["show", "HEAD:f"]), b"ONE\ntwo\nthree\n");
    json(p, &["undo"]);
    assert_eq!(fs::read(p.join(".git/index")).unwrap(), index);
    json(p, &["unstage", "--hunks", "f:1"]);
    json(p, &["stage", "--lines", "f:3-3"]);
    assert_eq!(git(p, &["show", ":f"]), b"one\ntwo\nTHREE\n");
}
