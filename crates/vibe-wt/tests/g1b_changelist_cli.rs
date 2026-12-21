#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use clap::Parser;
use vibe_wt::cli::{WtCli, WtCommand};

#[test]
fn g1b_frozen_changelist_subcommand_parses() {
    let cli = WtCli::try_parse_from(["vwt", "changelist", "list"]).unwrap();
    assert!(matches!(cli.command, WtCommand::Changelist(_)));
}

use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(root)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-b", "main"]);
    git(dir.path(), &["config", "user.name", "Test User"]);
    git(
        dir.path(),
        &["config", "user.email", "test@example.invalid"],
    );
    fs::write(dir.path().join("one.txt"), "first\n").unwrap();
    fs::write(dir.path().join("two.txt"), "second\n").unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-m", "initial"]);
    dir
}
fn cli(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vwt"))
        .current_dir(root)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("VWT_PLAIN", "1")
        .output()
        .unwrap()
}
fn ok(root: &Path, args: &[&str]) -> String {
    let output = cli(root, args);
    assert!(
        output.status.success(),
        "vwt {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}
fn json(root: &Path, args: &[&str]) -> Value {
    let mut full = vec!["--json", "changelist"];
    full.extend_from_slice(args);
    serde_json::from_str(&ok(root, &full)).unwrap()
}
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    fn walk(root: &Path, path: &Path, out: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
        for entry in fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            let meta = fs::symlink_metadata(&path).unwrap();
            let value = if meta.is_dir() {
                None
            } else if meta.is_symlink() {
                Some(
                    fs::read_link(&path)
                        .unwrap()
                        .to_string_lossy()
                        .as_bytes()
                        .to_vec(),
                )
            } else {
                Some(fs::read(&path).unwrap())
            };
            out.insert(path.strip_prefix(root).unwrap().to_path_buf(), value);
            if meta.is_dir() {
                walk(root, &path, out);
            }
        }
    }
    let mut result = BTreeMap::new();
    walk(root, root, &mut result);
    result
}
fn list<'a>(view: &'a Value, name: &str) -> &'a Value {
    view["lists"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["name"] == name)
        .unwrap()
}

#[test]
fn g1b_changelist_list_is_strictly_readonly_on_fresh_repo() {
    let dir = repo();
    let root = dir.path();
    fs::write(root.join("one.txt"), "dirty\n").unwrap();
    fs::write(root.join("untracked.txt"), "outside\n").unwrap();
    let before = snapshot(&root.join(".git"));
    let human = ok(root, &["changelist", "list"]);
    assert!(
        human.contains("Changes · active (1 file)\n  one.txt"),
        "{human}"
    );
    assert!(!human.contains("untracked.txt"));
    assert_eq!(human.lines().next(), Some("wt0 : main"));
    assert_eq!(snapshot(&root.join(".git")), before);
    let view = json(root, &["list"]);
    assert_eq!(view["place_id"], "wt0");
    assert_eq!(view["active_id"], "default");
    assert_eq!(
        list(&view, "Changes")["paths"],
        serde_json::json!(["one.txt"])
    );
    assert_eq!(list(&view, "Changes")["active"], true);
    assert!(ok(root, &["--quiet", "changelist", "list"]).is_empty());
    for path in [
        "vwt/changelists.json",
        "vwt/changelists.lock",
        "vwt/family.db",
        "vwt/logs/commands.jsonl",
    ] {
        assert!(!root.join(".git").join(path).exists(), "{path}");
    }
    assert_eq!(snapshot(&root.join(".git")), before);
}

