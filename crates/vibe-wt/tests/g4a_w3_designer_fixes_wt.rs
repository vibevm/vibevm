#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use vibe_wt::{
    git_client::{ConflictContinueOutcome, continue_in_progress_op_outcome},
    shelf::{ShelfPreviewFile, resolve_shelf_selector},
};

#[test]
fn g4a_frozen_w3_designer_fixes_exports_exist() {
    let _ = (
        resolve_shelf_selector as fn(&std::path::Path, &str) -> vibe_wt::WtResult<String>,
        continue_in_progress_op_outcome
            as fn(&std::path::Path) -> vibe_wt::WtResult<ConflictContinueOutcome>,
    );
    let sample = ShelfPreviewFile {
        rel_path: "a.rs".into(),
        layer: "working".into(),
        diff_text: String::new(),
        hunk_summary: Some("1 of 2 hunks".into()),
    };
    assert_eq!(sample.hunk_summary.as_deref(), Some("1 of 2 hunks"));
}

use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use vibe_wt::{WtError, git_client::ConflictOpKind, shelf::inspect_shelf_preview};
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

const CHANGED: &str = "ONE\n2\n3\n4\n5\n6\n7\n8\n9\nTEN\n";
#[test]
fn partial_preview_and_shelf_commands() {
    let d = repo();
    let p = d.path();
    let common = p.join(".git");
    put(p, "a.txt", CHANGED);
    cli(p, &["shelf", "list"]);
    for op in ["show", "unshelve", "delete"] {
        let mut args = vec!["shelf", op, "1"];
        if op != "show" {
            args.push("--dry-run")
        }
        assert!(
            !command(p, env!("CARGO_BIN_EXE_vwt"), &args)
                .status
                .success()
        );
    }
    let mut args = vec![
        "shelf",
        "save",
        "--hunks",
        "a.txt:1",
        "--title",
        "Partial token TTL",
        "--dry-run",
    ];
    assert_eq!(
        cli(p, &args),
        "Would shelve 1 file — Partial token TTL\n  a.txt (1 of 2 hunks)\n"
    );
    assert!(!common.join("vwt").exists());
    args.pop();
    assert_eq!(
        cli(p, &args),
        "Shelved 1 file — Partial token TTL\n  a.txt (1 of 2 hunks)\nRestore: vwt shelf unshelve 1\n"
    );
    let list = cli(p, &["shelf", "list"]);
    assert!(list.starts_with("1  Partial token TTL · 1 file · ") && !list.contains("shelf-"));
    let id = resolve_shelf_selector(&common, "#1").unwrap();
    assert!(id.starts_with("shelf-"));
    let files = inspect_shelf_preview(&common, &id).unwrap();
    assert_eq!(files[0].hunk_summary.as_deref(), Some("1 of 2 hunks"));
    assert_eq!(
        files[0].diff_text,
        "--- a/a.txt\n+++ b/a.txt\n@@ -1,4 +1,4 @@\n-one\n+ONE\n 2\n 3\n 4\n"
    );
    assert!(cli(p, &["shelf", "show", "1"]).contains("+ONE"));
    cli(p, &["shelf", "unshelve", "#1", "--dry-run"]);
    cli(p, &["shelf", "delete", "1", "--dry-run"]);
}
fn rename_shelf(p: &Path, from: &str, to: &str, stamp: u64) {
    let dir = p.join(".git/vwt/shelves");
    if from != to {
        fs::rename(dir.join(from), dir.join(to)).unwrap();
    }
    let file = dir.join(to).join("manifest.json");
    let mut m: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    m["created_at_ms"] = stamp.into();
    m["shelf_id"] = to.into();
    fs::write(file, serde_json::to_vec(&m).unwrap()).unwrap();
}
#[test]
fn actual_saved_index_and_selector_order() {
    let d = repo();
    let p = d.path();
    let common = p.join(".git");
    put(p, "a.txt", CHANGED);
    let mut args = vec![
        "shelf",
        "save",
        "--all",
        "--keep-local",
        "--title",
        "first",
        "--json",
    ];
    let saved = json(p, &args);
    rename_shelf(
        p,
        saved["shelf_id"].as_str().unwrap(),
        "shelf-aaa",
        u64::MAX,
    );
    args.pop();
    args.pop();
    args.push("second");
    assert!(cli(p, &args).ends_with("Restore: vwt shelf unshelve 2\n"));
    let second = resolve_shelf_selector(&common, "2").unwrap();
    rename_shelf(p, &second, "shelf-zzz", 1);
    for s in ["1", "#1", "shelf-aaa", "shelf-a"] {
        assert_eq!(resolve_shelf_selector(&common, s).unwrap(), "shelf-aaa");
    }
    for s in ["0", "#0", "3", "shelf-", "unknown", "../"] {
        assert!(matches!(
            resolve_shelf_selector(&common, s),
            Err(WtError::InvalidInput { .. })
        ));
    }
    assert!(cli(p, &["shelf", "list"]).starts_with("1  first ·"));
    rename_shelf(p, "shelf-aaa", "shelf-aaa", 1);
    assert_eq!(resolve_shelf_selector(&common, "1").unwrap(), "shelf-zzz");
    assert_eq!(
        json(p, &["shelf", "list", "--json"])["shelves"][0]["shelf_id"],
        "shelf-zzz"
    );
    assert!(cli(p, &["shelf", "list"]).starts_with("1  second ·"));
}
#[test]
fn commit_then_amend() {
    let d = repo();
    let p = d.path();
    put(p, "a.txt", CHANGED);
    let result = cli(p, &["commit", "--all", "-m", "change"]);
    assert!(result.ends_with("  a.txt\nUndo: vwt undo\n"));
    let args = ["commit", "--amend", "-m", "new message", "--dry-run"];
    assert!(cli(p, &args).starts_with("Would amend HEAD (message only)\n"));
    assert!(cli(p, &args[..4]).contains("on main: new message (message only)\n"));
}
fn divergent(rebase: bool) -> tempfile::TempDir {
    let d = repo();
    let p = d.path();
    git(p, &["checkout", "-qb", "topic"]);
    put(p, "a.txt", "topic one\n");
    commit(p);
    if rebase {
        put(p, "a.txt", "topic two\n");
        commit(p);
    }
    git(p, &["checkout", "main"]);
    put(p, "a.txt", "main\n");
    commit(p);
    let args = if rebase {
        git(p, &["checkout", "topic"]);
        ["rebase", "main"]
    } else {
        ["merge", "topic"]
    };
    assert!(!command(p, "git", &args).status.success());
    d
}
fn short(p: &Path) -> String {
    git(p, &["rev-parse", "--short=7", "HEAD"]).trim().into()
}
fn stage(p: &Path, content: &str) {
    put(p, "a.txt", content);
    git(p, &["add", "a.txt"]);
}
#[test]
fn merge_cli() {
    let d = divergent(false);
    let p = d.path();
    assert_eq!(
        cli(p, &["conflicts", "list"]),
        "Merge in progress: topic into main\na.txt: both modified — 1 chunk, 1 unresolved\n"
    );
    let list = json(p, &["conflicts", "list", "--json"]);
    let e = &list["entries"][0];
    assert_eq!(e["total_chunks"], 1);
    assert_eq!(e["has_markers"], true);
    let args = ["conflicts", "resolve", "a.txt", "--both", "--dry-run"];
    assert_eq!(
        cli(p, &args),
        "Would resolve a.txt (keeping both sides, ours first)\n"
    );
    assert!(!p.join(".git/vwt").exists());
    assert_eq!(
        cli(p, &args[..4]),
        "Resolved a.txt (keeping both sides, ours first)\n"
    );
    let out = cli(p, &["conflicts", "continue"]);
    assert_eq!(out, format!("Merge completed: {} on main\n", short(p)));
}
#[cfg(unix)]
#[test]
fn failed_merge_command_without_unmerged_entries() {
    use std::os::unix::fs::PermissionsExt;
    let d = divergent(false);
    let p = d.path();
    stage(p, "chosen\n");
    assert!(git(p, &["ls-files", "-u"]).is_empty());
    cli(p, &["conflicts", "continue", "--dry-run"]);
    assert!(!p.join(".git/vwt").exists());
    git(p, &["config", "core.hooksPath", ".git/hooks"]);
    let hook = p.join(".git/hooks/commit-msg");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    fs::write(&hook, "#!/bin/sh\nprintf rejected >&2\nexit 1\n").unwrap();
    fs::set_permissions(hook, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        matches!(continue_in_progress_op_outcome(p),Err(WtError::Git{args,stderr,..}) if args=="merge --continue" && stderr.contains("rejected"))
    );
    assert!(git(p, &["ls-files", "-u"]).is_empty());
}
#[test]
fn rebase_stops_again_then_completes() {
    for via_cli in [false, true] {
        let d = divergent(true);
        let p = d.path();
        let onto = short(p);
        assert!(
            cli(p, &["conflicts", "list"])
                .starts_with(&format!("Rebase in progress: topic onto {onto}\n"))
        );
        stage(p, "first resolution\n");
        if via_cli {
            assert_eq!(
                cli(p, &["conflicts", "continue"]),
                "Rebase continues: 1 conflict left\n"
            );
        } else {
            let r = continue_in_progress_op_outcome(p).unwrap();
            assert_eq!(r.operation, ConflictOpKind::Rebase);
            assert!(!r.completed);
            assert_eq!(r.remaining_conflicts, 1);
        }
        stage(p, "second resolution\n");
        if via_cli {
            let out = cli(p, &["conflicts", "continue"]);
            assert_eq!(out, format!("Rebase completed: {} on topic\n", short(p)));
        } else {
            let r = continue_in_progress_op_outcome(p).unwrap();
            assert!(r.completed, "{r:?}");
            assert_eq!(r.remaining_conflicts, 0);
            assert_eq!(r.branch.as_deref(), Some("topic"));
            assert_eq!(r.head_oid, Some(short(p)));
        }
    }
}
