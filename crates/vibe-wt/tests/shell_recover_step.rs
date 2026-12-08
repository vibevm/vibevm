//! Direct B3/B11/B12 handler tests (standalone and host dispatch land separately).
use clap::Parser;
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;
#[cfg(unix)]
use vibe_wt::recover;
use vibe_wt::{
    WtCli, WtCommand, WtEnv,
    cli::{ProfileArgs, ShellSubcommand},
    display::DisplayPolicy,
    shell::{ShellKind, complete, configure},
    step,
};

fn profile(path: &Path, install: bool, apply: bool, dry_run: bool) -> vibe_wt::WtResult<()> {
    let a = ProfileArgs {
        profile: Some(path.into()),
        shell: Some(ShellKind::Bash),
        apply,
        dry_run,
    };
    configure(
        &if install {
            ShellSubcommand::Install(a)
        } else {
            ShellSubcommand::Uninstall(a)
        },
        &WtEnv::empty(),
        DisplayPolicy::Plain,
    )
}
#[test]
fn profile_consent_and_byte_roundtrip() {
    let d = tempdir().unwrap();
    let path = d.path().join("absent").join("rc");
    profile(&path, true, false, true).unwrap();
    assert!(profile(&path, true, false, false).is_err());
    assert!(!path.parent().unwrap().exists());
    profile(&path, true, true, false).unwrap();
    assert!(path.exists());
    profile(&path, false, true, false).unwrap();
    assert!(!path.exists());
    for old in [
        &b""[..],
        b"# user",
        b"\xef\xbb\xbf# user\r\n# last",
        b"#user\r\n",
        b"\xff\xfe#\0u\0\r\0\n\0",
    ] {
        fs::write(&path, old).unwrap();
        profile(&path, true, true, false).unwrap();
        let installed = fs::read(&path).unwrap();
        profile(&path, true, true, false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), installed);
        profile(&path, false, true, false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), old)
    }
}
#[test]
fn refuse_malformed_and_edited_blocks() {
    let d = tempdir().unwrap();
    let p = d.path().join("rc");
    for text in [
        "# >>> vwt shell init >>>\n",
        "# <<< vwt shell init <<<\n",
        "# >>> vwt shell init >>>\n# >>> vwt shell init >>>\n",
    ] {
        fs::write(&p, text).unwrap();
        assert!(profile(&p, true, true, false).is_err());
        assert_eq!(fs::read_to_string(&p).unwrap(), text)
    }
    fs::write(&p, "").unwrap();
    profile(&p, true, true, false).unwrap();
    let edited = fs::read_to_string(&p)
        .unwrap()
        .replace("complete -F", "#complete -F");
    fs::write(&p, &edited).unwrap();
    assert!(profile(&p, false, true, false).is_err());
    assert_eq!(fs::read_to_string(&p).unwrap(), edited)
}
#[cfg(unix)]
#[test]
fn profile_mode_and_symlink_refusal() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let d = tempdir().unwrap();
    let p = d.path().join("rc");
    fs::write(&p, "keep").unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o640)).unwrap();
    profile(&p, true, true, false).unwrap();
    assert_eq!(
        fs::metadata(&p).unwrap().permissions().mode() & 0o777,
        0o640
    );
    let link = d.path().join("link");
    symlink(&p, &link).unwrap();
    assert!(profile(&link, false, true, false).is_err())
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
fn repository(p: &Path) {
    git(p, &["init", "-q", "-b", "main"]);
    git(p, &["config", "user.name", "Tester"]);
    git(p, &["config", "user.email", "tester@example.invalid"]);
    git(p, &["config", "commit.gpgsign", "false"]);
    git(p, &["commit", "--allow-empty", "-qm", "base"]);
    git(p, &["switch", "-qc", "feature/test"]);
}
fn run(p: &Path, args: &[&str]) -> vibe_wt::WtResult<serde_json::Value> {
    let cli =
        WtCli::try_parse_from(["vwt", "step"].into_iter().chain(args.iter().copied())).unwrap();
    let WtCommand::Step(a) = cli.command else {
        unreachable!()
    };
    step::run(p, &a.action, DisplayPolicy::Json)
}
#[test]
fn diff_squash_push_preserve_order_and_backup_tips() {
    let d = tempdir().unwrap();
    let p = d.path();
    repository(p);
    let base = git(p, &["rev-parse", "main"]);
    for msg in ["first", "second"] {
        fs::write(p.join("file"), msg).unwrap();
        git(p, &["add", "file"]);
        git(p, &["commit", "-qm", msg]);
    }
    let tip = git(p, &["rev-parse", "HEAD"]);
    assert_eq!(run(p, &["diff", "--files"]).unwrap()["diff"], "file\n");
    run(p, &["squash", "--dry-run"]).unwrap();
    assert!(git(p, &["for-each-ref", "refs/vwt/backup"]).is_empty());
    let r = run(p, &["squash"]).unwrap();
    let save = r["backup"].as_str().unwrap();
    assert!(save.starts_with("refs/vwt/backup/feature%2Ftest/"));
    assert_eq!(git(p, &["rev-parse", save]), tip);
    assert_eq!(git(p, &["log", "-1", "--format=%B"]), "first\n\nsecond");
    assert_eq!(git(p, &["rev-parse", "HEAD^"]), base);
    assert!(git(p, &["status", "--porcelain"]).is_empty());
    let r = run(p, &["push", "main"]).unwrap();
    assert_eq!(git(p, &["rev-parse", r["backup"].as_str().unwrap()]), base);
    assert_eq!(
        git(p, &["rev-parse", "main"]),
        git(p, &["rev-parse", "HEAD"])
    );
}
#[test]
fn refuse_checked_out_target_and_dirty_rebase() {
    let d = tempdir().unwrap();
    let p = d.path();
    repository(p);
    git(p, &["commit", "-qm", "next", "--allow-empty"]);
    let w = tempdir().unwrap();
    git(
        p,
        &["worktree", "add", "-q", w.path().to_str().unwrap(), "main"],
    );
    assert!(run(p, &["push", "main"]).is_err());
    fs::write(p.join("dirty"), "x").unwrap();
    assert!(run(p, &["rebase", "main"]).is_err());
    assert!(git(p, &["for-each-ref", "refs/vwt/backup"]).is_empty());
}
#[test]
fn publish_create_then_refuse_unapproved_rewrite() {
    let d = tempdir().unwrap();
    let p = d.path();
    repository(p);
    let bare = tempdir().unwrap();
    git(bare.path(), &["init", "--bare", "-q"]);
    git(
        p,
        &["remote", "add", "origin", bare.path().to_str().unwrap()],
    );
    let first = git(p, &["rev-parse", "HEAD"]);
    let r = run(p, &["publish", "--to", "out"]).unwrap();
    assert!(r["old"].is_null());
    assert_eq!(git(bare.path(), &["rev-parse", "out"]), first);
    git(
        p,
        &["commit", "--amend", "--allow-empty", "-qm", "alternate"],
    );
    assert!(run(p, &["push", "--remote", "origin", "--to", "out"]).is_err());
    let r = run(p, &["publish", "--to", "out", "--force-with-lease"]).unwrap();
    assert_eq!(r["old"], first);
    assert_eq!(git(p, &["rev-parse", r["backup"].as_str().unwrap()]), first);
}
#[test]
fn rebase_conflict_preserves_backup_and_git_abort_state() {
    let d = tempdir().unwrap();
    let p = d.path();
    repository(p);
    for (branch, text) in [("main", "left"), ("feature/test", "right")] {
        git(p, &["switch", branch]);
        fs::write(p.join("file"), text).unwrap();
        git(p, &["add", "file"]);
        git(p, &["commit", "-qm", text]);
    }
    let old = git(p, &["rev-parse", "HEAD"]);
    let error = run(p, &["rebase", "main"]).unwrap_err().to_string();
    assert!(error.contains("git rebase --continue") && error.contains("git rebase --abort"));
    assert_eq!(
        git(
            p,
            &["for-each-ref", "--format=%(objectname)", "refs/vwt/backup"]
        ),
        old
    );
    git(p, &["rebase", "--abort"]);
    assert_eq!(git(p, &["rev-parse", "HEAD"]), old);
}

