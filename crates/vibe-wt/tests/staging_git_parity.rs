#![deny(unsafe_code)]
//! Differential checks use independent patches, not the implementation's diff.
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use vibe_wt::{WtError, git_client::*};
fn git(p: &Path, args: &[&str]) -> Vec<u8> {
    run(p, args, &[])
}
fn run(p: &Path, args: &[&str], data: &[u8]) -> Vec<u8> {
    let mut child = Command::new("git")
        .current_dir(p)
        .env("LC_ALL", "C")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", p.join(".git/no-global"))
        .env("GIT_AUTHOR_DATE", "2024-01-02T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2024-01-02T00:00:00Z")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(data).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
fn put(p: &Path, name: &str, data: impl AsRef<[u8]>) {
    fs::write(p.join(name), data).unwrap()
}
fn init(p: &Path) {
    git(p, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.org"),
        ("core.autocrlf", "false"),
        ("commit.gpgsign", "false"),
        ("core.hooksPath", ".git/hooks"),
    ] {
        git(p, &["config", key, value]);
    }
}
fn base(p: &Path) {
    git(p, &["add", "-A"]);
    git(p, &["commit", "-qm", "base"]);
}
fn twins(setup: impl Fn(&Path)) -> (tempfile::TempDir, tempfile::TempDir) {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    for p in [a.path(), b.path()] {
        init(p);
        setup(p)
    }
    (a, b)
}
fn work(p: &Path) -> Vec<(PathBuf, u32, Vec<u8>)> {
    let mut rows = vec![];
    for e in fs::read_dir(p).unwrap() {
        let e = e.unwrap();
        if e.file_name() == ".git" {
            continue;
        }
        let path = e.path();
        let m = path.symlink_metadata().unwrap();
        let b = if m.is_symlink() {
            fs::read_link(&path)
                .unwrap()
                .as_os_str()
                .as_encoded_bytes()
                .to_vec()
        } else {
            fs::read(&path).unwrap()
        };
        #[cfg(unix)]
        let mode = std::os::unix::fs::MetadataExt::mode(&m);
        #[cfg(not(unix))]
        let mode = u32::from(m.is_symlink());
        rows.push((e.file_name().into(), mode, Sha256::digest(b).to_vec()));
    }
    rows.sort();
    rows
}
fn equal(a: &Path, b: &Path) {
    for args in [
        &["ls-files", "-s", "-z"][..],
        &[
            "diff",
            "--cached",
            "--binary",
            "--full-index",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
        ],
        &["write-tree"],
        &["rev-parse", "--revs-only", "HEAD"],
    ] {
        assert_eq!(git(a, args), git(b, args), "{args:?}")
    }
    assert_eq!(work(a), work(b))
}
fn whole(name: &str) -> StageSelection {
    StageSelection {
        path: name.into(),
        ..Default::default()
    }
}
fn patch(p: &Path, change: &str, reverse: bool) {
    let mut args = vec!["apply", "--cached", "--unidiff-zero"];
    if reverse {
        args.push("-R")
    }
    run(p, &args, format!("--- a/f\n+++ b/f\n{change}").as_bytes());
}
#[test]
fn first_middle_last_discontiguous_and_reverse() {
    let edits = [
        "@@ -1 +1 @@\n-a\n+A\n",
        "@@ -3 +3 @@\n-c\n+C\n",
        "@@ -5 +5 @@\n-e\n+E\n",
    ];
    for ns in [vec![1], vec![2], vec![3], vec![1, 3], vec![1, 2, 3]] {
        let (a, b) = twins(|p| {
            put(p, "f", "a\nb\nc\nd\ne\n");
            base(p);
            put(p, "f", "A\nb\nC\nd\nE\n")
        });
        let (p, q) = (a.path(), b.path());
        let changes = ns.iter().map(|&n| edits[n - 1]).collect::<String>();
        let s = [StageSelection {
            hunks: ns,
            ..whole("f")
        }];
        stage_selection(p, &s).unwrap();
        patch(q, &changes, false);
        equal(p, q);
        let back = [StageSelection {
            hunks: (1..=s[0].hunks.len()).collect(),
            ..whole("f")
        }];
        unstage_selection(p, &back).unwrap();
        patch(q, &changes, true);
        equal(p, q);
    }
}
#[test]
fn lines_insert_delete_no_final_newline_and_crlf() {
    for (old, new, n, change) in [
        ("a\nb\n", "x\ny\na\nb\n", 1, "@@ -0,0 +1 @@\n+x\n"),
        ("a\nb\nc\n", "a\n", 2, "@@ -2 +1,0 @@\n-b\n"),
        (
            "a\n",
            "a\nb",
            2,
            "@@ -1,0 +2 @@\n+b\n\\ No newline at end of file\n",
        ),
        ("a\r\nb\r\n", "a\r\nB\r\n", 2, "@@ -2 +2 @@\n-b\n+B\n"),
        ("a\nb\n", "A\nB\n", 2, "@@ -2 +2 @@\n-b\n+B\n"),
    ] {
        let (a, b) = twins(|p| {
            put(p, ".gitattributes", "f text eol=crlf\n");
            put(p, "f", old);
            base(p);
            put(p, "f", new)
        });
        let (p, q) = (a.path(), b.path());
        let s = [StageSelection {
            lines: vec![LineRange { start: n, end: n }],
            ..whole("f")
        }];
        stage_selection(p, &s).unwrap();
        patch(q, change, false);
        equal(p, q);
        unstage_selection(p, &s).unwrap();
        patch(q, change, true);
        equal(p, q);
    }
}
#[test]
fn literal_binary_unborn_delete_rename_and_mode() {
    let (a, b) = twins(|p| {
        put(p, "-new :[*]", b"a\0b");
        put(p, "old", "base");
        put(p, "mode", "script");
        put(p, "delete", "bye");
    });
    let (p, q) = (a.path(), b.path());
    stage_selection(p, &[whole("-new :[*]")]).unwrap();
    git(q, &["--literal-pathspecs", "add", "--", "-new :[*]"]);
    equal(p, q);
    unstage_selection(p, &[whole("-new :[*]")]).unwrap();
    git(
        q,
        &["--literal-pathspecs", "rm", "--cached", "--", "-new :[*]"],
    );
    equal(p, q);
    for r in [p, q] {
        base(r);
        fs::rename(r.join("old"), r.join("new")).unwrap();
        fs::remove_file(r.join("delete")).unwrap();
        put(r, "-new :[*]", b"b\0a");
        #[cfg(unix)]
        {
            use std::os::unix::fs::{PermissionsExt, symlink};
            symlink("new", r.join("link")).unwrap();
            fs::set_permissions(r.join("mode"), fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    let mut paths = vec![
        whole("old"),
        whole("new"),
        whole("delete"),
        whole("-new :[*]"),
    ];
    if cfg!(unix) {
        paths.extend([whole("mode"), whole("link")])
    }
    stage_selection(p, &paths).unwrap();
    git(q, &["add", "-A"]);
    equal(p, q);
    unstage_selection(p, &paths).unwrap();
    git(q, &["reset", "HEAD", "--", "."]);
    equal(p, q);
}
fn undo(p: &Path) -> vibe_wt::WtResult<vibe_wt::UndoReport> {
    vibe_wt::run_undo(p, &vibe_wt::WtEnv::empty(), &Default::default())
}
fn selected(p: &Path, dry: bool) -> vibe_wt::WtResult<CommitReport> {
    let mut s = SelectionSet::default();
    s.select_all(&["f".into()]);
    let mut opts = SelectiveCommitOptions::new("selected");
    opts.dry_run = dry;
    commit_selected_changes_ext(p, &s, &["f".into()], &opts)
}
fn fixture(p: &Path) {
    put(p, "f", "a\nb\nc\n");
    put(p, "other", "before");
    base(p);
    put(p, "f", "A\nb\nc\n");
    put(p, "other", "after");
    git(p, &["add", "-A"]);
    put(p, "f", "a\nB\nc\n")
}
fn snapshot(p: &Path) -> (Vec<u8>, Vec<u8>) {
    (
        git(p, &["rev-parse", "HEAD"]),
        fs::read(p.join(".git/index")).unwrap(),
    )
}
#[test]
fn adjacent_t5_preserves_same_file_and_sibling_and_exact_undo() {
    let (a, b) = twins(fixture);
    let (p, q) = (a.path(), b.path());
    let before = snapshot(p);
    let preview = selected(p, true).unwrap();
    assert_eq!(snapshot(p), before);
    let result = selected(p, false).unwrap();
    assert_eq!(result.index_merge, preview.index_merge);
    assert_eq!(git(p, &["show", "HEAD:f"]), b"a\nB\nc\n");
    assert_eq!(git(p, &["show", ":f"]), b"A\nB\nc\n");
    assert_eq!(git(p, &["show", ":other"]), b"after");
    let pin = format!("refs/vwt/undo-pin/{}", result.op_id.unwrap());
    assert_eq!(git(p, &["show", &format!("{pin}:f")]), b"A\nb\nc\n");
    git(p, &["gc", "--prune=now"]);
    undo(p).unwrap();
    assert_eq!(snapshot(p), before);
    equal(p, q);
    assert!(git(p, &["for-each-ref", &pin]).is_empty());
}
#[test]
fn exact_index_never_adds_disk_and_undo_checks_publication_and_drift() {
    let (a, b) = twins(fixture);
    let (p, q) = (a.path(), b.path());
    let before = snapshot(p);
    let r = commit(
        p,
        &SelectionSet::default(),
        &[],
        &CommitOptions::new("index"),
    )
    .unwrap();
    assert_eq!(git(p, &["show", "HEAD:f"]), b"A\nb\nc\n");
    assert_eq!(work(p), work(q));
    let after = snapshot(p);
    let tip = r.commit_oid.unwrap();
    git(p, &["update-ref", "refs/remotes/origin/other", &tip]);
    assert!(undo(p).is_err());
    assert_eq!(after, snapshot(p));
    git(p, &["update-ref", "-d", "refs/remotes/origin/other"]);
    put(p, ".git/vwt/pushed-tips.json", format!("[\"{tip}\"]"));
    assert!(undo(p).is_err());
    assert_eq!(after, snapshot(p));
    put(p, ".git/vwt/pushed-tips.json", "[]");
    git(p, &["add", "f"]);
    assert!(undo(p).is_err());
    git(p, &["reset", "HEAD", "--", "f"]);
    undo(p).unwrap();
    assert_eq!(before, snapshot(p));
    equal(p, q);
}
#[test]
fn overlapping_changes_fail_before_hooks_and_lock_or_invalid_selectors_never_mutate() {
    let (a, _) = twins(fixture);
    let p = a.path();
    put(p, "f", "different\nb\nc\n");
    let before = snapshot(p);
    let disk = work(p);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        put(p, ".git/hooks/pre-commit", "#!/bin/sh\ntouch ran\n");
        fs::set_permissions(
            p.join(".git/hooks/pre-commit"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
    for dry in [true, false] {
        assert!(matches!(
            selected(p, dry),
            Err(WtError::IndexMergeConflict { .. })
        ));
    }
    for n in [0, 99] {
        assert!(
            stage_selection(
                p,
                &[StageSelection {
                    hunks: vec![n],
                    ..whole("f")
                }]
            )
            .is_err()
        );
    }
    put(p, ".git/index.lock", "owner");
    let e = stage_selection(p, &[whole("f")]).unwrap_err();
    assert_eq!(e.exit_code(), 73);
    assert_eq!(e.error_code(), "git-index-locked");
    assert!(matches!(
        selected(p, false),
        Err(WtError::GitIndexLocked { .. })
    ));
    assert_eq!(fs::read(p.join(".git/index.lock")).unwrap(), b"owner");
    assert_eq!(snapshot(p), before);
    assert_eq!(work(p), disk);
}
#[test]
fn unmerged_paths_refuse_every_writer() {
    let (a, _) = twins(fixture);
    let p = a.path();
    let oid = String::from_utf8(git(p, &["rev-parse", "HEAD:f"])).unwrap();
    let oid = oid.trim();
    run(
        p,
        &["update-index", "--index-info"],
        format!(
            "0 {}\tf\n100644 {oid} 1\tf\n100644 {oid} 2\tf\n",
            "0".repeat(oid.len())
        )
        .as_bytes(),
    );
    let before = snapshot(p);
    assert!(stage_selection(p, &[whole("other")]).is_err());
    assert!(unstage_selection(p, &[whole("other")]).is_err());
    assert!(
        selected(p, false)
            .unwrap_err()
            .to_string()
            .contains("unmerged")
    );
    assert_eq!(snapshot(p), before);
}

#[cfg(unix)]
#[test]
fn hooks_may_edit_message_but_not_candidate_tree() {
    use std::os::unix::fs::PermissionsExt;
    let (a, _) = twins(fixture);
    let p = a.path();
    let before = snapshot(p);
    let hook = ".git/hooks/prepare-commit-msg";
    put(p, hook, "#!/bin/sh\ngit add f\n");
    fs::set_permissions(p.join(hook), fs::Permissions::from_mode(0o755)).unwrap();
    let exact = || {
        commit(
            p,
            &SelectionSet::default(),
            &[],
            &CommitOptions::new("original"),
        )
    };
    assert!(
        exact()
            .unwrap_err()
            .to_string()
            .contains("modified the candidate")
    );
    assert_eq!(before, snapshot(p));
    put(p, hook, "#!/bin/sh\nprintf edited > \"$1\"\n");
    exact().unwrap();
    assert_eq!(git(p, &["show", "-s", "--format=%s", "HEAD"]), b"edited\n");
    put(p, ".git/index.lock", "busy");
    assert!(matches!(undo(p), Err(WtError::GitIndexLocked { .. })));
    assert_eq!(fs::read(p.join(".git/index.lock")).unwrap(), b"busy");
}
#[test]
fn selected_commit_matches_independent_git_tree_and_undo() {
    let (a, b) = twins(|p| {
        put(p, "f", "one\ntwo\nthree\n");
        put(p, "other", "before");
        base(p);
        put(p, "other", "staged");
        put(p, "f", "one\ntwo\nTHREE\n");
        git(p, &["add", "-A"]);
        put(p, "f", "ONE\ntwo\nTHREE\n")
    });
    let (p, q) = (a.path(), b.path());
    let original = snapshot(p);
    let mut s = SelectionSet::default();
    s.select_hunk(
        "f",
        HunkSelection {
            hunk_index: 0,
            lines: None,
        },
    );
    let r = commit_selected_changes_ext(
        p,
        &s,
        &["f".into()],
        &SelectiveCommitOptions::new("selected"),
    )
    .unwrap();
    git(q, &["reset", "HEAD", "--", "."]);
    patch(q, "@@ -1 +1 @@\n-one\n+ONE\n", false);
    let expected = git(q, &["write-tree"]);
    assert_eq!(git(p, &["rev-parse", "HEAD^{tree}"]), expected);
    // Reuse only the generated commit metadata so independent trees share the same HEAD.
    let raw = git(p, &["cat-file", "commit", "HEAD"]);
    run(q, &["hash-object", "-w", "-t", "commit", "--stdin"], &raw);
    git(q, &["update-ref", "HEAD", &r.commit_oid.unwrap()]);
    git(q, &["add", "-A"]);
    equal(p, q);
    undo(p).unwrap();
    assert_eq!(original, snapshot(p));
}

#[test]
fn cli_preview_validates_without_publishing() {
    let temp = tempfile::tempdir().unwrap();
    let p = temp.path();
    init(p);
    put(p, "a.rs", "one\ntwo\n");
    base(p);
    put(p, "a.rs", "changed\ntwo\n");
    for verb in ["stage", "unstage"] {
        if verb == "unstage" {
            git(p, &["add", "a.rs"]);
        }
        let index = || {
            (
                git(p, &["ls-files", "-s"]),
                fs::read(p.join(".git/index")).unwrap(),
                fs::read(p.join(".git/vwt/changelists.json")).ok(),
            )
        };
        let before = index();
        let preview = |flag: &str, spec: &str| {
            Command::new(env!("CARGO_BIN_EXE_vwt"))
                .current_dir(p)
                .args([verb, "a.rs", flag, spec, "--dry-run", "--json"])
                .output()
                .unwrap()
        };
        let out = preview("--hunks", "a.rs:1");
        assert!(out.status.success(), "{out:?}");
        let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(json.get("staged").is_none());
        assert_eq!(json["dry_run"], true);
        assert_eq!(json["would_stage"], verb == "stage");
        assert_eq!(json["would_unstage"], verb == "unstage");
        assert_eq!(json["paths"], serde_json::json!(["a.rs"]));
        assert_eq!(
            json["selections"],
            serde_json::json!([{"path":"a.rs","hunks":[1],"lines":[]}])
        );
        assert_eq!(json["hunk_keys"].as_array().unwrap().len(), 1);
        let lines: serde_json::Value =
            serde_json::from_slice(&preview("--lines", "a.rs:1").stdout).unwrap();
        assert_eq!(lines["hunk_keys"], json["hunk_keys"]);
        for (flag, spec) in [
            ("--hunks", "a.rs:0"),
            ("--hunks", "a.rs:2"),
            ("--lines", "a.rs:1-9"),
        ] {
            assert!(!preview(flag, spec).status.success());
        }
        assert_eq!(before, index());
    }
}

#[test]
fn locked_index_cli_reports_remedy_and_code() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    init(p);
    put(p, "a", "one");
    put(p, ".git/index.lock", "busy");
    for flag in ["--plain", "--json"] {
        let out = Command::new(env!("CARGO_BIN_EXE_vwt"))
            .current_dir(p)
            .args(["stage", "a", flag])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(73));
        let text = String::from_utf8(out.stderr).unwrap();
        assert!(
            text.contains("index is locked by another Git process")
                && text.contains("index.lock is busy")
                && text.contains("if no Git process is running, remove the stale lock file"),
            "{text}"
        );
        if flag == "--json" {
            let v: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert_eq!(v["error"]["code"], "git-index-locked");
        }
        assert_eq!(fs::read(p.join(".git/index.lock")).unwrap(), b"busy");
    }
}
