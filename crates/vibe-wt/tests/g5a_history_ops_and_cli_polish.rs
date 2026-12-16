use std::path::Path;
use vibe_wt::git_client::{
    CommitDiffReport, HistoryOpReport, ResetMode, cherry_pick_commits, diff_commit_vs_worktree,
    diff_two_commits, reset_branch, revert_commits,
};
use vibe_wt::shelf::rename_shelf;

#[test]
fn frozen_g5a2_history_ops_and_hooks_api_witness() {
    let _cp: fn(&Path, &[String], bool) -> vibe_wt::WtResult<HistoryOpReport> = cherry_pick_commits;
    let _rv: fn(&Path, &[String], bool) -> vibe_wt::WtResult<HistoryOpReport> = revert_commits;
    let _rs: fn(&Path, &str, ResetMode, bool, bool) -> vibe_wt::WtResult<HistoryOpReport> =
        reset_branch;
    let _d2: fn(&Path, &str, &str) -> vibe_wt::WtResult<CommitDiffReport> = diff_two_commits;
    let _dw: fn(&Path, &str) -> vibe_wt::WtResult<CommitDiffReport> = diff_commit_vs_worktree;
    let _rn: fn(&Path, &str, &str) -> vibe_wt::WtResult<vibe_wt::shelf::ShelfManifest> =
        rename_shelf;
    assert_ne!(ResetMode::Soft, ResetMode::Hard);
}