#[test]
fn diff_preview_has_a_hard_output_limit() {
    let d = tempdir().unwrap();
    let p = d.path();
    repository(p);
    fs::write(p.join("file"), "x\n".repeat(200_000)).unwrap();
    git(p, &["add", "file"]);
    let r = run(p, &["diff", "main"]).unwrap();
    assert_eq!(r["truncated"], true);
    assert_eq!(r["diff"].as_str().unwrap().len(), 256 * 1024);
    assert!(git(p, &["for-each-ref", "refs/vwt/backup"]).is_empty());
}

#[test]
fn complete_from_metadata_without_audit_or_locks() {
    let d = tempdir().unwrap();
    let p = d.path();
    repository(p);
    let words = ["switch".into(), "fea".into()];
    assert_eq!(
        complete(Some(p), ShellKind::Bash, 1, &words),
        "feature/test\n"
    );
    assert!(!p.join(".git/vwt").exists());
    assert!(complete(None, ShellKind::Fish, 0, &["-".into()]).contains("--plain\n"));
}
#[cfg(unix)]
#[test]
fn deleted_directory_child() {
    if std::env::var_os("VWT_TEST_DELETED_CWD").is_none() {
        return;
    }
    let root = std::env::current_dir().unwrap();
    let lost = root.join("deleted subdir");
    fs::create_dir(&lost).unwrap();
    std::env::set_current_dir(&lost).unwrap();
    fs::remove_dir(&lost).unwrap();
    let mut env = WtEnv::empty();
    env.shell_cwd = Some(lost);
    let directive = root.join("directive");
    env.directive_cd_file = Some(directive.clone());
    let command = WtCli::try_parse_from(["vwt", "step", "diff"])
        .unwrap()
        .command;
    let verdict = recover::resolve(None, &env, None, &command, true).unwrap();
    assert_eq!(verdict, recover::Verdict::RecoverAndStop(root.clone()));
    assert_eq!(
        fs::read_to_string(directive).unwrap(),
        root.to_str().unwrap()
    );
    assert!(recover::resolve(Some(Path::new("typo")), &env, None, &command, false).is_err());
    assert!(recover::resolve(Some(&root.join("typo")), &env, None, &command, false).is_err());
}
#[cfg(unix)]
#[test]
fn deleted_cwd_does_not_retarget_step() {
    let d = tempdir().unwrap();
    repository(d.path());
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "deleted_directory_child"])
        .current_dir(d.path())
        .env("VWT_TEST_DELETED_CWD", "1")
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "{} {}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );
}
