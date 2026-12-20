#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use vibe_wt::git_client::{
    ChangeTree, CheckState, ConflictSet, DiffView, RepoSnapshot, RevisionSource, SelectionSet,
};

#[test]
fn p4a_git_client_core_types_exist() {
    let _src = RevisionSource::Worktree;
    let _sel = SelectionSet::default();
    assert_eq!(_sel.state_for("notes/a.txt", false), CheckState::Unchecked);
    let _ = (
        std::any::type_name::<RepoSnapshot>(),
        std::any::type_name::<ChangeTree>(),
        std::any::type_name::<DiffView>(),
        std::any::type_name::<ConflictSet>(),
    );
}

use std::{fs, path::Path, process::Command};
use vibe_wt::{RepoContext, git_client::*};

fn git(root: &Path, args: &[&str]) -> Vec<u8> {
    let output = Command::new("git")
        .args(["--no-optional-locks", "--literal-pathspecs"])
        .args(args)
        .current_dir(root)
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}
fn text(root: &Path, args: &[&str]) -> String {
    String::from_utf8(git(root, args)).unwrap().trim().into()
}
fn put(root: &Path, path: &str, bytes: impl AsRef<[u8]>) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}
fn repo() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    git(tmp.path(), &["init", "-qb", "main"]);
    git(tmp.path(), &["config", "user.name", "Test"]);
    git(tmp.path(), &["config", "user.email", "test@example.test"]);
    tmp
}
fn commit(root: &Path) {
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "base"]);
}
fn select(paths: &[&str]) -> (SelectionSet, Vec<String>) {
    let paths: Vec<String> = paths.iter().map(|p| (*p).into()).collect();
    let mut selection = SelectionSet::default();
    selection.select_all(&paths);
    (selection, paths)
}

#[test]
fn p4a_change_tree_classifies_staged_unstaged_untracked_ignored_caches_and_symlinks() {
    let tmp = repo();
    let root = tmp.path();
    put(root, "staged", "old");
    put(root, "modified", "old");
    put(root, "rename-from", "rename");
    put(
        root,
        ".gitignore",
        ".env.local\nnode_modules/\ntarget/\ntagged/\nown/\n",
    );
    commit(root);
    put(root, "staged", "staged");
    git(root, &["add", "staged"]);
    put(root, "modified", "modified");
    put(root, "fresh", "same");
    put(root, "changed", "new");
    git(root, &["mv", "rename-from", "rename-to"]);
    put(root, ".env.local", "SECRET=local");
    put(root, "node_modules/a", "cache");
    put(root, "target/a", "build");
    put(
        root,
        "tagged/CACHEDIR.TAG",
        vibe_wt::ops_trash::CACHEDIR_TAG_SIGNATURE,
    );
    put(root, "tagged/a", "cached");
    put(root, "own/same", "same");
    put(root, "own/new", "new");
    put(root, "own/node_modules/cache", "cache");
    let external = tempfile::tempdir().unwrap();
    put(external.path(), "never-traverse", "outside");
    #[cfg(unix)]
    std::os::unix::fs::symlink(external.path(), root.join("external-link")).unwrap();
    let repo = RepoContext::discover(root).unwrap();
    let tree = ChangeTree::inspect(&repo, root).unwrap();
    let entry = |path| tree.entries.iter().find(|e| e.rel_path == path).unwrap();
    assert!(entry("staged").staged);
    assert!(entry("modified").unstaged);
    assert_eq!(entry("rename-to").kind, ChangeKind::Renamed);
    assert_eq!(entry("fresh").kind, ChangeKind::Untracked);
    assert_eq!(entry(".env.local").kind, ChangeKind::IgnoredOwn);
    assert!(!entry(".env.local").is_cache);
    for path in ["node_modules", "target", "tagged"] {
        let e = entry(path);
        assert_eq!(e.kind, ChangeKind::IgnoredCache);
        assert!(e.is_cache && e.is_dir);
        assert!(e.collapsed_file_count.unwrap() > 0);
    }
    #[cfg(unix)]
    assert!(entry("external-link").is_symlink && !entry("external-link").is_dir);
    assert!(
        !tree
            .entries
            .iter()
            .any(|e| e.rel_path.contains("never-traverse"))
    );
    let target = tempfile::tempdir().unwrap();
    put(target.path(), "fresh", "same");
    put(target.path(), "changed", "old");
    put(target.path(), "own/same", "same");
    let diff = diff_outside_git_against_target(&repo, root, Some(target.path())).unwrap();
    assert!(
        diff.iter()
            .any(|e| e.rel_path == "own/node_modules" && e.is_cache)
    );
    assert!(!diff.iter().any(|e| e.rel_path == "own/node_modules/cache"));
    assert!(!diff.iter().any(|e| matches!(
        e.rel_path.as_str(),
        "fresh" | "staged" | "modified" | "own/same"
    )));
    assert_eq!(
        diff.iter().find(|e| e.rel_path == "changed").unwrap().kind,
        OutsideGitDiffKind::Changed
    );
    assert_eq!(
        diff.iter().find(|e| e.rel_path == "own/new").unwrap().kind,
        OutsideGitDiffKind::New
    );
    assert!(
        diff_outside_git_against_target(&repo, root, None)
            .unwrap()
            .iter()
            .all(|e| e.kind == OutsideGitDiffKind::New)
    );
}

