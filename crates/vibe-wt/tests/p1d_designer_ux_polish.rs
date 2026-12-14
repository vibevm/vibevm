//! Wave 1 designer UX polish witnesses (6 output refinements).
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use std::process::Command;

#[test]
fn p1d_step0_empty_branch_state_red_baseline() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap().join("acme");
    std::fs::create_dir(&root).unwrap();
    for args in [
        vec!["init", "-qb", "main"],
        vec!["config", "user.name", "T"],
        vec!["config", "user.email", "t@e.invalid"],
        vec!["commit", "--allow-empty", "-qm", "init"],
    ] {
        assert!(
            Command::new("git")
                .current_dir(&root)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let vwt = env!("CARGO_BIN_EXE_vwt");
    assert!(
        Command::new(vwt)
            .current_dir(&root)
            .args(["branch", "create", "feat/empty", "--from", "main"])
            .status()
            .unwrap()
            .success()
    );
    let list = Command::new(vwt)
        .current_dir(&root)
        .args(["branch", "list"])
        .output()
        .unwrap();
    assert!(list.status.success());
    let stdout = String::from_utf8_lossy(&list.stdout);
    assert!(
        stdout.contains("no commits"),
        "expected 'no commits' for empty branch, got:\n{stdout}"
    );
}

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Output,
};
fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
}
fn fixture() -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap().join("acme");
    fs::create_dir(&root).unwrap();
    git(&root, &["init", "-qb", "main"]);
    git(&root, &["config", "user.name", "T"]);
    git(&root, &["config", "user.email", "t@e.invalid"]);
    fs::write(root.join("base"), "base").unwrap();
    fs::write(root.join(".gitignore"), "target/\n.env.vwt\n").unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "-qm", "base"]);
    (t, root)
}
fn run(root: &Path, home: &Path, args: &[&str]) -> Output {
    let out = Command::new(env!("CARGO_BIN_EXE_vwt"))
        .current_dir(root)
        .args(args)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("xdg"))
        .env_remove("ORCA_TERMINAL_HANDLE")
        .env_remove("VWT_CONFIG_PATH")
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    out
}
fn text(root: &Path, home: &Path, args: &[&str]) -> String {
    String::from_utf8(run(root, home, args).stdout).unwrap()
}
fn row<'a>(table: &'a str, name: &str) -> &'a str {
    table
        .lines()
        .find(|l| l.split_whitespace().next() == Some(name))
        .unwrap()
}
#[test]
fn p1d_empty_and_merged_states_and_adopt_target_receipts() {
    let (t, root) = fixture();
    let home = t.path();
    text(&root, home, &["branch", "create", "own", "--from", "main"]);
    git(&root, &["switch", "own"]);
    fs::write(root.join("base"), "own work").unwrap();
    git(&root, &["commit", "-qam", "own work"]);
    git(&root, &["switch", "main"]);
    git(&root, &["merge", "--ff-only", "own"]);
    text(
        &root,
        home,
        &["branch", "create", "empty", "--from", "main"],
    );
    let table = text(&root, home, &["branch", "list"]);
    assert!(row(&table, "empty").ends_with("no commits"), "{table}");
    assert!(row(&table, "own").ends_with("merged"), "{table}");
    assert!(row(&table, "main").ends_with("default"), "{table}");
    let unmerged = text(&root, home, &["branch", "list", "--only-unmerged"]);
    assert!(
        !unmerged.contains("empty") && !unmerged.contains("own"),
        "{unmerged}"
    );
    git(&root, &["branch", "ext/orphan"]);
    for (flags, expected) in [
        (
            vec!["--dry-run"],
            "Would adopt branch ext/orphan, parent main\n",
        ),
        (vec![], "Adopted branch ext/orphan, parent main\n"),
        (
            vec!["--also-target", "--dry-run"],
            "Would adopt branch ext/orphan, parent main, target main\n",
        ),
        (
            vec!["--also-target"],
            "Adopted branch ext/orphan, parent main, target main\n",
        ),
        (
            vec![],
            "Adopted branch ext/orphan, parent main, target main\n",
        ),
    ] {
        let mut args = vec!["branch", "adopt", "ext/orphan", "main"];
        args.extend(flags);
        assert_eq!(text(&root, home, &args), expected);
    }
    let json: serde_json::Value =
        serde_json::from_str(&text(&root, home, &["branch", "list", "--json"])).unwrap();
    let branches = json["branches"].as_array().unwrap();
    let empty = branches.iter().find(|b| b["name"] == "empty").unwrap();
    assert_eq!(empty["has_own_commits"], false);
    assert_eq!(empty["integrated"], true);
    assert!(empty.get("shelf_layers").is_none());
    let mut legacy = empty.clone();
    legacy.as_object_mut().unwrap().remove("has_own_commits");
    let decoded: vibe_wt::BranchListEntry = serde_json::from_value(legacy).unwrap();
    assert!(!decoded.has_own_commits && decoded.shelf_layers.is_empty());
}
fn snapshot(root: &Path) -> BTreeMap<PathBuf, (bool, Vec<u8>, std::time::SystemTime)> {
    let mut result = BTreeMap::new();
    for e in fs::read_dir(root).unwrap() {
        let p = e.unwrap().path();
        let m = fs::symlink_metadata(&p).unwrap();
        assert!(!m.is_symlink());
        let bytes = if m.is_dir() {
            result.extend(snapshot(&p));
            vec![]
        } else {
            fs::read(&p).unwrap()
        };
        result.insert(p, (m.is_dir(), bytes, m.modified().unwrap()));
    }
    result
}
#[test]
fn p1d_private_shelf_layers_list_without_writes() {
    let (t, root) = fixture();
    let home = t.path();
    text(&root, home, &["branch", "create", "other"]);
    fs::write(root.join("base"), "staged").unwrap();
    git(&root, &["add", "base"]);
    fs::write(root.join("private"), "untracked").unwrap();
    text(&root, home, &["switch", "other", "--here"]);
    let before = snapshot(home);
    let table = text(&root, home, &["branch", "list"]);
    assert!(
        row(&table, "main").contains("shelf: staged + untracked"),
        "{table}"
    );
    let json: serde_json::Value =
        serde_json::from_str(&text(&root, home, &["branch", "list", "--json"])).unwrap();
    let main = json["branches"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["name"] == "main")
        .unwrap();
    assert_eq!(
        main["shelf_layers"],
        serde_json::json!(["staged", "untracked"])
    );
    assert_eq!(snapshot(home), before);
}
#[test]
fn p1d_switch_two_lines_resource_short_selector_and_status_rows() {
    let (t, root) = fixture();
    let home = t.path();
    fs::write(
        root.join(".vwt.toml"),
        "[[resource]]\nname='db'\nup='true'\ndown='true'\n",
    )
    .unwrap();
    git(&root, &["add", ".vwt.toml"]);
    git(&root, &["commit", "-qm", "resources"]);
    let wt = home.join("work");
    text(
        &root,
        home,
        &[
            "--yes",
            "switch",
            "-c",
            "topic",
            "--path",
            wt.to_str().unwrap(),
            "--no-cd",
        ],
    );
    text(&root, home, &["branch", "create", "other"]);
    for (args, verb, tense) in [
        (
            vec!["switch", "other", "--here", "--dry-run"],
            "Would switch",
            "remain",
        ),
        (vec!["switch", "other", "--here"], "Switched", "remained"),
    ] {
        let out = run(&wt, home, &args);
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            format!(
                "{verb} place topic (wt1) to branch other\n  path: {}\n",
                wt.display()
            )
        );
        let warning = String::from_utf8(out.stderr).unwrap();
        assert_eq!(warning.lines().count(), 2, "{warning}");
        assert!(
            warning.starts_with(&format!(
                "Warning: resources of slot 1 (db) in place `topic` {tense} in `topic` state"
            )),
            "{warning}"
        );
        assert!(
            warning.ends_with("\n  recreate with: vwt resources recreate wt1\n"),
            "{warning}"
        );
    }
    run(&wt, home, &["resources", "recreate", "wt1", "--dry-run"]);
    let status = text(&wt, home, &["status"]);
    assert!(
        status.contains("Hooks:      0 active\nTrash:      0 ready\n"),
        "{status}"
    );
}
