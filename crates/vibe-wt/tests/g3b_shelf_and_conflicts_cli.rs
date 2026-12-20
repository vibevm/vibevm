#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use vibe_wt::cli::{ConflictsArgs, ConflictsSubcommand, ShelfArgs, ShelfSubcommand};

#[test]
fn g3b_frozen_shelf_and_conflicts_cli_exports_exist() {
    let _ = (
        std::any::type_name::<ShelfArgs>(),
        std::any::type_name::<ShelfSubcommand>(),
        std::any::type_name::<ConflictsArgs>(),
        std::any::type_name::<ConflictsSubcommand>(),
    );
}

use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
fn command(p: &Path, binary: &str, args: &[&str]) -> Output {
    let mut cmd = Command::new(binary);
    for key in vibe_wt::git::INHERITED_GIT_PATH_VARS {
        cmd.env_remove(key);
    }
    cmd.current_dir(p)
        .args(args)
        .env("VWT_PLAIN", "1")
        .output()
        .unwrap()
}
fn checked(p: &Path, binary: &str, args: &[&str]) -> String {
    let out = command(p, binary, args);
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
fn git(p: &Path, args: &[&str]) -> String {
    checked(p, "git", args)
}
fn cli(p: &Path, args: &[&str]) -> String {
    checked(p, env!("CARGO_BIN_EXE_vwt"), args)
}
fn json(p: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&cli(p, args)).unwrap()
}
fn put(p: &Path, name: &str, bytes: &str) {
    fs::write(p.join(name), bytes).unwrap();
}
fn commit(p: &Path) {
    git(p, &["add", "-A"]);
    git(p, &["commit", "-qm", "fixture"]);
}
fn repo() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    for args in [
        vec!["init", "-qb", "main"],
        vec!["config", "user.name", "Tester"],
        vec!["config", "user.email", "test@example.invalid"],
        vec!["config", "core.autocrlf", "false"],
    ] {
        git(p, &args);
    }
    put(p, "a.txt", "one\n2\n3\n4\n5\n6\n7\n8\n9\nten\n");
    put(p, ".env", "TOKEN=original\n");
    commit(p);
    d
}
// Include every directory, symlink target and file byte, including vwt and refs.
// Git may freshen existing alternate loose-object mtimes without changing bytes.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for entry in fs::read_dir(root).unwrap() {
        let p = entry.unwrap().path();
        let m = fs::symlink_metadata(&p).unwrap();
        let bytes = if m.is_symlink() {
            fs::read_link(&p)
                .unwrap()
                .as_os_str()
                .as_encoded_bytes()
                .to_vec()
        } else if m.is_dir() {
            vec![]
        } else {
            fs::read(&p).unwrap()
        };
        out.insert(p.clone(), bytes);
        if m.is_dir() && !m.is_symlink() {
            out.extend(snapshot(&p));
        }
    }
    out
}
fn readonly(p: &Path, args: &[&str]) -> String {
    let before = snapshot(p);
    let out = cli(p, args);
    assert_eq!(
        snapshot(p),
        before,
        "read-only {args:?} changed repository state"
    );
    out
}
fn fails(p: &Path, args: &[&str]) -> Output {
    let out = command(p, env!("CARGO_BIN_EXE_vwt"), args);
    assert!(!out.status.success(), "{args:?} unexpectedly succeeded");
    out
}
#[test]
fn g3b_cli_shelf_list_save_show_unshelve_delete_and_readonly_dry_run() {
    let d = repo();
    let p = d.path();
    readonly(p, &["shelf", "list"]);
    assert!(!p.join(".git/vwt").exists());
    let changed = "ONE\n2\n3\n4\n5\n6\n7\n8\n9\nTEN\n";
    put(p, "a.txt", changed);
    let out = readonly(
        p,
        &[
            "shelf",
            "save",
            "--dry-run",
            "--hunks",
            "a.txt:1",
            "--title",
            "wip",
        ],
    );
    assert!(out.contains("Would shelve 1 file") && out.contains("wip") && out.contains("a.txt"));
    assert!(!out.contains("file(s)"));
    assert!(!p.join(".git/vwt").exists());
    let saved = json(
        p,
        &[
            "shelf", "save", "--hunks", "a.txt:1", "--title", "wip", "--json",
        ],
    );
    let id = saved["shelf_id"].as_str().unwrap();
    assert_eq!(saved["partial_paths"], serde_json::json!(["a.txt"]));
    assert_eq!(
        fs::read_to_string(p.join("a.txt")).unwrap(),
        "one\n2\n3\n4\n5\n6\n7\n8\n9\nTEN\n"
    );
    let list: Value = serde_json::from_str(&readonly(p, &["shelf", "list", "--json"])).unwrap();
    assert_eq!(list["shelves"][0]["shelf_id"], id);
    let human = readonly(p, &["shelf", "list"]);
    assert!(!human.contains(id) && human.contains("wip") && human.contains("1 file"));
    let show = readonly(p, &["shelf", "show", id]);
    assert!(show.contains("a.txt") && show.contains("+ONE"));
    assert!(readonly(p, &["shelf", "unshelve", "--dry-run", id]).contains("Would unshelve 1 file"));
    assert!(cli(p, &["shelf", "unshelve", id]).contains("Unshelved 1 file"));
    assert_eq!(fs::read_to_string(p.join("a.txt")).unwrap(), changed);
    assert!(!p.join(".git/vwt/shelves").join(id).exists());
    put(p, ".env", "TOKEN=secret-value\n");
    let secret = json(
        p,
        &["shelf", "save", "--paths", ".env", "--keep-local", "--json"],
    );
    let sid = secret["shelf_id"].as_str().unwrap();
    for args in [
        vec!["shelf", "show", sid],
        vec!["--json", "shelf", "show", sid],
    ] {
        let show = readonly(p, &args);
        assert!(show.contains("[protected]"));
        assert!(!show.contains("secret-value") && !show.contains("TOKEN=original"));
    }
    assert!(readonly(p, &["shelf", "delete", sid, "--dry-run"]).contains("Would delete shelf"));
    cli(p, &["shelf", "delete", sid]);
    assert!(!p.join(".git/vwt/shelves").join(sid).exists());
    // Non-directories and private staging directories are not published shelves.
    fs::create_dir(p.join(".git/vwt/shelves/.staging-unused")).unwrap();
    put(p, ".git/vwt/shelves/not-a-directory", "ignored");
    readonly(p, &["shelf", "list"]);
    git(p, &["stash", "push", "-m", "compatibility"]);
    let oid = git(p, &["rev-parse", "refs/stash"]).trim().to_owned();
    assert!(readonly(p, &["shelf", "stash-list"]).contains("stash@{0}"));
    assert!(readonly(p, &["shelf", "stash-show", "0"]).contains("+ONE"));
    assert!(readonly(p, &["shelf", "list", "--include-stash"]).contains("Git stash:"));
    readonly(p, &["shelf", "stash-apply", "0", "--pop", "--dry-run"]);
    readonly(p, &["shelf", "stash-drop", "--dry-run", "0"]);
    let dropped = json(p, &["shelf", "stash-drop", "0", "--json"]);
    let backup = dropped["result"].as_str().unwrap();
    assert!(backup.starts_with("refs/vwt/backup/"));
    assert_eq!(git(p, &["rev-parse", backup]).trim(), oid);
    assert!(git(p, &["stash", "list"]).is_empty());
    assert!(!p.join(".git/vwt/family.json").exists());
}
fn conflicted_repo() -> tempfile::TempDir {
    let d = repo();
    let p = d.path();
    put(p, "text", "base\n");
    put(p, "moddel", "base\n");
    #[cfg(unix)]
    std::os::unix::fs::symlink("base", p.join("link")).unwrap();
    commit(p);
    git(p, &["checkout", "-qb", "other"]);
    put(p, "text", "theirs\n");
    fs::remove_file(p.join("moddel")).unwrap();
    #[cfg(unix)]
    {
        fs::remove_file(p.join("link")).unwrap();
        std::os::unix::fs::symlink("theirs", p.join("link")).unwrap();
    }
    commit(p);
    git(p, &["checkout", "-q", "main"]);
    put(p, "text", "ours\n");
    put(p, "moddel", "ours\n");
    #[cfg(unix)]
    {
        fs::remove_file(p.join("link")).unwrap();
        std::os::unix::fs::symlink("ours", p.join("link")).unwrap();
    }
    commit(p);
    assert_eq!(
        command(p, "git", &["merge", "other"]).status.code(),
        Some(1)
    );
    d
}
#[test]
fn g3b_cli_conflicts_list_resolve_continue_and_abort_dry_run_and_live() {
    let d = conflicted_repo();
    let p = d.path();
    let human = readonly(p, &["conflicts", "list"]);
    assert!(
        human.contains("Merge")
            && human.contains("both modified")
            && human.contains("modified vs deleted (ours kept) — whole-file choice")
            && !human.contains("\"BothModified\"")
    );
    let out: Value = serde_json::from_str(&readonly(p, &["--json", "conflicts", "list"])).unwrap();
    assert_eq!(out["in_progress"], "Merge");
    let entries = out["entries"].as_array().unwrap();
    assert!(
        entries
            .iter()
            .any(|e| e["rel_path"] == "text" && e["unresolved_chunks"] == 1)
    );
    assert!(
        entries
            .iter()
            .any(|e| e["rel_path"] == "moddel" && e["kind"]["ModifyDelete"]["kept_side"] == "Ours")
    );
    #[cfg(unix)]
    {
        assert!(human.contains("special"));
        assert!(
            entries
                .iter()
                .any(|e| e["rel_path"] == "link" && e["kind"] == "Special")
        );
    }
    assert!(!p.join(".git/vwt").exists());
    {
        let common = p.join(".git");
        let _held =
            vibe_wt::lease::acquire_mutation_lease_guard(&common, p, "foreign lease test").unwrap();
        let merge_head = fs::read(common.join("MERGE_HEAD")).unwrap();
        let index = fs::read(common.join("index")).unwrap();
        let text = fs::read(p.join("text")).unwrap();
        let moddel = fs::read(p.join("moddel")).unwrap();
        for action in ["continue", "abort"] {
            fails(p, &["conflicts", action]);
            assert_eq!(fs::read(common.join("MERGE_HEAD")).unwrap(), merge_head);
            assert_eq!(fs::read(common.join("index")).unwrap(), index);
            assert_eq!(fs::read(p.join("text")).unwrap(), text);
            assert_eq!(fs::read(p.join("moddel")).unwrap(), moddel);
        }
    }
    let before = snapshot(p);
    fails(p, &["conflicts", "resolve", "text", "--both", "--ours"]);
    fails(p, &["conflicts", "resolve", "text"]);
    fails(
        p,
        &["conflicts", "resolve", "moddel", "--both", "--dry-run"],
    );
    let out = fails(
        p,
        &[
            "conflicts",
            "resolve",
            "text",
            "--auto-nonconflicting",
            "--dry-run",
        ],
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("1 unresolved conflict chunks remain"));
    assert_eq!(snapshot(p), before);
    assert!(
        readonly(p, &["conflicts", "resolve", "text", "--both", "--dry-run"])
            .contains("Would resolve text")
    );
    cli(p, &["conflicts", "resolve", "text", "--both"]);
    assert_eq!(
        fs::read_to_string(p.join("text")).unwrap(),
        "ours\ntheirs\n"
    );
    cli(p, &["conflicts", "resolve", "moddel", "--ours"]);
    assert_eq!(fs::read_to_string(p.join("moddel")).unwrap(), "ours\n");
    #[cfg(unix)]
    {
        cli(p, &["conflicts", "resolve", "link", "--theirs"]);
        assert_eq!(fs::read_link(p.join("link")).unwrap(), Path::new("theirs"));
    }
    assert!(git(p, &["ls-files", "-u"]).is_empty());
    readonly(p, &["conflicts", "continue", "--dry-run"]);
    cli(p, &["conflicts", "continue"]);
    assert!(!p.join(".git/MERGE_HEAD").exists());
    assert_eq!(
        git(p, &["rev-list", "--parents", "-n", "1", "HEAD"])
            .split_whitespace()
            .count(),
        3
    );
    let d = conflicted_repo();
    let p = d.path();
    readonly(p, &["conflicts", "abort", "--dry-run"]);
    cli(p, &["conflicts", "abort"]);
    assert!(!p.join(".git/MERGE_HEAD").exists());
    assert!(git(p, &["ls-files", "-u"]).is_empty());
    assert_eq!(fs::read_to_string(p.join("text")).unwrap(), "ours\n");
}
