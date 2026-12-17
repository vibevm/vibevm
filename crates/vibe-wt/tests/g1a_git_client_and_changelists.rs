specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use vibe_wt::git_client::{
    ChangelistStore, DEFAULT_CHANGELIST_ID, DiffEol, RemoteAheadBehind,
    build_head_to_worktree_diff_view, inspect_remote_ahead_behind,
};

#[test]
fn g1a_frozen_git_client_and_changelist_exports_exist() {
    assert_eq!(DEFAULT_CHANGELIST_ID, "default");
    let _ = (
        std::any::type_name::<ChangelistStore>(),
        std::any::type_name::<DiffEol>(),
        std::any::type_name::<RemoteAheadBehind>(),
        build_head_to_worktree_diff_view as fn(&_, &_, &_, bool) -> _,
        inspect_remote_ahead_behind as fn(&_, &_, Option<&str>) -> _,
    );
}

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::{family::*, git_client::*, ops_journal::branch_payload::*, *};

fn git(p: &Path, a: &[&str]) -> String {
    let o = Command::new("git")
        .current_dir(p)
        .args(a)
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .output()
        .unwrap();
    assert!(o.status.success(), "{a:?}: {o:?}");
    String::from_utf8(o.stdout).unwrap().trim().into()
}
fn put(p: &Path, n: &str, b: impl AsRef<[u8]>) {
    fs::write(p.join(n), b).unwrap();
}
fn commit(p: &Path) {
    git(p, &["add", "-A"]);
    git(p, &["commit", "-qm", "fixture"]);
}
fn fixture() -> (tempfile::TempDir, PathBuf, WtEnv, RepoContext) {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("repo");
    fs::create_dir(&p).unwrap();
    git(&p, &["init", "-qb", "main"]);
    git(&p, &["config", "user.name", "Tester"]);
    git(&p, &["config", "user.email", "test@example.invalid"]);
    git(&p, &["config", "core.autocrlf", "false"]);
    put(&p, "base", "base\n");
    commit(&p);
    let r = RepoContext::discover(&p).unwrap();
    let mut e = WtEnv::empty();
    e.offline = true;
    (t, p, e, r)
}
fn opts(target: &str) -> InPlaceSwitchOptions {
    InPlaceSwitchOptions {
        target: target.into(),
        in_place: None,
        create: false,
        base: None,
        execute: vec![],
        no_cd: true,
        yes: true,
        is_tty: false,
    }
}
fn layout(s: &ChangelistStore, name: &str, paths: &[&str]) -> ShelfChangelistSnapshot {
    let l = s.create("wt0", name).unwrap();
    s.set_active("wt0", &l.id).unwrap();
    s.reconcile_place(
        "wt0",
        &paths.iter().map(|p| p.to_string()).collect::<Vec<_>>(),
    )
    .unwrap();
    s.snapshot_place("wt0").unwrap().unwrap()
}
fn bytes(p: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for e in fs::read_dir(p).unwrap() {
        let p = e.unwrap().path();
        let m = fs::symlink_metadata(&p).unwrap();
        if m.is_symlink() {
            out.insert(
                p.clone(),
                fs::read_link(&p)
                    .unwrap()
                    .as_os_str()
                    .as_encoded_bytes()
                    .to_vec(),
            );
        } else if m.is_dir() {
            out.extend(bytes(&p));
        } else {
            out.insert(p.clone(), fs::read(&p).unwrap());
        }
    }
    out
}
fn marker(r: &RepoContext, p: &Path, target: &str) -> PendingInPlaceMarker {
    let d = FamilyStore::new(&r.git_common_dir).read().unwrap();
    let place = &d.places["wt0"];
    let old = place.attachment.attached_branch().unwrap();
    let from = d.branches.get(&local_branch_ref(old)).cloned();
    let to = d.branches.get(&local_branch_ref(target)).cloned();
    let id = vibe_wt::ops_journal::next_op_id();
    PendingInPlaceMarker {
        idempotency_key: format!("in-place:{id}"),
        planned_source_shelf_id: format!("shelf-{id}-src"),
        op_id: id,
        kind: PendingInPlaceKind::Forward,
        phase: PendingInPlacePhase::ShelvingSource,
        place_id: "wt0".into(),
        worktree_path: p.into(),
        from_dest: PendingCheckoutTarget::Branch {
            name: old.into(),
            target_oid: git(p, &["rev-parse", "HEAD"]),
            create: false,
            created_parent_ref: None,
        },
        to_dest: PendingCheckoutTarget::Branch {
            name: target.into(),
            target_oid: git(p, &["rev-parse", target]),
            create: false,
            created_parent_ref: None,
        },
        rollback_place_attachment: place.attachment.clone(),
        rollback_place_head_cursor: place.head_cursor.clone(),
        rollback_from_branch_record: from.clone(),
        rollback_to_branch_record: to.clone(),
        historical_before_old_record: from,
        historical_before_new_record: to.clone(),
        source_shelf_outcome: SourceShelfOutcome::Pending,
        target_shelf_to_restore: to.and_then(|b| b.shelf_id),
        target_shelf_applied: false,
        delete_created_branch_on_undo: None,
        backup_ref: None,
        rollback_reason: None,
    }
}