#[test]
fn p4a_selection_set_intellij_subtree_tristate_and_reserved_hunks() {
    let mut s = SelectionSet::default();
    let leaves = vec!["dir/a".into(), "dir/b".into()];
    assert_eq!(s.state_for("dir", true), CheckState::Unchecked);
    s.toggle_path("/dir/", true, &leaves);
    assert_eq!(s.state_for("dir", true), CheckState::Checked);
    s.toggle_path("dir/a", false, &leaves);
    assert_eq!(s.state_for("dir", true), CheckState::Partial);
    assert_eq!(s.state_for("dir/b", false), CheckState::Checked);
    assert_eq!(s.resolve_selected_paths(&leaves), ["dir/b"]);
    s.toggle_path("dir/b", false, &leaves);
    assert_eq!(s.state_for("dir", true), CheckState::Unchecked);
    assert_eq!(
        s.state_for_with_leaves("dir", true, &leaves),
        CheckState::Unchecked
    );
    s.toggle_path("dir", true, &leaves);
    assert_eq!(s.resolve_selected_paths(&leaves), ["dir/a", "dir/b"]);
    s.toggle_path("dir", true, &leaves);
    assert!(s.resolve_selected_paths(&leaves).is_empty());
    s.toggle_path("dir/a", false, &leaves);
    assert_eq!(s.state_for("dir", true), CheckState::Partial);
    let h = HunkSelection {
        hunk_index: 2,
        lines: Some(vec![LineRange { start: 1, end: 3 }]),
    };
    s.select_hunk("dir/a", h.clone());
    assert_eq!(s.hunk_selections()["dir/a"], [h]);
    s.clear_hunks("dir/a");
    assert!(s.hunk_selections().is_empty());
    s.toggle_path("../escape", false, &leaves);
    assert!(!s.is_selected("../escape"));
    s.clear_all();
    assert!(s.resolve_selected_paths(&leaves).is_empty());
}

#[test]
fn p4a_selective_commit_commits_only_selected_preserving_unselected_staged_and_unstaged() {
    let tmp = repo();
    let root = tmp.path();
    put(root, "A", "old");
    put(root, "B", "old");
    commit(root);
    put(root, "A", "staged");
    git(root, &["add", "A"]);
    put(root, "B", "working");
    put(root, "C", "new");
    let (sel, paths) = select(&["C"]);
    let result =
        commit_selected_changes_ext(root, &sel, &paths, &SelectiveCommitOptions::new("only C"))
            .unwrap();
    assert_eq!(result.committed_paths, ["C"]);
    assert_eq!(
        text(
            root,
            &["diff-tree", "--no-commit-id", "--name-only", "-r", "HEAD"]
        ),
        "C"
    );
    assert_eq!(git(root, &["show", "HEAD:A"]), b"old");
    assert_eq!(git(root, &["show", ":A"]), b"staged");
    assert_eq!(git(root, &["show", ":B"]), b"old");
    assert_eq!(fs::read(root.join("B")).unwrap(), b"working");
    assert_eq!(text(root, &["diff", "--cached", "--name-only"]), "A");
    assert_eq!(text(root, &["diff", "--name-only"]), "B");
}

