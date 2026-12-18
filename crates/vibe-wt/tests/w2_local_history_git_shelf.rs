#![deny(unsafe_code)]
use std::{fs, io::Read, path::Path, process::Command};
use tempfile::TempDir;
use vibe_wt::{RepoContext, git_client::*, local_history::*, shelf::*};

const BASE: &[u8] = b"first\na\nb\nc\nd\ne\nlast\n";
const EDIT: &[u8] = b"edited\na\nb\nc\nd\ne\nlast\n";

fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn repo() -> TempDir {
    let t = tempfile::tempdir().unwrap();
    let r = t.path();
    git(r, &["init", "-b", "main"]);
    git(r, &["config", "user.name", "Test"]);
    git(r, &["config", "user.email", "test@example.org"]);
    git(r, &["config", "core.autocrlf", "false"]);
    git(r, &["config", "commit.gpgsign", "false"]);
    fs::write(r.join("file"), BASE).unwrap();
    git(r, &["add", "file"]);
    git(r, &["commit", "-m", "base"]);
    t
}
fn store(r: &Path) -> LocalHistoryStore {
    LocalHistoryStore::open_git(&r.join(".git"), HistoryPrefs::default()).unwrap()
}
fn entry(r: &Path, label: &str, reason: HistoryReason) -> HistoryEntry {
    let entries = store(r).timeline(WorktreeScope::All).unwrap();
    let e = entries
        .iter()
        .find(|e| e.label.as_deref() == Some(label))
        .unwrap_or_else(|| panic!("missing {label}: {entries:?}"));
    assert_eq!(e.reason, reason);
    e.clone()
}
fn recover(r: &Path, e: HistoryEntry, expected: &[u8]) {
    assert_eq!(e.rel_path, Path::new("file"));
    store(r)
        .restore_revision(
            r,
            &e.worktree_key,
            &e.rel_path,
            format!("id:{}", e.id),
            "recover",
        )
        .unwrap();
    assert_eq!(fs::read(r.join("file")).unwrap(), expected);
}
fn selection() -> (SelectionSet, Vec<String>) {
    let paths = vec!["file".into()];
    let mut selected = SelectionSet::default();
    selected.select_all(&paths);
    (selected, paths)
}
fn rollback(r: &Path) -> SelectiveRollbackReport {
    let (selected, paths) = selection();
    rollback_selected_changes(r, &selected, &paths, &Default::default()).unwrap()
}
#[test]
fn rollback_recovers_uncommitted_bytes() {
    let t = repo();
    let r = t.path();
    let dirty = b"raw\r\nno trailing newline";
    fs::write(r.join("file"), dirty).unwrap();
    let report = rollback(r);
    assert_eq!(fs::read(r.join("file")).unwrap(), BASE);
    let e = entry(r, "rollback", HistoryReason::BeforeRollback);
    assert_eq!(e.op_id, report.op_id);
    recover(r, e, dirty);
}
#[test]
fn selective_unshelve_merges_and_recovers_dirty_destination() {
    let t = repo();
    let r = t.path();
    let (selected, paths) = selection();
    fs::write(r.join("file"), EDIT).unwrap();
    let id = shelve_selected(r, &selected, &paths, &Default::default())
        .unwrap()
        .shelf_id
        .unwrap();
    assert_eq!(fs::read(r.join("file")).unwrap(), BASE);
    entry(r, "shelve selected", HistoryReason::BeforeShelve);
    let dirty = b"first\na\nb\nc\nd\ne\nnew\n";
    fs::write(r.join("file"), dirty).unwrap();
    let result = unshelve_selected(r, &id, &Default::default()).unwrap();
    assert!(matches!(result, ShelfRestoreOutcome::Applied { .. }));
    assert_eq!(
        fs::read(r.join("file")).unwrap(),
        b"edited\na\nb\nc\nd\ne\nnew\n"
    );
    recover(
        r,
        entry(r, "unshelve selected", HistoryReason::BeforeRestore),
        dirty,
    );
}
#[test]
fn full_shelf_captures_clear_and_marks_clean_restore() {
    let t = repo();
    let r = t.path();
    let ctx = RepoContext::discover(r).unwrap();
    let shelves = ShelfStore::new(&ctx.git_common_dir);
    fs::write(r.join("file"), EDIT).unwrap();
    let m = shelves
        .shelve_worktree(&ctx, r, "main", None, true)
        .unwrap()
        .unwrap();
    assert_eq!(fs::read(r.join("file")).unwrap(), BASE);
    shelves
        .unshelve_to_worktree(&ctx, r, &m.shelf_id, false)
        .unwrap();
    assert_eq!(fs::read(r.join("file")).unwrap(), EDIT);
    assert!(entry(r, "unshelve", HistoryReason::BeforeRestore).is_marker_only);
    let e = entry(r, "shelve", HistoryReason::BeforeShelve);
    assert_eq!(
        store(r).read_blob(e.sha256.as_ref().unwrap()).unwrap(),
        EDIT
    );
}
#[test]
fn stash_apply_snapshots_dirty_file_even_when_git_refuses() {
    let t = repo();
    let r = t.path();
    fs::write(r.join("file"), EDIT).unwrap();
    git(r, &["stash", "push", "-m", "fixture"]);
    fs::write(r.join("file"), b"new edits").unwrap();
    assert!(apply_git_stash(r, 0, false, false).is_err());
    let e = entry(r, "stash apply", HistoryReason::BeforeRestore);
    fs::write(r.join("file"), BASE).unwrap();
    recover(r, e, b"new edits");
}
#[test]
fn clean_pull_marks_only_dirty_reset_preserves_raw_bytes() {
    let t = repo();
    let r = t.path();
    let remote = tempfile::tempdir().unwrap();
    git(
        r,
        &["clone", "--bare", ".", remote.path().to_str().unwrap()],
    );
    git(
        r,
        &["remote", "add", "origin", remote.path().to_str().unwrap()],
    );
    let base = git(r, &["rev-parse", "HEAD"]);
    fs::write(r.join("file"), EDIT).unwrap();
    git(r, &["commit", "-am", "upstream"]);
    git(r, &["push", "-u", "origin", "main"]);
    git(r, &["reset", "--hard", &base]);
    let pull = pull_remote(r, &Default::default()).unwrap();
    assert_eq!(fs::read(r.join("file")).unwrap(), EDIT);
    let marker = entry(r, "pull", HistoryReason::Pull);
    assert!(marker.is_marker_only && marker.sha256.is_none());
    assert_eq!(marker.op_id, Some(pull.op_id));
    assert_eq!(store(r).status().unwrap().total_bytes, 0);
    let dirty = b"\xff\0dirty\r\n";
    fs::write(r.join("file"), dirty).unwrap();
    let reset = reset_branch(r, &base, ResetMode::Hard, true, false).unwrap();
    assert_eq!(fs::read(r.join("file")).unwrap(), BASE);
    let e = entry(r, "reset --hard", HistoryReason::BeforeRollback);
    assert_eq!(e.op_id, Some(reset.op_id));
    recover(r, e, dirty);
}
#[test]
fn conflict_resolution_captures_marker_bytes() {
    let t = repo();
    let r = t.path();
    git(r, &["checkout", "-b", "side"]);
    fs::write(r.join("file"), EDIT).unwrap();
    git(r, &["commit", "-am", "side"]);
    git(r, &["checkout", "main"]);
    fs::write(r.join("file"), b"ours\n").unwrap();
    git(r, &["commit", "-am", "main"]);
    assert!(
        !Command::new("git")
            .current_dir(r)
            .args(["merge", "side"])
            .output()
            .unwrap()
            .status
            .success()
    );
    let before = fs::read(r.join("file")).unwrap();
    save_resolved_conflict(
        r,
        "file",
        ConflictResolution::ResolvedBytes(b"merged\n".to_vec()),
    )
    .unwrap();
    assert_eq!(fs::read(r.join("file")).unwrap(), b"merged\n");
    recover(
        r,
        entry(r, "conflict resolve", HistoryReason::BeforeConflictResolve),
        &before,
    );
}
fn scan(path: &Path, canaries: &[String]) -> usize {
    if path.is_dir() {
        return fs::read_dir(path)
            .unwrap()
            .map(|e| scan(&e.unwrap().path(), canaries))
            .sum();
    }
    let check = |bytes: &[u8]| {
        for c in canaries {
            assert!(
                !bytes.windows(c.len()).any(|w| w == c.as_bytes()),
                "{}",
                path.display()
            );
        }
    };
    let raw = fs::read(path).unwrap();
    check(&raw);
    let mut decoded = 0;
    if path.extension().is_some_and(|ext| ext == "dat") {
        const HEADER: usize = 8 + 4 + 64 + 1 + 8;
        let mut frames = &raw[..];
        while !frames.is_empty() {
            let len = u64::from_le_bytes(frames[..8].try_into().unwrap()) as usize;
            let payload = &frames[HEADER..HEADER + len];
            if frames[76] == 1 {
                let mut bytes = vec![];
                flate2::read::ZlibDecoder::new(payload)
                    .read_to_end(&mut bytes)
                    .unwrap();
                check(&bytes);
                decoded += 1;
            } else {
                assert_eq!(frames[76], 0);
            }
            frames = &frames[HEADER + len..];
        }
    }
    decoded
}
#[test]
fn secrets_absent_from_history_and_inflated_frames() {
    let t = repo();
    let r = t.path();
    let ctx = RepoContext::discover(r).unwrap();
    let paths = [
        ".env",
        ".envrc",
        ".docker/config.json",
        "terraform.tfstate",
        "kubeconfig.yaml",
        "id_ed25519",
    ];
    let canaries: Vec<_> = (0..paths.len())
        .map(|i| format!("secret-2b9fe6d2048-{i}-end"))
        .collect();
    let populate = || {
        for (path, secret) in paths.iter().zip(&canaries) {
            let dest = r.join(path);
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            fs::write(dest, secret.repeat(500)).unwrap();
        }
    };
    populate();
    fs::write(r.join("file"), "safe content\n".repeat(500)).unwrap();
    rollback(r);
    fs::write(r.join("file"), EDIT).unwrap();
    ShelfStore::new(&ctx.git_common_dir)
        .shelve_worktree(&ctx, r, "main", None, true)
        .unwrap()
        .unwrap();
    populate();
    fs::write(r.join("file"), b"dirty reset").unwrap();
    reset_branch(
        r,
        &git(r, &["rev-parse", "HEAD"]),
        ResetMode::Hard,
        true,
        false,
    )
    .unwrap();
    assert!(scan(&ctx.git_common_dir.join("vwt/history"), &canaries) > 0);
}