#[test]
fn g1a_change_tree_preserves_rename_old_path_mode_submodule_and_mm() {
    let (_t, p, _e, r) = fixture();
    for name in ["from.txt", "exec", "mixed", "staged", "unstaged"] {
        put(&p, name, "original\n");
    }
    commit(&p);
    let (_sub, sub, _, _) = fixture();
    git(
        &p,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            sub.to_str().unwrap(),
            "module",
        ],
    );
    commit(&p);
    put(&p.join("module"), "base", "changed\n");
    git(&p, &["mv", "from.txt", "to.txt"]);
    put(&p, "to.txt", "original\nextra\n");
    for name in ["mixed", "staged"] {
        put(&p, name, "staged\n");
        git(&p, &["add", name]);
    }
    for name in ["mixed", "unstaged"] {
        put(&p, name, "working\n");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(p.join("exec"), fs::Permissions::from_mode(0o755)).unwrap();
    }
    let before = bytes(&r.git_common_dir);
    let tree = ChangeTree::inspect(&r, &p).unwrap();
    assert_eq!(before, bytes(&r.git_common_dir));
    let row = |name| tree.entries.iter().find(|e| e.rel_path == name).unwrap();
    assert_eq!(row("to.txt").old_path.as_deref(), Some("from.txt"));
    #[cfg(unix)]
    {
        assert_eq!(row("exec").old_mode, Some(0o100644));
        assert_eq!(row("exec").new_mode, Some(0o100755));
    }
    assert!(row("module").is_submodule);
    assert!(!row("module").is_cache);
    assert_eq!(row("module").old_mode, Some(0o160000));
    assert!(row("mixed").staged_outside_vwt);
    assert!(!row("staged").staged_outside_vwt);
    assert!(!row("unstaged").staged_outside_vwt);
    assert!(build_head_to_worktree_diff_view(&r, &p, "module", false).is_ok());
}