use std::{fs, process::Command};
use vibe_wt::{RepoContext, env::WtEnv, git_client::*, ops_journal::*, shelf::*};
fn run(p: &Path, exe: &str, args: &[&str], ok: bool) -> String {
    let out = Command::new(exe)
        .current_dir(p)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn git(p: &Path, args: &[&str]) -> String {
    run(p, "git", args, true)
}
fn cli(p: &Path, args: &[&str]) -> String {
    run(p, env!("CARGO_BIN_EXE_vwt"), args, true)
}
fn head(p: &Path) -> String {
    git(p, &["rev-parse", "HEAD"])
}
fn write(p: &Path, name: &str, s: &str) {
    fs::write(p.join(name), s).unwrap()
}
fn commit(p: &Path, name: &str, s: &str) -> String {
    write(p, name, s);
    git(p, &["add", "-A"]);
    git(p, &["commit", "-m", name]);
    head(p)
}
fn repo() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    git(p, &["init", "-b", "main"]);
    git(p, &["config", "user.name", "Tester"]);
    git(p, &["config", "user.email", "tester@example.org"]);
    commit(p, "a", "base");
    t
}
fn undo(p: &Path) -> vibe_wt::WtResult<vibe_wt::UndoReport> {
    vibe_wt::run_undo(p, &WtEnv::empty(), &Default::default())
}
#[test]
fn sequence_completion_abort_reconcile_and_later_halt() {
    for action in 0..4 {
        let t = repo();
        let p = t.path();
        git(p, &["switch", "-c", "topic"]);
        let first = commit(p, "b", "topic");
        let second = commit(p, "a", "conflict");
        let third = commit(p, "c", "third");
        git(p, &["switch", "main"]);
        commit(p, "a", "local");
        let before = commit(p, "c", "local");
        let mut ids = vec![first, second];
        if action == 0 {
            ids.push(third);
        }
        let h = cherry_pick_commits(p, &ids, false).unwrap();
        assert!(h.halted_conflict);
        let marker = p.join(".git/vwt/pending-history-op.json");
        assert!(marker.exists());
        assert!(undo(p).is_err());
        let r = RepoContext::discover(p).unwrap();
        gc_expired_history(&r, 0, false).unwrap();
        assert_eq!(
            git(p, &["rev-parse", h.backup_ref.as_ref().unwrap()]),
            before
        );
        write(p, "a", "resolved");
        match action {
            0 => {
                let o = continue_in_progress_op_outcome(p).unwrap();
                assert!(!o.completed);
                assert!(marker.exists());
                write(p, "c", "resolved");
                assert!(continue_in_progress_op_outcome(p).unwrap().completed);
            }
            1 => {
                continue_in_progress_op(p).unwrap();
            }
            2 => {
                git(p, &["add", "a"]);
                git(p, &["-c", "core.editor=true", "cherry-pick", "--continue"]);
                let bytes = fs::read(&marker).unwrap();
                assert!(continue_in_progress_op_outcome(p).unwrap().completed);
                fs::write(&marker, bytes).unwrap();
                continue_in_progress_op(p).unwrap();
            }
            _ => {
                abort_in_progress_op(p).unwrap();
            }
        }
        assert!(!marker.exists());
        if action != 3 {
            assert_eq!(list_entries(&r.git_common_dir).unwrap().len(), 1);
            undo(p).unwrap();
        }
        assert_eq!(head(p), before);
        assert!(!p.join("b").exists());
    }
}
#[test]
fn revert_conflict_and_rebase_ownership() {
    let t = repo();
    let p = t.path();
    let a = commit(p, "a", "change");
    commit(p, "a", "later");
    let b = commit(p, "b", "new");
    let h = revert_commits(p, &[b.clone(), a], false).unwrap();
    assert!(h.halted_conflict);
    let r = RepoContext::discover(p).unwrap();
    let path = p.join(".git/vwt/interactive-rebase-session.json");
    let backup =
        backup_refs::create_unified_backup_ref_at_common(&r.git_common_dir, "main", &b).unwrap();
    fs::write(
        &path,
        serde_json::json!({"op_id":"rebase","worktree_path":p,"backup_ref":backup}).to_string(),
    )
    .unwrap();
    for e in [
        continue_in_progress_op(p).unwrap_err(),
        continue_in_progress_op_outcome(p).unwrap_err(),
        abort_in_progress_op(p).unwrap_err(),
        undo(p).unwrap_err(),
    ] {
        assert!(e.to_string().contains("interactive rebase"));
    }
    gc_expired_history(&r, 0, false).unwrap();
    assert_eq!(git(p, &["rev-parse", &backup]), b);
    fs::remove_file(path).unwrap();
    write(p, "a", "resolved");
    continue_in_progress_op(p).unwrap();
    undo(p).unwrap();
    assert_eq!(head(p), b);
}
#[test]
fn preview_diff_pushed_and_soft() {
    let t = repo();
    let p = t.path();
    let a = head(p);
    let b = commit(p, "b", "second");
    let c = commit(p, "c", "third");
    git(p, &["update-ref", "refs/remotes/origin/main", &b]);
    vibe_wt::git::audit::without_preview_writes(|| {
        assert_eq!(diff_two_commits(p, &a, &c)?.files.len(), 2);
        assert!(
            diff_commit_vs_worktree(p, &a)?.files[0]
                .patch
                .contains("second")
        );
        cherry_pick_commits(p, std::slice::from_ref(&b), true)?;
        revert_commits(p, std::slice::from_ref(&c), true)?;
        assert!(
            !reset_branch(p, &a, ResetMode::Hard, false, true)?
                .pushed_refs
                .is_empty()
        );
        Ok(())
    })
    .unwrap();
    assert!(!p.join(".git/vwt").exists());
    assert!(reset_branch(p, &a, ResetMode::Hard, false, false).is_err());
    reset_branch(p, &a, ResetMode::Hard, true, false).unwrap();
    undo(p).unwrap();
    assert_eq!(head(p), c);
    reset_branch(p, &b, ResetMode::Soft, false, false).unwrap();
    assert_eq!(git(p, &["show", ":c"]), "third");
    undo(p).unwrap();
    assert_eq!(head(p), c);
}
#[test]
fn mixed_restores_index_and_rejects_staged_drift() {
    let t = repo();
    let p = t.path();
    let a = head(p);
    let b = commit(p, "b", "second");
    write(p, "a", "staged");
    git(p, &["add", "a"]);
    write(p, "a", "unstaged");
    let tree = git(p, &["write-tree"]);
    reset_branch(p, &a, ResetMode::Mixed, false, false).unwrap();
    git(p, &["add", "a"]);
    assert!(undo(p).is_err());
    assert_eq!(head(p), a);
    git(p, &["restore", "--staged", "a"]);
    undo(p).unwrap();
    assert_eq!(head(p), b);
    assert_eq!(git(p, &["write-tree"]), tree);
    assert_eq!(fs::read(p.join("a")).unwrap(), b"unstaged");
}
#[test]
fn hard_restores_layers_and_refuses_drift() {
    let t = repo();
    let p = t.path();
    let a = head(p);
    let b = commit(p, "b", "second");
    vibe_wt::run_branch_create(p, &WtEnv::empty(), "child", None, None, false).unwrap();
    write(p, "a", "staged");
    git(p, &["add", "a"]);
    write(p, "a", "working");
    write(p, "u", "retained");
    let h = reset_branch(p, &a, ResetMode::Hard, false, false).unwrap();
    let id = h.shelf_id.unwrap();
    let c = p.join(".git");
    let store = ShelfStore::new(&c);
    assert_eq!(
        vibe_wt::family::FamilyStore::new(&c)
            .read()
            .unwrap()
            .branches["refs/heads/child"]
            .fork_confidence,
        vibe_wt::family::ForkConfidence::Rewritten
    );
    write(p, ".git/info/exclude", "b\n");
    for (file, original) in [("a", Some("base")), ("u", Some("retained")), ("b", None)] {
        write(p, file, "drift");
        assert!(undo(p).is_err());
        assert_eq!(head(p), a);
        store.read_manifest(&id).unwrap();
        if let Some(s) = original {
            write(p, file, s)
        } else {
            fs::remove_file(p.join(file)).unwrap();
        }
    }
    undo(p).unwrap();
    assert_eq!(head(p), b);
    assert_eq!(git(p, &["show", ":a"]), "staged");
    assert_eq!(fs::read(p.join("a")).unwrap(), b"working");
    assert_eq!(fs::read(p.join("u")).unwrap(), b"retained");
    assert!(!store.shelves_dir().join(id).exists());
}
#[test]
fn restored_retry_after_family_or_stamp_failure() {
    for already_published in [false, true] {
        let t = repo();
        let p = t.path();
        let a = head(p);
        let b = commit(p, "b", "second");
        vibe_wt::run_branch_create(p, &WtEnv::empty(), "child", None, None, false).unwrap();
        write(p, "a", "dirty");
        let h = reset_branch(p, &a, ResetMode::Hard, false, false).unwrap();
        let id = h.shelf_id.unwrap();
        let c = p.join(".git");
        let r = RepoContext::discover(p).unwrap();
        git(p, &["reset", "--hard", &b]);
        let store = ShelfStore::new(&c);
        store.unshelve_to_worktree(&r, p, &id, false).unwrap();
        let marker = c.join("vwt/pending-reset-undo.json");
        fs::write(&marker,serde_json::json!({"op_id":h.op_id,"branch":h.branch,"before_oid":b,"after_oid":a,"worktree_path":p,"shelf_id":id,"mode":"hard","stage":"Restored"}).to_string()).unwrap();
        if already_published {
            mark_entry_undone(&c, &h.op_id, 1).unwrap();
        }
        write(p, "a", "edited after restore");
        gc_expired_history(&r, 0, false).unwrap();
        undo(p).unwrap();
        assert!(!marker.exists());
        let family = vibe_wt::family::FamilyStore::new(&c).read().unwrap();
        assert_eq!(
            family.places["wt0"]
                .head_cursor
                .as_ref()
                .unwrap()
                .head_oid
                .as_ref(),
            Some(&b)
        );
        assert!(!store.shelves_dir().join(id).exists());
        assert_eq!(head(p), b);
        assert_eq!(fs::read(p.join("a")).unwrap(), b"edited after restore");
        assert!(
            list_entries(&c)
                .unwrap()
                .iter()
                .any(|e| e.op_id == h.op_id && e.undone_at_ms.is_some())
        );
    }
}
#[test]
fn binary_sizes_and_deletions() {
    for deleted in ["ours", "theirs", "neither"] {
        let t = repo();
        let p = t.path();
        commit(p, "file", "\0base");
        git(p, &["switch", "-c", "topic"]);
        for (side, s) in [("theirs", "\0new"), ("ours", "\0mine")] {
            if side == "ours" {
                git(p, &["switch", "main"]);
            }
            if deleted == side {
                git(p, &["rm", "file"]);
                git(p, &["commit", "-m", "delete"]);
            } else {
                commit(p, "file", s);
            }
        }
        run(p, "git", &["merge", "topic"], false);
        let f = inspect_three_way_conflict(&RepoContext::discover(p).unwrap(), p, "file").unwrap();
        assert_eq!(f.base_size, Some(5));
        assert_eq!(f.ours_size, (deleted != "ours").then_some(5));
        assert_eq!(f.theirs_size, (deleted != "theirs").then_some(4));
        assert_eq!(
            f.kind,
            match deleted {
                "ours" => ConflictFileKind::ModifyDelete {
                    kept_side: ConflictSide::Theirs
                },
                "theirs" => ConflictFileKind::ModifyDelete {
                    kept_side: ConflictSide::Ours
                },
                _ => ConflictFileKind::Binary,
            }
        );
    }
}
#[test]
fn stash_label_shelf_and_log() {
    let t = repo();
    let p = t.path();
    write(p, "a", "stashed");
    let oid = git(p, &["stash", "create"]);
    git(p, &["stash", "store", "-m", "custom label", &oid]);
    git(p, &["restore", "a"]);
    assert_ne!(git(p, &["show", "-s", "--format=%s", &oid]), "custom label");
    drop_git_stash_with_backup(p, 0, false).unwrap();
    undo(p).unwrap();
    assert_eq!(
        git(p, &["log", "-g", "-1", "--format=%gs", "refs/stash"]),
        "custom label"
    );
    let log = cli(p, &["log"]);
    assert!(!log.contains("HEAD"));
    assert!(log.contains("(main wt"), "{log}");
    write(p, "a", "changed");
    write(p, "b", "new");
    let r = RepoContext::discover(p).unwrap();
    let store = ShelfStore::new(&r.git_common_dir);
    let id = store
        .shelve_worktree(&r, p, "main", None, true)
        .unwrap()
        .unwrap()
        .shelf_id;
    assert!(rename_shelf(p, "1", "  ").is_err());
    assert_eq!(
        rename_shelf(p, "1", "  draft ").unwrap().title.as_deref(),
        Some("draft")
    );
    let partial = cli(p, &["shelf", "unshelve", &id, "--paths", "a"]);
    assert!(
        partial.contains("Unshelved 1 file — draft")
            && partial.contains("remaining paths")
            && !partial.lines().any(|s| s.trim() == "b"),
        "{partial}"
    );
    let keep = cli(p, &["shelf", "unshelve", &id, "--keep"]);
    assert!(keep.contains("Shelf kept (--keep)"));
    fs::remove_file(p.join("b")).unwrap();
    let dry = cli(p, &["shelf", "unshelve", &id, "--dry-run"]);
    assert!(dry.contains("Would unshelve 1 file — draft") && !dry.contains("Shelf removed"));
    assert!(cli(p, &["shelf", "unshelve", &id]).contains("Shelf removed"));
}

