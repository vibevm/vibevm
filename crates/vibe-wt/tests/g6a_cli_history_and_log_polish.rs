use std::path::Path;
use vibe_wt::cli::format_log_line;
use vibe_wt::git_client::LogCommitRow;
use vibe_wt::replay_core::{RebaseOutcome, RebasePlan, start_interactive_rebase_with_summary};

#[test]
fn step0_api_surface_witness() {
    let _start: fn(&Path, &RebasePlan, Option<String>) -> vibe_wt::WtResult<RebaseOutcome> =
        start_interactive_rebase_with_summary;
    let _fmt: fn(&LogCommitRow, &[String], usize) -> String = format_log_line;
}

use std::{fs, process::Command};
const VWT: &str = env!("CARGO_BIN_EXE_vwt");
fn run(p: &Path, exe: &str, a: &[&str], success: bool) -> Vec<u8> {
    let o = Command::new(exe)
        .env("GIT_EDITOR", "true")
        .current_dir(p)
        .args(a)
        .output()
        .unwrap();
    assert_eq!(o.status.success(), success, "{a:?}: {o:?}");
    o.stdout
}
fn git(p: &Path, a: &[&str]) -> String {
    String::from_utf8(run(p, "git", a, true))
        .unwrap()
        .trim()
        .into()
}
fn cli(p: &Path, a: &[&str]) -> String {
    String::from_utf8(run(p, VWT, a, true)).unwrap()
}
fn oid(p: &Path, rev: &str) -> String {
    git(p, &["rev-parse", rev])
}
fn commit(p: &Path, file: &str, data: &[u8]) {
    fs::write(p.join(file), data).unwrap();
    git(p, &["add", file]);
    git(p, &["commit", "-m", file]);
}
fn repo() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    git(p, &["init", "-b", "main"]);
    git(p, &["config", "user.name", "Tester"]);
    git(p, &["config", "user.email", "tester@example.invalid"]);
    git(p, &["config", "commit.gpgsign", "false"]);
    git(p, &["config", "rerere.enabled", "false"]);
    commit(p, "base", b"base");
    git(p, &["branch", "topic"]);
    for f in ["A", "B", "C", "D"] {
        commit(p, f, f.as_bytes());
    }
    d
}
fn short(p: &Path, rev: &str) -> String {
    oid(p, rev)[..7].into()
}
fn undo(p: &Path, summary: &str) {
    let out = cli(p, &["undo", "--yes"]);
    assert!(out.contains(&format!("Undid: {summary}")), "{out}");
}
#[test]
fn history_matrix() {
    for (cmd, preview) in [
        ("cherry-pick topic", "cherry-pick 1 commit onto main"),
        ("revert HEAD", "revert 1 commit on main"),
        ("reset HEAD^ --hard", "reset main to TARGET (hard)"),
        ("reword HEAD^ -m changed", "reword TARGET on main: changed"),
        ("drop HEAD^", "drop 1 commit on main"),
        ("squash --commits HEAD~2 HEAD^", "squash 2 commits on main"),
        (
            "rebase -i HEAD~2 --step pick:HEAD^ --step drop:HEAD",
            "rebase main onto BASE (2 commits → 1)",
        ),
    ] {
        let d = repo();
        let p = d.path();
        git(p, &["switch", "topic"]);
        commit(p, "extra", b"topic");
        git(p, &["switch", "main"]);
        cli(p, &["list"]);
        let args = cmd.split_whitespace().collect::<Vec<_>>();
        let before = short(p, "HEAD");
        let target = short(p, "HEAD^");
        let base = short(p, "HEAD~2");
        let source = short(p, "topic");
        let dry = [&args[..], &["--dry-run"]].concat();
        let out = cli(p, &dry);
        assert_eq!(
            out.lines().next().unwrap(),
            format!("Would {preview}")
                .replace("TARGET", &target)
                .replace("BASE", &base)
        );
        assert!(!out.to_lowercase().contains("preview:") && !out.contains("->"));
        if args[0] == "rebase" {
            assert!(out.contains("\n  Pick "));
        }
        assert!(cli(p, &[&dry[..], &["--quiet"]].concat()).is_empty());
        let _: serde_json::Value =
            serde_json::from_str(&cli(p, &[&dry[..], &["--json"]].concat())).unwrap();
        if args[0] == "reset" {
            fs::write(p.join("A"), "dirty").unwrap();
        }
        let out = cli(p, &args);
        let after = short(p, "HEAD");
        assert_eq!(out.lines().last(), Some("Undo: vwt undo"));
        assert!(!out.contains("->"));
        let delta = format!("({before} → {after})");
        let (result, summary) = match args[0] {
            "reset" => {
                assert!(out.contains("Working tree changes saved to shelf (restored by vwt undo)"));
                (
                    format!("Reset main to {target} (hard), was {before}"),
                    format!("reset of main (back to {before})"),
                )
            }
            "reword" => {
                assert_eq!(git(p, &["log", "-1", "--format=%s"]), "D");
                (
                    format!("Reworded {target} → {after} on main: changed"),
                    format!("reword of {target}"),
                )
            }
            "drop" => (
                format!("Dropped 1 commit on main {delta}"),
                format!("drop of {target} on main"),
            ),
            "cherry-pick" => (
                format!("Cherry-picked 1 commit onto main {delta}"),
                format!("cherry-pick of {source} onto main"),
            ),
            "revert" => (
                format!("Reverted 1 commit on main {delta}"),
                format!("revert of {before} on main"),
            ),
            "squash" => (
                format!("Squashed 2 commits → 1 on main {delta}"),
                "squash of 2 commits on main".to_owned(),
            ),
            _ => (
                "Rebased main: 2 commits → 1 (1 dropped)".into(),
                format!("interactive rebase of main (back to {before})"),
            ),
        };
        assert_eq!(out.lines().next().unwrap(), result);
        undo(p, &summary);
        assert_eq!(short(p, "HEAD"), before);
    }
}
#[test]
fn pushed_and_children() {
    for cmd in [
        "reword HEAD -m new",
        "drop HEAD",
        "squash --commits HEAD^ HEAD",
        "rebase -i HEAD^ --step reword:HEAD:new",
    ] {
        let d = repo();
        let p = d.path();
        let extra = tempfile::tempdir().unwrap();
        let wt = extra.path().join("child");
        git(p, &["worktree", "add", "-b", "child", wt.to_str().unwrap()]);
        git(p, &["branch", "parked"]);
        git(p, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        cli(p, &["list"]);
        for name in ["child", "parked"] {
            vibe_wt::run_branch_set_target(p, &vibe_wt::WtEnv::empty(), name, "main", true, false)
                .unwrap();
        }
        let out = cli(
            p,
            &cmd.split_whitespace()
                .chain(["--allow-pushed"])
                .collect::<Vec<_>>(),
        );
        for msg in [
            "Warning: pushed to origin/main",
            "Child needs alignment: child (run: vwt rebase main in wt1)",
            "Child needs alignment: parked (run: vwt rebase main)",
        ] {
            assert!(out.contains(msg), "{cmd}: {out}");
        }
    }
}
#[test]
fn halts_and_pending_summary() {
    let d = repo();
    let p = d.path();
    git(p, &["switch", "topic"]);
    commit(p, "base", b"topic");
    git(p, &["switch", "main"]);
    commit(p, "base", b"main");
    cli(p, &["list"]);
    let tip = short(p, "HEAD");
    let out = cli(
        p,
        &[
            "rebase",
            "-i",
            "topic",
            "--step",
            "pick:HEAD^",
            "--step",
            "pick:HEAD",
        ],
    );
    assert_eq!(
        out.trim(),
        format!(
            "Rebase halted at step 2 of 2 ({tip} base): conflict in base\nResolve: vwt conflicts resolve base … · then: vwt rebase --continue · or: vwt rebase --abort"
        )
    );
    cli(p, &["rebase", "--abort"]);
    let out = cli(p, &["rebase", "-i", "HEAD^", "--step", "edit:HEAD"]);
    assert_eq!(
        out.trim(),
        format!(
            "Rebase halted for edit at step 1 of 1 ({tip} base)\nAmend your changes · then: vwt rebase --continue · or: vwt rebase --abort"
        )
    );
    cli(p, &["rebase", "--abort"]);
    let source = short(p, "topic");
    assert!(cli(p, &["cherry-pick", "topic"]).contains("halted"));
    fs::write(p.join("base"), "resolved").unwrap();
    git(p, &["add", "base"]);
    cli(p, &["conflicts", "continue"]);
    undo(p, &format!("cherry-pick of {source} onto main"));
}
#[test]
fn log_cells() {
    let mut row = LogCommitRow {
        oid: String::new(),
        short_oid: "1234567".into(),
        parents: vec![],
        author_name: "Tester".into(),
        author_email: String::new(),
        author_timestamp: 0,
        subject: "subject".into(),
    };
    let labels = [
        "main wt1".into(),
        "origin/main".into(),
        "origin/".to_owned() + &"x".repeat(95),
    ];
    let line = format_log_line(&row, &labels, 100);
    assert!(line.ends_with(" (main wt1, origin/main, +1)"));
    assert!(line.len() <= 100);
    row.author_name = "田中".into();
    row.subject = "界".repeat(16);
    for n in 40..110 {
        let line = format_log_line(&row, &labels, n);
        assert!(console::measure_text_width(&line) <= n, "{n}: {line}");
        assert!(
            line.ends_with("(+3)")
                || line.ends_with("(main wt1, +2)")
                || line.ends_with("(main wt1, origin/main, +1)"),
            "{line}"
        );
    }
    row.author_name = "人".repeat(200);
    row.subject = "界".repeat(200);
    let line = format_log_line(&row, &labels, 100);
    assert!(line.contains('界') && line.ends_with(" (+3)"));
    assert!(console::measure_text_width(&line) <= 100);
    assert!(console::measure_text_width(&format_log_line(&row, &[], 40)) <= 40);
}