#[test]
fn g1a_head_to_worktree_diff_shows_staged_crlf_untracked_and_unchanged() {
    let (_t, p, _e, r) = fixture();
    for (name, content) in [
        ("staged", "old\n"),
        ("crlf", "old\r\n"),
        ("tail", "old"),
        ("deleted", "gone\n"),
        ("exec", "mode\n"),
    ] {
        put(&p, name, content);
    }
    commit(&p);
    put(&p, "staged", "new\n");
    git(&p, &["add", "staged"]);
    put(&p, "crlf", "new\r\n");
    put(&p, "tail", "new");
    put(&p, "empty", "");
    put(&p, "fresh", "a\r\nb");
    put(&p, ".env.local", "TOKEN=secret\n");
    fs::remove_file(p.join("deleted")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(p.join("exec"), fs::Permissions::from_mode(0o755)).unwrap();
    }
    let view = |n| build_head_to_worktree_diff_view(&r, &p, n, false).unwrap();
    assert!(view("base").hunks.is_empty());
    assert!(view("empty").hunks.is_empty());
    let staged = view("staged");
    let lines: Vec<_> = staged.hunks.iter().flat_map(|h| &h.lines).collect();
    assert!(
        lines
            .iter()
            .any(|l| l.kind == DiffLineKind::Added && l.text == "+new")
    );
    assert!(lines.iter().any(|l| l.kind == DiffLineKind::Removed));
    assert!(
        view("deleted")
            .hunks
            .iter()
            .flat_map(|h| &h.lines)
            .any(|l| l.kind == DiffLineKind::Removed)
    );
    #[cfg(unix)]
    assert!(
        view("exec")
            .hunks
            .iter()
            .flat_map(|h| &h.lines)
            .any(|l| l.text == "new mode 100755")
    );
    for name in ["crlf", "fresh"] {
        assert!(
            view(name)
                .hunks
                .iter()
                .flat_map(|h| &h.lines)
                .any(|l| l.kind == DiffLineKind::Added && l.eol == DiffEol::Crlf)
        );
    }
    let tail = view("tail");
    let tail: Vec<_> = tail.hunks.iter().flat_map(|h| &h.lines).collect();
    assert!(
        tail.iter()
            .filter(|l| matches!(l.kind, DiffLineKind::Added | DiffLineKind::Removed))
            .all(|l| l.eol == DiffEol::None)
    );
    assert!(!tail.iter().any(|l| l.text.contains("No newline")));
    assert!(view(".env.local").is_secret_masked);
    assert!(
        !build_head_to_worktree_diff_view(&r, &p, ".env.local", true)
            .unwrap()
            .is_secret_masked
    );
    put(&p, "binary", b"a\0b");
    assert!(view("binary").is_binary);
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), p.join("escape")).unwrap();
        assert!(build_head_to_worktree_diff_view(&r, &p, "escape/private", true).is_err());
    }
}

#[test]
fn g1a_remote_ahead_behind_is_offline_and_accurate() {
    let (t, p, _e, r) = fixture();
    let remote = t.path().join("remote.git");
    git(t.path(), &["init", "--bare", remote.to_str().unwrap()]);
    git(&p, &["remote", "add", "origin", remote.to_str().unwrap()]);
    git(&p, &["push", "-u", "origin", "main"]);
    let base = git(&p, &["rev-parse", "HEAD"]);
    for name in ["one", "two"] {
        put(&p, name, name);
        commit(&p);
    }
    git(&p, &["switch", "--detach", &base]);
    put(&p, "remote", "remote");
    commit(&p);
    let other = git(&p, &["rev-parse", "HEAD"]);
    git(&p, &["update-ref", "refs/remotes/origin/main", &other]);
    git(&p, &["switch", "main"]);
    // Make any attempted remote access fail immediately; cached refs remain valid.
    git(
        &p,
        &["remote", "set-url", "origin", "/nonexistent/offline-remote"],
    );
    let before = bytes(&r.git_common_dir);
    for branch in [None, Some("main")] {
        assert_eq!(
            inspect_remote_ahead_behind(&r, &p, branch).unwrap(),
            Some(RemoteAheadBehind {
                tracking_ref: "refs/remotes/origin/main".into(),
                ahead: 2,
                behind: 1
            })
        );
    }
    assert_eq!(before, bytes(&r.git_common_dir));
    assert!(
        inspect_remote_ahead_behind(&r, &p, Some("missing"))
            .unwrap()
            .is_none()
    );
    git(&p, &["switch", "--detach"]);
    assert!(inspect_remote_ahead_behind(&r, &p, None).unwrap().is_none());
}

