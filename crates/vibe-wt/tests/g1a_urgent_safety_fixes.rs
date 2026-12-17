specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

#[test]
fn g1a_frozen_publish_args_has_expected_oid_field() {
    let args = vibe_wt::cli::PublishArgs {
        target: None,
        remote: None,
        to: None,
        force_with_lease: true,
        expected_oid: Some("0123456789abcdef0123456789abcdef01234567".into()),
        allow_dirty: false,
        dry_run: true,
    };
    assert_eq!(
        args.expected_oid.as_deref(),
        Some("0123456789abcdef0123456789abcdef01234567")
    );
}

use std::{
    fs,
    io::{Read, Write},
    path::Path,
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};

fn ok(out: Output) -> String {
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn git(p: &Path, args: &[&str]) -> String {
    ok(Command::new("git")
        .current_dir(p)
        .args(args)
        .output()
        .unwrap())
}
fn repo() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    git(d.path(), &["init", "-qb", "main"]);
    git(d.path(), &["config", "user.name", "Tester"]);
    git(d.path(), &["config", "user.email", "tester@example.test"]);
    git(d.path(), &["config", "commit.gpgsign", "false"]);
    git(d.path(), &["commit", "--allow-empty", "-qm", "first"]);
    d
}
fn vwt(p: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vwt"))
        .current_dir(p)
        .env("HOME", p)
        .env("XDG_CONFIG_HOME", p)
        .env_remove("ORCA_TERMINAL_HANDLE")
        .env_remove("VWT_CONFIG_PATH")
        .env_remove("VWT_DIRECTIVE_CD_FILE")
        .args(["--plain"])
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn g1a_force_with_lease_rejects_interloper_and_stale_local_equality() {
    let d = repo();
    let p = d.path();
    let bare = tempfile::tempdir().unwrap();
    let b = bare.path();
    git(b, &["init", "--bare", "-q"]);
    git(p, &["remote", "add", "origin", b.to_str().unwrap()]);
    let first = git(p, &["rev-parse", "HEAD"]);
    ok(vwt(p, &["publish", "--to", "feat"]));
    assert_eq!(git(p, &["rev-parse", "refs/remotes/origin/feat"]), first);
    git(p, &["commit", "--allow-empty", "-qm", "interloper"]);
    let interloper = git(p, &["rev-parse", "HEAD"]);
    git(p, &["push", b.to_str().unwrap(), "HEAD:refs/heads/feat"]);
    git(p, &["reset", "--hard", &first]);
    assert!(
        !vwt(p, &["publish", "--to", "feat", "--force-with-lease"])
            .status
            .success()
    );
    assert_eq!(git(b, &["rev-parse", "refs/heads/feat"]), interloper);
    git(b, &["update-ref", "-d", "refs/heads/feat"]);
    assert!(
        !vwt(p, &["publish", "--to", "feat", "--force-with-lease"])
            .status
            .success()
    );
    assert!(git(b, &["for-each-ref", "refs/heads/feat"]).is_empty());
    git(p, &["commit", "--amend", "--allow-empty", "-qm", "mine"]);
    let mine = git(p, &["rev-parse", "HEAD"]);
    git(b, &["update-ref", "refs/heads/feat", &interloper]);
    assert!(
        !vwt(p, &["publish", "--to", "feat", "--force-with-lease"])
            .status
            .success()
    );
    assert_eq!(git(b, &["rev-parse", "refs/heads/feat"]), interloper);
    ok(vwt(
        p,
        &[
            "publish",
            "--to",
            "feat",
            "--force-with-lease",
            "--expected-oid",
            &interloper,
        ],
    ));
    assert_eq!(git(b, &["rev-parse", "refs/heads/feat"]), mine);
    assert_eq!(git(p, &["rev-parse", "refs/remotes/origin/feat"]), mine);
    let refused = vwt(p, &["publish", "--to", "unseen", "--force-with-lease"]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("no locally observed remote state"));
    for args in [
        vec![
            "publish",
            "--to",
            "feat",
            "--force-with-lease",
            "--expected-oid",
            "bad",
        ],
        vec!["publish", "--to", "feat", "--expected-oid", &mine],
        vec!["step", "push", "--expected-oid", &mine],
    ] {
        assert!(!vwt(p, &args).status.success());
    }
    ok(vwt(
        p,
        &[
            "publish",
            "--to",
            "unseen",
            "--force-with-lease",
            "--expected-oid",
            "",
        ],
    ));
    assert_eq!(git(b, &["rev-parse", "refs/heads/unseen"]), mine);
}

#[test]
fn g1a_own_replay_preserves_original_author_name_email_and_date() {
    let d = repo();
    let p = d.path();
    ok(vwt(p, &["list"]));
    ok(vwt(p, &["switch", "--create", "topic"]));
    let listing = git(p, &["worktree", "list", "--porcelain"]);
    let topic_path = listing
        .split("\n\n")
        .find(|entry| entry.lines().any(|line| line == "branch refs/heads/topic"))
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .strip_prefix("worktree ")
        .unwrap();
    let p = Path::new(topic_path);
    fs::write(p.join("owned"), "Ada's change\n").unwrap();
    git(p, &["add", "owned"]);
    ok(Command::new("git")
        .current_dir(p)
        .env("GIT_AUTHOR_NAME", "Ada Lovelace")
        .env("GIT_AUTHOR_EMAIL", "ada@example.test")
        .env("GIT_AUTHOR_DATE", "2024-03-14T15:09:26+00:00")
        .args(["commit", "-qm", "original"])
        .output()
        .unwrap());
    assert_eq!(git(p, &["branch", "--show-current"]), "topic");
    let source_date = git(p, &["show", "-s", "--format=%at", "HEAD"]);
    assert_eq!(source_date, "1710428966");
    git(p, &["config", "user.name", "Other User"]);
    git(p, &["config", "user.email", "other@example.test"]);
    let source = git(p, &["rev-parse", "topic"]);
    let tree = git(p, &["rev-parse", "main^{tree}"]);
    let target = git(p, &["commit-tree", &tree, "-p", "main", "-m", "new target"]);
    git(p, &["branch", "target", &target]);
    ok(vwt(
        p,
        &[
            "move",
            "topic",
            "--to",
            "target",
            "--by",
            "branch",
            "--strategy",
            "own",
        ],
    ));
    assert_ne!(git(p, &["rev-parse", "topic"]), source);
    git(p, &["merge-base", "--is-ancestor", &target, "topic"]);
    assert_eq!(
        git(p, &["show", "-s", "--format=%an", "topic"]),
        "Ada Lovelace"
    );
    assert_eq!(
        git(p, &["show", "-s", "--format=%ae", "topic"]),
        "ada@example.test"
    );
    assert_eq!(
        git(p, &["show", "-s", "--format=%at", "topic"]),
        source_date
    );
    git(d.path(), &["worktree", "remove", topic_path]);
}

#[test]
fn g1a_run_git_with_timeout_isolates_stdin_from_open_nonempty_parent_pipe() {
    const GUARD: &str = "G1A_STDIN_HELPER";
    if std::env::var_os(GUARD).is_some() {
        let out = vibe_wt::git::run_git_with_timeout(
            &std::env::current_dir().unwrap(),
            &["hash-object", "--stdin"],
            Duration::from_secs(3),
            &[],
            None,
        )
        .unwrap();
        assert!(out.success);
        println!("{}", out.stdout_trimmed());
        return;
    }
    let d = repo();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .current_dir(d.path())
        .env(GUARD, "1")
        .args([
            "--exact",
            "g1a_run_git_with_timeout_isolates_stdin_from_open_nonempty_parent_pipe",
            "--nocapture",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"non-empty-parent-stdin\n").unwrap();
    stdin.flush().unwrap();
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if started.elapsed() > Duration::from_secs(8) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("helper blocked while parent stdin remained open");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut stdout = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut stdout)
        .unwrap();
    assert!(status.success(), "{stdout}");
    assert!(
        stdout
            .lines()
            .any(|line| line == "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391"),
        "{stdout}"
    );
    drop(stdin);
}

#[test]
fn g1a_prune_branches_uses_uniform_two_space_indent() {
    let d = repo();
    let p = d.path();
    ok(vwt(p, &["list"]));
    git(p, &["branch", "spare"]);
    let linked = tempfile::tempdir().unwrap();
    git(
        p,
        &["worktree", "add", linked.path().to_str().unwrap(), "spare"],
    );
    let text = ok(vwt(p, &["prune", "--branches", "--dry-run"]));
    let (_, rows) = text.split_once("Worktrees:").unwrap();
    let (worktrees, branches) = rows.split_once("Branches:").unwrap();
    for section in [worktrees, branches] {
        let details: Vec<_> = section
            .lines()
            .skip(1)
            .filter(|line| !line.is_empty())
            .collect();
        assert!(!details.is_empty(), "{text}");
        assert!(
            details
                .iter()
                .all(|line| line.starts_with("  ") && !line.starts_with("   ")),
            "{text}"
        );
    }
}