#[test]
fn p4a_selective_commit_literal_pathspecs_excluded_child_and_atomic_recovery() {
    let tmp = repo();
    let root = tmp.path();
    for p in [
        "ab.txt",
        "a1.txt",
        "a*.txt",
        "[a].txt",
        ":(top)m.txt",
        "dir/keep.txt",
        "dir/skip.txt",
        "delete",
    ] {
        put(root, p, "base");
    }
    commit(root);
    put(root, "ab.txt", "staged");
    git(root, &["add", "ab.txt"]);
    put(root, "a1.txt", "working");
    for p in [
        "a*.txt",
        "[a].txt",
        ":(top)m.txt",
        "dir/keep.txt",
        "dir/skip.txt",
    ] {
        put(root, p, "selected");
    }
    let (mut sel, mut paths) = select(&["a*.txt", "[a].txt", ":(top)m.txt"]);
    paths.extend(["dir/keep.txt".into(), "dir/skip.txt".into()]);
    sel.toggle_path("dir", true, &paths);
    sel.toggle_path("dir/skip.txt", false, &paths);
    let report = commit_selected_changes_ext(
        root,
        &sel,
        &paths,
        &SelectiveCommitOptions::new("literal leaves"),
    )
    .unwrap();
    assert_eq!(
        report.committed_paths,
        [":(top)m.txt", "[a].txt", "a*.txt", "dir/keep.txt"]
    );
    for p in ["ab.txt", "a1.txt", "dir/skip.txt"] {
        assert_eq!(git(root, &["show", &format!("HEAD:{p}")]), b"base");
    }
    assert_eq!(git(root, &["show", ":ab.txt"]), b"staged");
    for fail in [
        CommitExtFailpoint::AfterHeadBeforeFamily,
        CommitExtFailpoint::AfterJournalBeforeIndexRename,
    ] {
        put(root, "a*.txt", "A");
        git(root, &["add", "a*.txt"]);
        put(root, "a*.txt", "A");
        if root.join("delete").exists() {
            fs::remove_file(root.join("delete")).unwrap();
        }
        let (sel, paths) = select(&["a*.txt", "delete"]);
        let before = fs::read(root.join(".git/index")).unwrap();
        let head = git(root, &["rev-parse", "HEAD"]);
        assert!(
            commit_selected_changes_ext_with_failpoint(
                root,
                &sel,
                &paths,
                &SelectiveCommitOptions::new("fails"),
                fail
            )
            .is_err()
        );
        assert_eq!(git(root, &["rev-parse", "HEAD"]), head);
        assert_eq!(fs::read(root.join(".git/index")).unwrap(), before);
        assert_eq!(git(root, &["show", ":a*.txt"]), b"A");
        assert_eq!(git(root, &["show", ":delete"]), b"base");
        assert!(!root.join(".git/index.lock").exists());
    }
    put(root, "a*.txt", "B");
    git(root, &["add", "--", "a*.txt"]);
    let (sel, paths) = select(&["a*.txt", "delete"]);
    commit_selected_changes_ext(
        root,
        &sel,
        &paths,
        &SelectiveCommitOptions::new("publish deletion"),
    )
    .unwrap();
    assert_eq!(git(root, &["show", "HEAD:a*.txt"]), b"B");
    assert!(git(root, &["ls-files", "--", "delete"]).is_empty());
    let linked = tmp
        .path()
        .parent()
        .unwrap()
        .join(format!("p4a-linked-{}", std::process::id()));
    git(
        root,
        &["worktree", "add", "-qb", "linked", linked.to_str().unwrap()],
    );
    put(&linked, "new", "new");
    let admin = std::path::PathBuf::from(text(&linked, &["rev-parse", "--absolute-git-dir"]));
    let before = fs::read(admin.join("index")).unwrap();
    let head = git(&linked, &["rev-parse", "HEAD"]);
    fs::write(admin.join("index.lock"), b"other owner").unwrap();
    let (sel, paths) = select(&["new"]);
    assert!(
        commit_selected_changes_ext(
            &linked,
            &sel,
            &paths,
            &SelectiveCommitOptions::new("locked")
        )
        .unwrap_err()
        .to_string()
        .contains("index.lock")
    );
    assert_eq!(fs::read(admin.join("index")).unwrap(), before);
    assert_eq!(git(&linked, &["rev-parse", "HEAD"]), head);
    assert_eq!(fs::read(admin.join("index.lock")).unwrap(), b"other owner");
    fs::remove_file(admin.join("index.lock")).unwrap();
    commit_selected_changes_ext(
        &linked,
        &sel,
        &paths,
        &SelectiveCommitOptions::new("linked success"),
    )
    .unwrap();
    assert_eq!(git(&linked, &["show", "HEAD:new"]), b"new");
    git(
        root,
        &["worktree", "remove", "--force", linked.to_str().unwrap()],
    );
}

