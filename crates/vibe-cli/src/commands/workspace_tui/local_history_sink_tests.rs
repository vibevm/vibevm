#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::editor::TextDocument;
use tempfile::tempdir;
fn setup(git: bool) -> (tempfile::TempDir, LocalHistorySink) {
    let dir = tempdir().unwrap();
    if git {
        assert!(
            Command::new("git")
                .args(["init", "-q"])
                .current_dir(dir.path())
                .status()
                .unwrap()
                .success()
        );
    }
    let mut env = WtEnv::default();
    env.home = Some(dir.path().into());
    env.vibe_settings = Some(dir.path().join("settings"));
    (dir, LocalHistorySink::with_env(env))
}
#[test]
fn saved_roundtrips_exact_utf16_crlf_in_both_stores() {
    for git in [true, false] {
        let (dir, sink) = setup(git);
        let root = dir.path().canonicalize().unwrap();
        let file = root.join("test.txt");
        let raw = b"\xff\xfeA\0\r\0\n\0B\0\n\0";
        fs::write(&file, "different").unwrap();
        TextDocument::from_bytes(raw, Some(file)).notify_saved_bytes(&sink, raw.as_slice().into());
        sink.flush();
        let prefs = HistoryPrefs::default();
        let store = if git {
            Store::open_git(&root.join(".git"), prefs)
        } else {
            Store::open_nogit(&sink.env, prefs)
        }
        .unwrap();
        let (entry, bytes) = store
            .show_revision(root.to_str().unwrap(), Path::new("test.txt"), 1)
            .unwrap();
        assert_eq!(bytes, raw);
        assert_eq!(entry.reason, Reason::Save);
    }
}
#[test]
fn preflight_and_capture_agree() {
    let (dir, sink) = setup(true);
    let root = dir.path();
    let folder = root.join("sub");
    fs::create_dir(&folder).unwrap();
    fs::write(root.join(".gitignore"), "ignored\n").unwrap();
    for name in [".env", "normal", "ignored"] {
        fs::write(folder.join(name), "text").unwrap();
    }
    fs::File::create(folder.join("binary"))
        .unwrap()
        .set_len(11 << 20)
        .unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(root, folder.join("link")).unwrap();
    let paths = std::slice::from_ref(&folder);
    let p = sink.preflight_delete(paths);
    assert_eq!(p.total_files, 4);
    assert!(p.has_exclusions());
    assert_eq!(p.excluded_secrets, [folder.join(".env")]);
    assert_eq!(p.excluded_too_large, [folder.join("binary")]);
    assert_eq!(p.excluded_gitignored, [folder.join("ignored")]);
    #[cfg(unix)]
    assert_eq!(p.skipped_symlinks, 1);
    let result = sink.capture_before_delete(paths).unwrap();
    assert_eq!(result.saved_files, 1);
    assert_eq!(result.excluded_secrets, 1);
    assert_eq!(result.excluded_too_large, 1);
    assert_eq!(result.excluded_gitignored, 1);
    assert_eq!(
        result.restore_command.as_deref(),
        Some("vwt history deleted sub")
    );
    assert!(
        sink.capture_before_delete(&[folder.join(".env")])
            .unwrap()
            .restore_command
            .is_none()
    );
    assert_eq!(
        sink.capture_before_delete(&[folder.join("normal"), folder.join(".env")])
            .unwrap()
            .restore_command
            .as_deref(),
        Some("vwt history deleted")
    );
}
#[cfg(unix)]
#[test]
fn capture_fails_closed_on_readonly_store() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, sink) = setup(true);
    let file = dir.path().join("normal");
    fs::write(&file, "text").unwrap();
    let paths = std::slice::from_ref(&file);
    assert_eq!(
        sink.capture_before_delete(paths)
            .unwrap()
            .restore_command
            .as_deref(),
        Some("vwt history restore normal 1")
    );
    let store = dir.path().join(".git/vwt/history");
    let old = fs::metadata(&store).unwrap().permissions();
    fs::set_permissions(&store, fs::Permissions::from_mode(0o500)).unwrap();
    let result = sink.capture_before_delete(paths);
    fs::set_permissions(&store, old).unwrap();
    assert!(result.is_err());
    assert!(file.exists());
}
#[test]
fn committed_rename_follows_lineage_and_warns_on_secret() {
    let (dir, sink) = setup(true);
    let root = dir.path().canonicalize().unwrap();
    let a = root.join("a");
    let b = root.join("b");
    TextDocument::from_str("alpha", Some(a.clone())).notify_saved(&sink);
    let rename = |src, dst| {
        sink.record(HistoryEvent::OpOutcome {
            op: Op::Rename,
            path: Some(src),
            dst: Some(dst),
            committed: true,
            op_id: "rename".into(),
        });
        sink.flush();
    };
    rename(a, b.clone());
    let store = Store::open_git(&root.join(".git"), HistoryPrefs::default()).unwrap();
    let key = root.to_str().unwrap();
    assert_eq!(
        store.show_revision(key, Path::new("b"), 1).unwrap().1,
        b"alpha"
    );
    rename(b, root.join(".env"));
    assert!(
        store
            .list_file(key, Path::new("b"))
            .unwrap()
            .secret_warning
            .is_some()
    );
}
