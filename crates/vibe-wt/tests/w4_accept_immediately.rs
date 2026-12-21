#![deny(unsafe_code)]
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use vibe_wt::{WtError, git_client::*};

struct Repo(tempfile::TempDir);
fn content(first: bool, second: bool) -> String {
    (1..=50)
        .map(|n| match n {
            12 if first => "first\n".to_owned(),
            40 if second => "second\n".to_owned(),
            _ => format!("line {n}\n"),
        })
        .collect()
}
fn ok(out: Output) -> String {
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}
impl Repo {
    fn root(&self) -> &Path {
        self.0.path()
    }
    fn git(&self, args: &[&str]) -> String {
        ok(Command::new("git")
            .current_dir(self.root())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args(args)
            .output()
            .unwrap())
    }
    fn cli(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_vwt"))
            .env("VIBE_SETTINGS", self.root().join(".git/user"))
            .arg("--chdir")
            .arg(self.root())
            .args(args)
            .output()
            .unwrap()
    }
    fn file(&self) -> PathBuf {
        self.root().join("a.rs")
    }
    fn settings(&self) -> PathBuf {
        self.root().join(".git/user/settings.toml")
    }
    fn configure(&self, mode: &str, immediate: bool, hooks: bool) {
        fs::write(self.settings(),format!("[vibe.git]\ncommit-mode = \"{mode}\"\naccept-commits-immediately = {immediate}\naccept-run-hooks = {hooks}\n")).unwrap();
    }
    fn new() -> Self {
        let r = Self(tempfile::tempdir().unwrap());
        r.git(&["init", "-b", "main"]);
        r.git(&["config", "user.name", "Test"]);
        r.git(&["config", "user.email", "test@example.org"]);
        r.git(&["config", "commit.gpgSign", "false"]);
        fs::create_dir(r.root().join(".git/user")).unwrap();
        fs::write(r.file(), content(false, false)).unwrap();
        r.git(&["add", "a.rs"]);
        r.git(&["commit", "-m", "base"]);
        fs::write(r.file(), content(true, true)).unwrap();
        r
    }
    fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"])
    }
    fn index(&self) -> String {
        self.git(&["show", ":a.rs"])
    }
    fn state(&self) -> (String, Vec<u8>, Vec<u8>, Option<Vec<u8>>) {
        (
            self.head(),
            fs::read(self.root().join(".git/index")).unwrap(),
            fs::read(self.file()).unwrap(),
            fs::read(self.root().join(".git/vwt/changelists.json")).ok(),
        )
    }
    fn opts(&self) -> AcceptHunkOptions {
        AcceptHunkOptions {
            user_settings_path: Some(self.settings()),
            ..Default::default()
        }
    }
    fn accept(&self, n: usize, opts: &AcceptHunkOptions) -> vibe_wt::WtResult<AcceptOutcome> {
        accept_hunk(self.root(), "wt0", "a.rs", &HunkTarget::Number(n), opts)
    }
    fn proposal(&self, n: usize) -> AcceptMessageProposal {
        resolve_accept_message(
            self.root(),
            "wt0",
            "a.rs",
            &HunkTarget::Number(n),
            Some(&self.settings()),
        )
        .unwrap()
    }
    fn split(&self) -> HunkKey {
        self.configure("changelists", true, true);
        let key = file_changes(self.root(), "wt0", "a.rs").unwrap().hunks[1]
            .key
            .clone();
        move_to_changelist(
            self.root(),
            "wt0",
            "Docs",
            Some("docs: update retry"),
            &[],
            std::slice::from_ref(&key),
        )
        .unwrap();
        key
    }
    fn stage(&self, n: usize) {
        stage_selection(
            self.root(),
            &[StageSelection {
                path: "a.rs".into(),
                hunks: vec![n],
                lines: vec![],
            }],
        )
        .unwrap();
    }
}
#[test]
fn stage_both_modes_and_translate_second_hunk() {
    for mode in ["staging", "changelists"] {
        let r = Repo::new();
        r.configure(mode, false, true);
        let before = r.state();
        let mut opts = r.opts();
        opts.dry_run = true;
        assert!(matches!(
            r.accept(1, &opts).unwrap(),
            AcceptOutcome::Staged { dry_run: true, .. }
        ));
        assert_eq!(before, r.state());
        opts.dry_run = false;
        r.accept(1, &opts).unwrap();
        assert_eq!(r.index(), content(true, false));
        r.accept(2, &opts).unwrap();
        assert_eq!(r.index(), content(true, true));
        assert_eq!(before.0, r.head());
    }
}
#[test]
fn immediate_keeps_foreign_staged_hunk() {
    let r = Repo::new();
    r.configure("staging", true, true);
    r.stage(2);
    let mut opts = r.opts();
    opts.message = Some("first only".into());
    let result = r.accept(1, &opts).unwrap();
    assert!(matches!(
        result,
        AcceptOutcome::Committed {
            message_source: AcceptMessageSource::Explicit,
            ..
        }
    ));
    assert_eq!(r.git(&["show", "HEAD:a.rs"]), content(true, false));
    assert_eq!(r.index(), content(true, true));
    assert!(r.git(&["diff", "--cached"]).contains("+second"));
    assert_eq!(fs::read_to_string(r.file()).unwrap(), content(true, true));
}
#[test]
fn split_comment_commit_and_exact_undo() {
    let r = Repo::new();
    let key = r.split();
    r.stage(1);
    let proposal = r.proposal(2);
    assert_eq!(proposal.message, "docs: update retry");
    assert_eq!(proposal.list_name.as_deref(), Some("Docs"));
    assert_eq!(proposal.source, AcceptMessageSource::ListComment);
    assert_eq!(r.proposal(1).message, "edit: a.rs");
    r.configure("staging", true, true);
    assert_eq!(r.proposal(2).source, AcceptMessageSource::Template);
    assert_eq!(r.proposal(2).message, "edit: a.rs");
    r.configure("changelists", true, true);
    let before = r.state();
    assert!(before.3.is_some());
    let mut opts = r.opts();
    opts.interactive_tty = true;
    accept_hunk(
        r.root(),
        "wt0",
        "a.rs",
        &HunkTarget::Key(key.clone()),
        &opts,
    )
    .unwrap();
    assert_eq!(r.git(&["show", "HEAD:a.rs"]), content(false, true));
    assert_eq!(
        r.git(&["log", "-1", "--format=%s"]).trim(),
        proposal.message
    );
    assert_eq!(r.index(), content(true, true));
    assert!(r.git(&["diff", "--cached"]).contains("+first"));
    assert!(
        accept_hunk(r.root(), "wt0", "a.rs", &HunkTarget::Key(key), &opts)
            .unwrap_err()
            .to_string()
            .contains("stale")
    );
    ok(r.cli(&["undo"]));
    let after = r.state();
    assert_eq!(before.0, after.0);
    assert_eq!(before.1, after.1);
    assert_eq!(before.2, after.2);
    let layout = |bytes: Option<Vec<u8>>| {
        serde_json::from_slice::<Value>(&bytes.unwrap()).unwrap()["places"].clone()
    };
    assert_eq!(layout(before.3), layout(after.3));
}
#[test]
fn non_tty_requires_explicit_message_and_valid_number() {
    let r = Repo::new();
    r.configure("staging", true, true);
    let before = r.state();
    let mut opts = r.opts();
    assert!(matches!(
        r.accept(0, &opts),
        Err(WtError::InvalidInput { .. })
    ));
    assert!(matches!(
        r.accept(1, &opts),
        Err(WtError::AcceptMessageRequired)
    ));
    for dry in [false, true] {
        let mut args = vec!["accept", "a.rs:1", "--immediate"];
        if dry {
            args.push("--dry-run");
        }
        let out = r.cli(&args);
        assert!(!out.status.success());
        let text = String::from_utf8_lossy(&out.stderr);
        assert!(
            text.contains("Nothing committed; index unchanged")
                && text.contains(r#"add -m "<message>" or run in a terminal"#),
            "{out:?}"
        );
        args.push("--json");
        let out = r.cli(&args);
        assert!(!out.status.success());
        let v: Value = serde_json::from_slice(&out.stderr).unwrap_or_else(|_| panic!("{out:?}"));
        assert_eq!(v["error"]["code"], "accept-message-required", "{v}");
        assert!(v.to_string().contains("Nothing committed; index unchanged"));
    }
    opts.message = Some("   ".into());
    assert!(r.accept(1, &opts).is_err());
    assert_eq!(before, r.state());
    opts.message = Some("manual".into());
    r.accept(1, &opts).unwrap();
    assert_ne!(before.0, r.head());
}
#[cfg(unix)]
#[test]
fn hook_rejection_is_atomic_and_disable_is_respected() {
    use std::os::unix::fs::PermissionsExt;
    let r = Repo::new();
    r.split();
    r.stage(1);
    let hook = r.root().join(".git/hooks/pre-commit");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
    fs::set_permissions(hook, fs::Permissions::from_mode(0o755)).unwrap();
    let before = r.state();
    let mut opts = r.opts();
    opts.message = Some("test".into());
    assert!(r.accept(2, &opts).is_err());
    assert_eq!(before, r.state());
    r.configure("changelists", true, false);
    opts.run_hooks_override = Some(true);
    assert!(r.accept(2, &opts).is_err());
    assert_eq!(before, r.state());
    opts.run_hooks_override = None;
    r.accept(2, &opts).unwrap();
    assert_ne!(before.0, r.head());
}
#[test]
fn conflicting_index_refused_even_on_preview() {
    let r = Repo::new();
    r.configure("staging", true, true);
    fs::write(r.file(), content(true, false).replace("first", "conflict")).unwrap();
    r.git(&["add", "a.rs"]);
    fs::write(r.file(), content(true, true)).unwrap();
    let before = r.state();
    for dry in [true, false] {
        let mut args = vec!["accept", "a.rs:1", "-m", "test", "--json"];
        if dry {
            args.push("--dry-run");
        }
        let out = r.cli(&args);
        assert!(!out.status.success(), "{out:?}");
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            text.contains("conflicts") && text.contains("a.rs"),
            "{text}"
        );
        assert_eq!(before, r.state());
    }
}
#[test]
fn cli_preview_key_message_commit_and_undo() {
    let r = Repo::new();
    let config = r.root().join(".git/custom.toml");
    fs::write(
        &config,
        "[vibe.git]\naccept-commits-immediately=true\naccept-message-template='change: {path}'\n",
    )
    .unwrap();
    let config = config.to_str().unwrap();
    let before = r.state();
    let preview = ok(r.cli(&[
        "accept",
        "a.rs:1",
        "--config",
        config,
        "-m",
        "accepted",
        "--dry-run",
        "--json",
    ]));
    let v: Value = serde_json::from_str(&preview).unwrap();
    assert_eq!(v["action"], "commit_hunk");
    assert_eq!(v["message_source"], "explicit");
    assert_eq!(v["message"], "accepted");
    assert_eq!(v["non_tty_requires_message"], false);
    assert_eq!(v["run_hooks"], true);
    assert!(v["index_merge"].is_object() && v["hunk_key"].is_object());
    let key = v["hunk_key"].to_string();
    let staged = ok(r.cli(&["accept", "a.rs", "--hunk-key", &key, "--stage", "--dry-run"]));
    assert!(staged.contains("Would stage hunk 1"));
    assert!(
        !r.cli(&["accept", "a.rs:1", "--immediate", "--plain"])
            .status
            .success()
    );
    assert_eq!(before, r.state());
    let text = ok(r.cli(&["accept", "a.rs:1", "--config", config, "-m", "accepted"]));
    assert!(
        text.contains("Committed ") && text.contains("Undo: vwt undo"),
        "{text}"
    );
    assert_eq!(r.git(&["show", "HEAD:a.rs"]), content(true, false));
    ok(r.cli(&["undo"]));
    assert_eq!(before.0, r.head());
}
#[test]
fn undo_refuses_after_followup_or_remote_tracking_evidence() {
    for remote in [false, true] {
        let r = Repo::new();
        let mut opts = r.opts();
        opts.message = Some("first".into());
        commit_hunk(r.root(), "wt0", "a.rs", &HunkTarget::Number(1), &opts).unwrap();
        if remote {
            r.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        } else {
            r.git(&["commit", "--allow-empty", "-m", "next"]);
        }
        let before = r.state();
        let out = r.cli(&["undo"]);
        assert!(!out.status.success(), "{out:?}");
        let text = String::from_utf8_lossy(&out.stderr);
        assert!(
            if remote {
                text.contains("push") || text.contains("remote")
            } else {
                text.contains("HEAD") || text.contains("moved")
            },
            "{out:?}"
        );
        assert_eq!(before, r.state());
    }
}

#[test]
fn recorded_local_publish_blocks_undo_without_tracking_ref() {
    let r = Repo::new();
    let remote = tempfile::tempdir().unwrap();
    let dest = remote.path().to_str().unwrap();
    r.git(&["init", "--bare", dest]);
    r.git(&["remote", "add", "origin", dest]);
    ok(r.cli(&["accept", "a.rs:1", "--immediate", "-m", "publish"]));
    ok(r.cli(&["push", "origin", "-u"]));
    r.git(&["update-ref", "-d", "refs/remotes/origin/main"]);
    let before = r.state();
    let out = r.cli(&["undo"]);
    assert!(
        !out.status.success() && String::from_utf8_lossy(&out.stderr).contains("push"),
        "{out:?}"
    );
    assert_eq!(before, r.state());
}