#[test]
fn p4a_diff_view_masks_env_secrets_by_default_and_reveals_explicitly() {
    let tmp = repo();
    let root = tmp.path();
    put(root, ".env.local", "TOP_SECRET=hidden\n");
    put(root, "binary", b"binary\0payload");
    commit(root);
    let repo = RepoContext::discover(root).unwrap();
    for source in [
        RevisionSource::Worktree,
        RevisionSource::Index,
        RevisionSource::Head,
        RevisionSource::Shelf("invalid/no-shelf".into()),
    ] {
        let view = build_diff_view(&repo, root, ".env.local", source, false).unwrap();
        assert!(view.is_secret_masked);
        assert_eq!(view.hunks[0].lines[0].kind, DiffLineKind::Masked);
        assert!(!format!("{view:?}").contains("TOP_SECRET"));
    }
    for source in [
        RevisionSource::Worktree,
        RevisionSource::Index,
        RevisionSource::Head,
    ] {
        let view = build_diff_view(&repo, root, ".env.local", source.clone(), true).unwrap();
        assert!(!view.is_secret_masked);
        assert!(format!("{view:?}").contains("TOP_SECRET"));
        assert!(
            build_diff_view(&repo, root, "binary", source, false)
                .unwrap()
                .is_binary
        );
    }
    put(root, "long", "line\n".repeat(MAX_DIFF_LINES + 1));
    assert!(
        build_diff_view(&repo, root, "long", RevisionSource::Worktree, false)
            .unwrap()
            .truncated
    );
    put(root, "large", "x".repeat(MAX_DIFF_BYTES + 1));
    assert!(
        build_diff_view(&repo, root, "large", RevisionSource::Worktree, false)
            .unwrap()
            .truncated
    );
    assert!(build_diff_view(&repo, root, "../escape", RevisionSource::Head, true).is_err());
}

fn merge_conflict(root: &Path) {
    put(root, "conflict", "base\n");
    commit(root);
    git(root, &["checkout", "-qb", "other"]);
    put(root, "conflict", "other\n");
    commit(root);
    git(root, &["checkout", "-q", "main"]);
    put(root, "conflict", "main\n");
    commit(root);
    assert!(
        !Command::new("git")
            .args(["merge", "other"])
            .current_dir(root)
            .output()
            .unwrap()
            .status
            .success()
    );
}
#[test]
fn p4a_conflict_set_detects_markers_blocks_continue_until_cleared_and_supports_abort() {
    let tmp = repo();
    let root = tmp.path();
    merge_conflict(root);
    let repo = RepoContext::discover(root).unwrap();
    let conflicts = ConflictSet::inspect(&repo, root).unwrap();
    assert_eq!(conflicts.in_progress, Some(ConflictOpKind::Merge));
    assert!(conflicts.entries[0].has_markers);
    assert_eq!(conflicts.entries[0].marker_lines, [1, 3, 5]);
    assert!(continue_in_progress_op(root).is_err());
    put(root, "conflict", "resolved\n");
    assert!(check_markers_cleared(root, "conflict").unwrap().is_empty());
    assert_eq!(
        continue_in_progress_op(root).unwrap(),
        ConflictOpKind::Merge
    );
    assert!(
        ConflictSet::inspect(&repo, root)
            .unwrap()
            .in_progress
            .is_none()
    );
    git(root, &["reset", "--hard", "HEAD~1"]);
    assert!(
        !Command::new("git")
            .args(["merge", "other"])
            .current_dir(root)
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(abort_in_progress_op(root).unwrap(), ConflictOpKind::Merge);
    assert_eq!(fs::read(root.join("conflict")).unwrap(), b"main\n");
    put(root, ".git/BISECT_LOG", "bisect");
    let conflicts = ConflictSet::inspect(&repo, root).unwrap();
    assert!(conflicts.in_progress.is_none());
    assert_eq!(conflicts.other_in_progress_op.as_deref(), Some("bisect"));
    assert!(continue_in_progress_op(root).is_err());
    assert!(abort_in_progress_op(root).is_err());
}

#[test]
fn p4a_snapshot_is_read_only_and_unborn_commit_recovers() {
    let tmp = repo();
    let root = tmp.path();
    put(root, "new", "new");
    let snapshot = inspect_repo_snapshot(root).unwrap();
    assert!(snapshot.head_oid.is_none());
    assert_eq!(snapshot.branch.as_deref(), Some("main"));
    assert!(!root.join(".git/vwt").exists());
    assert!(!root.join(".git/index").exists());
    let (sel, paths) = select(&["new"]);
    for fail in [
        CommitExtFailpoint::AfterHeadBeforeFamily,
        CommitExtFailpoint::AfterJournalBeforeIndexRename,
    ] {
        assert!(
            commit_selected_changes_ext_with_failpoint(
                root,
                &sel,
                &paths,
                &SelectiveCommitOptions::new("unborn"),
                fail
            )
            .is_err()
        );
        assert!(!root.join(".git/index").exists());
        assert!(!root.join(".git/index.lock").exists());
        assert!(inspect_repo_snapshot(root).unwrap().head_oid.is_none());
    }
    commit_selected_changes_ext(root, &sel, &paths, &SelectiveCommitOptions::new("first")).unwrap();
    let before = fs::read(root.join(".git/index")).unwrap();
    assert!(inspect_repo_snapshot(root).unwrap().head_oid.is_some());
    assert_eq!(fs::read(root.join(".git/index")).unwrap(), before);
}