#[test]
fn partial_non_conflict_failure_rolls_back() {
    let t = repo();
    let p = t.path();
    let before = head(p);
    git(p, &["switch", "-c", "topic"]);
    let ok = commit(p, "added", "new");
    git(p, &["commit", "--allow-empty", "-m", "empty"]);
    let empty = head(p);
    git(p, &["switch", "main"]);
    assert!(cherry_pick_commits(p, &[ok, empty], false).is_err());
    assert_eq!(head(p), before);
    assert!(!p.join("added").exists());
    assert!(!p.join(".git/vwt/pending-history-op.json").exists());
    assert!(!p.join(".git/sequencer").exists());
}
#[test]
fn hard_reset_obstructions_and_corrupt_shelf_fail_before_move() {
    let t = repo();
    let p = t.path();
    let before = head(p);
    let target = commit(p, "hidden", "tracked");
    git(p, &["reset", "--hard", &before]);
    write(p, "hidden", "valuable");
    for ignore in ["", "hidden\n"] {
        write(p, ".git/info/exclude", ignore);
        assert!(reset_branch(p, &target, ResetMode::Hard, false, false).is_err());
        assert_eq!(head(p), before);
        assert_eq!(fs::read(p.join("hidden")).unwrap(), b"valuable");
    }
    fs::remove_file(p.join("hidden")).unwrap();
    write(p, "a", "dirty");
    let h = reset_branch(p, &target, ResetMode::Hard, false, false).unwrap();
    let dir = p.join(".git/vwt/shelves").join(h.shelf_id.unwrap());
    let blob = fs::read_dir(dir.join("blobs"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::remove_file(blob).unwrap();
    assert!(undo(p).is_err());
    assert_eq!(head(p), target);
    assert!(dir.exists());
}
#[test]
fn reset_resume_started_before_and_after_cas() {
    for cas in [false, true] {
        let t = repo();
        let p = t.path();
        let a = head(p);
        let b = commit(p, "b", "second");
        write(p, "a", "dirty");
        let h = reset_branch(p, &a, ResetMode::Hard, false, false).unwrap();
        let marker = p.join(".git/vwt/pending-reset-undo.json");
        fs::write(&marker,serde_json::json!({"op_id":h.op_id,"branch":h.branch,"before_oid":b,"after_oid":a,"worktree_path":p,"shelf_id":h.shelf_id,"mode":"hard","stage":"Started"}).to_string()).unwrap();
        if cas {
            git(p, &["update-ref", "HEAD", &b, &a]);
        }
        undo(p).unwrap();
        assert_eq!(head(p), b);
        assert!(!marker.exists());
        assert_eq!(fs::read(p.join("a")).unwrap(), b"dirty");
    }
}