#[test]
fn g1b_changelist_full_cli_lifecycle_human_and_json() {
    let dir = repo();
    let root = dir.path();
    let created = json(root, &["create", "Auth", "--activate"]);
    let auth_id = created["affected_list"]["id"].as_str().unwrap();
    assert_eq!(created["action"], "create");
    assert_eq!(created["active_id"], auth_id);
    fs::write(root.join("one.txt"), "dirty first\n").unwrap();
    assert!(ok(root, &["changelist", "list"]).contains("Auth · active (1 file)\n  one.txt"));
    fs::write(root.join("two.txt"), "dirty second\n").unwrap();
    let before = snapshot(&root.join(".git"));
    let human = ok(root, &["changelist", "list"]);
    assert!(
        human.contains("Auth · active (2 files)\n  one.txt\n  two.txt"),
        "{human}"
    );
    assert_eq!(
        list(&json(root, &["list"]), "Auth")["paths"],
        serde_json::json!(["one.txt", "two.txt"])
    );
    assert_eq!(snapshot(&root.join(".git")), before);
    let moved = json(root, &["move", "default", "./one.txt"]);
    assert_eq!(moved["action"], "move");
    assert_eq!(
        list(&moved, "Changes")["paths"],
        serde_json::json!(["one.txt"])
    );
    assert_eq!(
        list(&moved, "Auth")["paths"],
        serde_json::json!(["two.txt"])
    );
    let renamed = ok(root, &["changelist", "rename", "aUtH", "Billing"]);
    assert!(renamed.contains("Renamed changelist Billing"));
    assert!(renamed.contains("Billing · active (1 file)"));
    assert_eq!(list(&json(root, &["list"]), "Billing")["id"], auth_id);
    let deleted = json(root, &["delete", "Billing"]);
    assert_eq!(deleted["action"], "delete");
    assert_eq!(deleted["affected_list"]["id"], auth_id);
    assert_eq!(deleted["active_id"], "default");
    assert_eq!(deleted["lists"].as_array().unwrap().len(), 1);
    assert_eq!(
        list(&deleted, "Changes")["paths"],
        serde_json::json!(["one.txt", "two.txt"])
    );
    assert!(ok(root, &["changelist", "list"]).contains("Changes · active (2 files)"));
    for args in [
        vec!["changelist", "delete", "default"],
        vec!["changelist", "rename", "default", "X"],
    ] {
        assert!(!cli(root, &args).status.success());
    }
    assert!(ok(root, &["--quiet", "changelist", "create", "Quiet"]).is_empty());
    assert_eq!(json(root, &["activate", "Quiet"])["action"], "activate");
    assert_eq!(json(root, &["activate", "Changes"])["active_id"], "default");
    assert_eq!(json(root, &["activate", "Default"])["active_id"], "default");
    for path in ["../one.txt", "/one.txt", "missing.txt", ".git/config"] {
        assert!(
            !cli(root, &["changelist", "move", "Quiet", path])
                .status
                .success()
        );
    }
    fs::write(root.join("one.txt"), "first\n").unwrap();
    assert_eq!(
        list(&json(root, &["list"]), "Changes")["paths"],
        serde_json::json!(["two.txt"])
    );
}

#[test]
fn g1b_changelist_selected_linked_checkout_has_its_own_fallback_identity() {
    let dir = repo();
    let sibling = tempfile::tempdir().unwrap();
    let linked = sibling.path().join("linked");
    git(
        dir.path(),
        &["worktree", "add", "-b", "topic", linked.to_str().unwrap()],
    );
    fs::write(linked.join("one.txt"), "linked dirty\n").unwrap();
    fs::write(dir.path().join("two.txt"), "primary dirty\n").unwrap();
    let before = snapshot(&dir.path().join(".git"));
    let selected = json(dir.path(), &["--place", "branch:topic", "list"]);
    assert_eq!(selected["place_id"], "linked:linked");
    assert_eq!(
        list(&selected, "Changes")["paths"],
        serde_json::json!(["one.txt"])
    );
    assert_eq!(json(&linked, &["list"]), selected);
    assert_eq!(snapshot(&dir.path().join(".git")), before);
    json(
        dir.path(),
        &["--place", "branch:topic", "create", "Linked", "--activate"],
    );
    assert_eq!(json(&linked, &["list"])["active_id"], "cl-linked");
    assert_eq!(json(dir.path(), &["list"])["active_id"], "default");
}
