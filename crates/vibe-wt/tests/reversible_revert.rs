#![deny(unsafe_code)]
use std::{fs, path::Path, process::Command};
use vibe_wt::{
    RepoContext, WtEnv,
    git_client::*,
    local_history::{HistoryReason, LocalHistoryStore},
};

const OLD: &[u8] = b"one\r\nmiddle\r\nthree";
const NEW: &[u8] = b"ONE\r\nmiddle\r\nTHREE";
const PARTIAL: &[u8] = b"one\r\nmiddle\r\nTHREE";
fn fixture() -> (tempfile::TempDir, WtEnv) {
    let tmp = tempfile::tempdir().unwrap();
    let mut env = WtEnv::empty();
    env.xdg_data_home = Some(tmp.path().join("data"));
    env.config_path = Some(tmp.path().join("prefs.toml"));
    fs::write(tmp.path().join("text"), NEW).unwrap();
    (tmp, env)
}
fn init(root: &Path) -> RepoContext {
    let git = |args: &[&str]| {
        assert!(
            Command::new("git")
                .current_dir(root)
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    git(&["init", "-q"]);
    git(&["config", "core.autocrlf", "false"]);
    fs::write(root.join("text"), OLD).unwrap();
    git(&["add", "text"]);
    git(&[
        "-c",
        "user.name=test",
        "-c",
        "user.email=test@example.com",
        "commit",
        "-qm",
        "base",
    ]);
    fs::write(root.join("text"), NEW).unwrap();
    RepoContext::discover(root).unwrap()
}
fn first() -> HunkSelection {
    HunkSelection {
        hunk_index: 0,
        lines: None,
    }
}
#[test]
fn revert_one_hunk_and_undo_git_and_nogit() {
    let (tmp, env) = fixture();
    let root = tmp.path();
    let repo = init(root);
    let (old, new, hunks) = inspect_raw_hunks(&repo, root, Some("HEAD"), None, "text").unwrap();
    assert_eq!(hunks.len(), 2);
    let after = synthesize_partial_revert_bytes(&old, &new, &hunks, &first()).unwrap();
    assert_eq!(after, PARTIAL);
    let (plain, plain_env) = fixture();
    for (root, env, git) in [(root, &env, true), (plain.path(), &plain_env, false)] {
        let file = root.join("text");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&file, fs::Permissions::from_mode(0o751)).unwrap();
        }
        let perms = fs::metadata(&file).unwrap().permissions();
        let receipt =
            revert_hunk_or_lines_reversible(root, env, "text", &new, &after, "first hunk").unwrap();
        assert_eq!(fs::read(&file).unwrap(), PARTIAL);
        assert_eq!(fs::metadata(&file).unwrap().permissions(), perms);
        let store = if git {
            LocalHistoryStore::open_git(&repo.git_common_dir, Default::default())
        } else {
            LocalHistoryStore::open_nogit(env, Default::default())
        }
        .unwrap();
        let (entry, bytes) = store
            .show_revision(
                &receipt.worktree_key,
                Path::new("text"),
                &receipt.revision_id,
            )
            .unwrap();
        assert_eq!(entry.reason, HistoryReason::BeforeRollback);
        assert_eq!(bytes, NEW);
        // Move the revision away from timeline position one.
        vibe_wt::local_history::capture_before_reversible_revert(
            root, env, "text", PARTIAL, "later", "other",
        )
        .unwrap();
        undo_reversible_revert(root, env, &receipt).unwrap();
        assert_eq!(fs::read(&file).unwrap(), NEW);
        assert_eq!(fs::metadata(&file).unwrap().permissions(), perms);
    }
}
fn refused(root: &Path, env: &WtEnv, expected: &[u8], why: &str) {
    let path = root.join("text");
    let before = fs::metadata(&path).unwrap();
    let err = revert_hunk_or_lines_reversible(root, env, "text", expected, PARTIAL, "first")
        .unwrap_err()
        .to_string();
    assert!(err.contains(why), "{err}");
    assert_eq!(fs::read(&path).unwrap(), NEW);
    let after = fs::metadata(&path).unwrap();
    assert_eq!(before.modified().unwrap(), after.modified().unwrap());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(before.ino(), after.ino());
    }
}
#[test]
fn revert_disabled_including_selective_rollback() {
    let (tmp, env) = fixture();
    let root = tmp.path();
    fs::write(
        env.config_path.as_ref().unwrap(),
        "[history]\nenabled=false",
    )
    .unwrap();
    refused(root, &env, NEW, "disabled");
    init(root);
    let mut selection = SelectionSet::default();
    let paths = ["text".into()];
    selection.select_all(&paths);
    selection.select_hunk("text", first());
    let err =
        rollback_selected_changes_with_env(root, &selection, &paths, &Default::default(), &env)
            .unwrap_err();
    assert!(err.to_string().contains("disabled"), "{err}");
    assert_eq!(fs::read(root.join("text")).unwrap(), NEW);
}
#[test]
fn revert_blocked_store_and_drift() {
    let (tmp, env) = fixture();
    refused(tmp.path(), &env, OLD, "changed");
    assert!(!env.history_nogit_dir().unwrap().exists());
    fs::write(env.xdg_data_home.as_ref().unwrap(), "block").unwrap();
    refused(tmp.path(), &env, NEW, "permissions");
    let repo = init(tmp.path());
    fs::create_dir_all(repo.git_common_dir.join("vwt")).unwrap();
    fs::write(repo.git_common_dir.join("vwt/history"), "block").unwrap();
    refused(tmp.path(), &env, NEW, "permissions");
}
#[test]
fn revert_excluded_binary() {
    let (tmp, env) = fixture();
    let file = tmp.path().join("text");
    fs::write(&file, b"\0binary").unwrap();
    let err = revert_hunk_or_lines_reversible(tmp.path(), &env, "text", b"\0binary", OLD, "test")
        .unwrap_err();
    assert!(err.to_string().contains("binary"));
    assert_eq!(fs::read(file).unwrap(), b"\0binary");
}
#[cfg(unix)]
#[test]
fn revert_refuses_symlink_leaf_and_ancestor() {
    let (tmp, env) = fixture();
    let root = tmp.path();
    for (link, target, rel) in [("leaf", "text", "leaf"), ("parent", ".", "parent/text")] {
        std::os::unix::fs::symlink(target, root.join(link)).unwrap();
        assert!(revert_hunk_or_lines_reversible(root, &env, rel, NEW, OLD, "test").is_err());
        assert!(root.join(link).is_symlink());
        assert_eq!(fs::read(root.join("text")).unwrap(), NEW);
    }
}
#[test]
fn patch_synth_bounded_work_and_base() {
    let (tmp, _) = fixture();
    let p = tmp.path();
    let repo = init(p);
    let check = |rev| {
        assert!(
            inspect_raw_hunks_bounded(&repo, p, rev, None, "text", 3)
                .unwrap_err()
                .to_string()
                .contains("limit")
        )
    };
    check(None);
    fs::write(p.join("text"), b"x").unwrap();
    check(Some("HEAD"));
    fs::File::create(p.join("text"))
        .unwrap()
        .set_len(RAW_HUNK_HARD_BYTES as u64 + 1)
        .unwrap();
    assert!(inspect_raw_hunks(&repo, p, None, None, "text").is_err());
    assert!(inspect_raw_hunks_bounded(&repo, p, None, None, "text", usize::MAX).is_err());
}

#[test]
fn revert_one_added_line() {
    let (tmp, env) = fixture();
    let root = tmp.path();
    let repo = init(root);
    let (old, new, hunks) = inspect_raw_hunks(&repo, root, Some("HEAD"), None, "text").unwrap();
    let line = HunkSelection {
        hunk_index: 0,
        lines: Some(vec![LineRange { start: 1, end: 1 }]),
    };
    let after = synthesize_partial_revert_bytes(&old, &new, &hunks, &line).unwrap();
    let receipt =
        revert_hunk_or_lines_reversible(root, &env, "text", &new, &after, "one line").unwrap();
    assert_eq!(fs::read(root.join("text")).unwrap(), b"middle\r\nTHREE");
    undo_reversible_revert(root, &env, &receipt).unwrap();
    assert_eq!(fs::read(root.join("text")).unwrap(), NEW);
}