#[test]
fn g1a_changelist_crud_and_switch_here_shelf_undo_roundtrip() {
    let (_t, p, e, r) = fixture();
    let s = ChangelistStore::new(&r.git_common_dir);
    let before = bytes(&r.git_common_dir);
    assert_eq!(s.read_place("wt0").unwrap().active_id, "default");
    assert_eq!(before, bytes(&r.git_common_dir));
    s.reconcile_place("wt0", &[]).unwrap();
    assert!(!r.git_common_dir.join("vwt/changelists.json").exists());
    run_branch_create(&p, &e, "topic", None, None, false).unwrap();
    let auth = s.create("wt0", " Auth ").unwrap();
    assert!(s.create("wt0", "AUTH").is_err());
    s.set_active("wt0", &auth.id).unwrap();
    put(&p, "new", "auth");
    put(&p, "other", "other");
    s.reconcile_place("wt0", &["new".into(), "other".into()])
        .unwrap();
    s.move_paths("wt0", "default", &["other".into()]).unwrap();
    s.move_paths("wt0", &auth.id, &["other".into()]).unwrap();
    assert!(s.delete("wt0", "default").is_err());
    assert!(s.rename("wt0", "default", "Changed").is_err());
    s.rename("wt0", &auth.id, "Authentication").unwrap();
    let extra = s.create("wt0", "Extra").unwrap();
    s.move_paths("wt0", &extra.id, &["other".into()]).unwrap();
    s.delete("wt0", &extra.id).unwrap();
    let saved = s.snapshot_place("wt0").unwrap().unwrap();
    assert!(
        saved
            .lists
            .iter()
            .find(|l| l.id == auth.id)
            .unwrap()
            .paths
            .contains(&"new".into())
    );
    let away = run_switch_in_place(&p, &e, &opts("topic")).unwrap();
    let shelves = ShelfStore::new(&r.git_common_dir);
    assert_eq!(
        shelves
            .read_manifest(away.shelved_previous_shelf_id.as_deref().unwrap())
            .unwrap()
            .changelists,
        Some(saved.clone())
    );
    assert!(s.snapshot_place("wt0").unwrap().is_none());
    run_switch_in_place(&p, &e, &opts("main")).unwrap();
    assert_eq!(s.snapshot_place("wt0").unwrap(), Some(saved.clone()));
    let away = run_switch_in_place(&p, &e, &opts("topic")).unwrap();
    run_undo(
        &p,
        &e,
        &UndoOptions {
            op_id: away.undo_id,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(s.snapshot_place("wt0").unwrap(), Some(saved));
    assert_eq!(fs::read(p.join("new")).unwrap(), b"auth");
}

#[test]
fn g1a_changelist_compensation_and_interrupted_crash_recovery() {
    // Durable manifest, with neither files nor changelists cleared yet.
    for drift in [false, true] {
        let (_t, p, _e, r) = fixture();
        let s = ChangelistStore::new(&r.git_common_dir);
        let shelves = ShelfStore::new(&r.git_common_dir);
        put(&p, "private", "saved");
        let saved = layout(&s, "Auth", &["private"]);
        let stop = || panic!("interrupted after manifest publication");
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| shelves
                .shelve_worktree_with_id(
                    &r,
                    &p,
                    "main",
                    Some("wt0"),
                    true,
                    "shelf-interrupted",
                    ShelfCaptureHooks {
                        before_verify: None,
                        after_verify_before_clear: Some(&stop)
                    }
                )))
            .is_err()
        );
        assert_eq!(
            shelves
                .read_manifest("shelf-interrupted")
                .unwrap()
                .changelists,
            Some(saved.clone())
        );
        assert!(p.join("private").exists());
        assert_eq!(s.snapshot_place("wt0").unwrap(), Some(saved.clone()));
        if drift {
            s.rename("wt0", &saved.active_id, "Concurrent edit")
                .unwrap();
        }
        let live = s.snapshot_place("wt0").unwrap();
        let replay = shelves.shelve_worktree_with_id(
            &r,
            &p,
            "main",
            Some("wt0"),
            true,
            "shelf-interrupted",
            ShelfCaptureHooks::default(),
        );
        if drift {
            assert!(replay.unwrap_err().to_string().contains("semantic drift"));
            assert_eq!(s.snapshot_place("wt0").unwrap(), live);
        } else {
            replay.unwrap();
            assert!(!p.join("private").exists());
            assert!(s.snapshot_place("wt0").unwrap().is_none());
        }
        assert_eq!(
            shelves
                .read_manifest("shelf-interrupted")
                .unwrap()
                .changelists,
            Some(saved)
        );
    }
    interrupted_phases();
    for undo in [false, true] {
        failed_switch_compensates(undo);
    }
}

fn interrupted_phases() {
    let (_t, p, e, r) = fixture();
    run_branch_create(&p, &e, "topic", None, None, false).unwrap();
    let s = ChangelistStore::new(&r.git_common_dir);
    let shelves = ShelfStore::new(&r.git_common_dir);
    put(&p, "private", "saved");
    let saved = layout(&s, "Auth", &["private"]);
    let m = marker(&r, &p, "topic");
    write_pending_in_place(&r.git_common_dir, &m).unwrap();
    shelves
        .shelve_worktree_with_id(
            &r,
            &p,
            "main",
            Some("wt0"),
            true,
            &m.planned_source_shelf_id,
            ShelfCaptureHooks::default(),
        )
        .unwrap();
    assert_eq!(
        read_pending_in_place_readonly(&r.git_common_dir)
            .unwrap()
            .unwrap()
            .phase,
        PendingInPlacePhase::ShelvingSource
    );
    assert!(s.snapshot_place("wt0").unwrap().is_none());
    assert!(!p.join("private").exists());
    run_switch_in_place(&p, &e, &opts("topic")).unwrap();
    assert_eq!(
        shelves
            .read_manifest(&m.planned_source_shelf_id)
            .unwrap()
            .changelists,
        Some(saved.clone())
    );
    // Replay after file AND layout restoration, with phase still UnshelvingTarget.
    let mut m = marker(&r, &p, "main");
    m.source_shelf_outcome = SourceShelfOutcome::CleanNone;
    m.phase = PendingInPlacePhase::UnshelvingTarget;
    git(&p, &["switch", "main"]);
    let sid = m.target_shelf_to_restore.clone().unwrap();
    assert!(
        shelves
            .unshelve_idempotent_for_recovery(&r, &p, &sid, m.to_dest.target_oid())
            .unwrap()
            .is_applied()
    );
    s.restore_place_snapshot("wt0", &saved).unwrap();
    write_pending_in_place(&r.git_common_dir, &m).unwrap();
    // A restore failure must retain the pending marker and the target shelf.
    let lock = r.git_common_dir.join("vwt/changelists.lock");
    fs::remove_file(&lock).unwrap();
    fs::create_dir(&lock).unwrap();
    assert!(run_switch_in_place(&p, &e, &opts("main")).is_err());
    assert_eq!(
        read_pending_in_place_readonly(&r.git_common_dir)
            .unwrap()
            .unwrap()
            .phase,
        PendingInPlacePhase::UnshelvingTarget
    );
    assert!(shelves.read_manifest(&sid).is_ok());
    fs::remove_dir(&lock).unwrap();
    run_switch_in_place(&p, &e, &opts("main")).unwrap();
    assert!(
        read_pending_in_place_readonly(&r.git_common_dir)
            .unwrap()
            .is_none()
    );
    assert_eq!(s.snapshot_place("wt0").unwrap(), Some(saved));
    assert_eq!(fs::read(p.join("private")).unwrap(), b"saved");
}

fn failed_switch_compensates(undo: bool) {
    let (_t, p, e, r) = fixture();
    run_branch_create(&p, &e, "topic", None, None, false).unwrap();
    let s = ChangelistStore::new(&r.git_common_dir);
    let shelves = ShelfStore::new(&r.git_common_dir);
    put(&p, "base", "shelved main\n");
    layout(&s, "Main work", &["base"]);
    let forward = run_switch_in_place(&p, &e, &opts("topic")).unwrap();
    let target_sid = forward.shelved_previous_shelf_id.clone().unwrap();
    // Advance the inactive branch so its old saved edit now conflicts.
    git(&p, &["switch", "main"]);
    put(&p, "base", "incompatible committed main\n");
    commit(&p);
    git(&p, &["switch", "topic"]);
    put(&p, "private", "original topic work");
    let saved = layout(&s, "Topic work", &["private"]);
    let result = if undo {
        run_undo(
            &p,
            &e,
            &UndoOptions {
                op_id: forward.undo_id,
                ..Default::default()
            },
        )
        .map(|_| ())
    } else {
        run_switch_in_place(&p, &e, &opts("main")).map(|_| ())
    };
    assert!(result.unwrap_err().to_string().contains("shelf-conflict"));
    assert_eq!(git(&p, &["branch", "--show-current"]), "topic");
    assert_eq!(fs::read(p.join("private")).unwrap(), b"original topic work");
    assert_eq!(s.snapshot_place("wt0").unwrap(), Some(saved));
    assert!(
        read_pending_in_place_readonly(&r.git_common_dir)
            .unwrap()
            .is_none()
    );
    let remaining = shelves.list_shelves().unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].shelf_id, target_sid);
}
