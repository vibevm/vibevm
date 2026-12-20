#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use vibe_wt::git_client::{
    ChunkChoice, ConflictFileKind, ConflictResolution, ThreeWayFile, apply_non_conflicting,
    inspect_three_way_conflict, save_resolved_conflict,
};

#[test]
fn g3a_frozen_three_way_merge_exports_exist() {
    let _ = (
        std::any::type_name::<ConflictFileKind>(),
        std::any::type_name::<ThreeWayFile>(),
        std::any::type_name::<ChunkChoice>(),
        std::any::type_name::<ConflictResolution>(),
        inspect_three_way_conflict as fn(&_, &_, &str) -> _,
        apply_non_conflicting as fn(&mut ThreeWayFile) -> usize,
        save_resolved_conflict as fn(&_, &str, ConflictResolution) -> _,
    );
}

use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use vibe_wt::{RepoContext, git_client::*};
fn command(p: &Path, bin: &str, args: &[&str]) -> Output {
    let mut cmd = Command::new(bin);
    for k in vibe_wt::git::INHERITED_GIT_PATH_VARS {
        cmd.env_remove(k);
    }
    cmd.current_dir(p)
        .args(args)
        .env("VWT_PLAIN", "1")
        .output()
        .unwrap()
}
fn git(p: &Path, args: &[&str]) -> Vec<u8> {
    let o = command(p, "git", args);
    assert!(
        o.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    o.stdout
}
fn cli(p: &Path, args: &[&str]) -> String {
    let o = command(p, env!("CARGO_BIN_EXE_vwt"), args);
    assert!(
        o.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap()
}
fn put(p: &Path, name: &str, bytes: impl AsRef<[u8]>) {
    fs::write(p.join(name), bytes).unwrap();
}
fn commit(p: &Path) {
    git(p, &["add", "-A"]);
    git(p, &["commit", "-qm", "base"]);
}
fn repo() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    for args in [
        vec!["init", "-qb", "main"],
        vec!["config", "user.name", "Test"],
        vec!["config", "user.email", "test@example.test"],
        vec!["config", "core.autocrlf", "false"],
    ] {
        git(t.path(), &args);
    }
    t
}
fn merge(p: &Path) {
    let out = command(p, "git", &["merge", "other"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
}
fn conflict(base: &[u8], ours: Option<&[u8]>, theirs: Option<&[u8]>) -> tempfile::TempDir {
    let t = repo();
    let p = t.path();
    put(p, "f", base);
    commit(p);
    git(p, &["checkout", "-qb", "other"]);
    if let Some(b) = theirs {
        put(p, "f", b);
    } else {
        fs::remove_file(p.join("f")).unwrap();
    }
    commit(p);
    git(p, &["checkout", "-q", "main"]);
    if let Some(b) = ours {
        put(p, "f", b);
    } else {
        fs::remove_file(p.join("f")).unwrap();
    }
    commit(p);
    merge(p);
    t
}
fn inspect(p: &Path) -> ThreeWayFile {
    let repo = vibe_wt::git::audit::without_preview_writes(|| RepoContext::discover(p)).unwrap();
    inspect_three_way_conflict(&repo, p, "f").unwrap()
}
#[test]
fn g3a_three_way_both_modified_auto_nonconflicting_manual_crlf_and_save() {
    for style in ["merge", "diff3"] {
        let t = conflict(
            b"top\r\na\r\nb\r\nmiddle\r\nc\r\nd\r\nbottom\r\n",
            Some(b"OUR TOP\r\na\r\nb\r\nOUR MIDDLE\r\nc\r\nd\r\nbottom\r\n"),
            Some(b"top\r\na\r\nb\r\nTHEIR MIDDLE\r\nc\r\nd\r\nTHEIR BOTTOM\r\n"),
        );
        let p = t.path();
        git(p, &["checkout", &format!("--conflict={style}"), "--", "f"]);
        let index = fs::read(p.join(".git/index")).unwrap();
        let work = fs::read(p.join("f")).unwrap();
        let mut f = inspect(p);
        assert_eq!(fs::read(p.join(".git/index")).unwrap(), index);
        assert_eq!(fs::read(p.join("f")).unwrap(), work);
        assert!(!p.join(".git/vwt").exists());
        assert_eq!(f.kind, ConflictFileKind::BothModified);
        assert_eq!(f.eol, "\r\n");
        assert!(f.has_trailing_eol);
        assert!(
            f.chunks
                .iter()
                .any(|c| c.kind == ChunkKind::OursOnly && !c.resolved)
        );
        assert!(
            f.chunks
                .iter()
                .any(|c| c.kind == ChunkKind::TheirsOnly && !c.resolved)
        );
        assert_eq!(apply_non_conflicting(&mut f), 2);
        assert_eq!(apply_non_conflicting(&mut f), 0);
        assert!(render_resolved_bytes(&f).is_err());
        let id = f
            .chunks
            .iter()
            .find(|c| c.kind == ChunkKind::Conflict)
            .unwrap()
            .id;
        for marker in ["<<<<<<<", "|||||||", "=======", ">>>>>>>"] {
            assert!(
                apply_chunk_choice(&mut f, id, ChunkChoice::Manual(vec![marker.into()])).is_err()
            );
        }
        assert!(!f.chunks[id].resolved);
        assert!(apply_chunk_choice(&mut f, usize::MAX, ChunkChoice::Base).is_err());
        apply_chunk_choice(&mut f, id, ChunkChoice::BothOursFirst).unwrap();
        let rendered = render_resolved_bytes(&f).unwrap();
        assert_eq!(
            rendered,
            b"OUR TOP\r\na\r\nb\r\nOUR MIDDLE\r\nTHEIR MIDDLE\r\nc\r\nd\r\nTHEIR BOTTOM\r\n"
        );
        save_resolved_conflict(p, "f", ConflictResolution::ResolvedBytes(rendered.clone()))
            .unwrap();
        assert_eq!(fs::read(p.join("f")).unwrap(), rendered);
        assert_eq!(git(p, &["show", ":f"]), rendered);
        assert!(git(p, &["ls-files", "-u"]).is_empty());
        continue_in_progress_op(p).unwrap();
        assert!(!p.join(".git/MERGE_HEAD").exists());
    }
}
#[test]
fn g3a_three_way_modify_delete_diff3_markers_and_binary_conflict() {
    for (ours, resolution, expected) in [
        (
            Some(b"ours\n".as_slice()),
            ConflictResolution::AcceptOurs,
            Some(b"ours\n".as_slice()),
        ),
        (
            Some(b"ours\n".as_slice()),
            ConflictResolution::DeleteFile,
            None,
        ),
        (
            Some(b"ours\n".as_slice()),
            ConflictResolution::AcceptTheirs,
            None,
        ),
        (None, ConflictResolution::AcceptOurs, None),
        (
            None,
            ConflictResolution::AcceptTheirs,
            Some(b"theirs\n".as_slice()),
        ),
    ] {
        let theirs = if ours.is_some() {
            None
        } else {
            Some(b"theirs\n".as_slice())
        };
        let t = conflict(b"base\n", ours, theirs);
        let p = t.path();
        let f = inspect(p);
        assert_eq!(
            f.kind,
            ConflictFileKind::ModifyDelete {
                kept_side: if ours.is_some() {
                    ConflictSide::Ours
                } else {
                    ConflictSide::Theirs
                }
            }
        );
        assert!(render_resolved_bytes(&f).is_err());
        // Simulate a user already deleting the remaining worktree leaf.
        fs::remove_file(p.join("f")).unwrap();
        let repo = RepoContext::discover(p).unwrap();
        assert!(
            ConflictSet::inspect(&repo, p).unwrap().entries[0]
                .marker_lines
                .is_empty()
        );
        save_resolved_conflict(p, "f", resolution).unwrap();
        assert!(git(p, &["ls-files", "-u"]).is_empty());
        assert_eq!(fs::read(p.join("f")).ok().as_deref(), expected);
    }
    let t = conflict(b"base\n", Some(b"ours\n"), Some(b"theirs\n"));
    let p = t.path();
    put(p, "f", "||||||| base\n");
    assert_eq!(check_markers_cleared(p, "f").unwrap(), [1]);
    assert!(continue_in_progress_op(p).is_err());
    for marker in ["<<<<<<<", "|||||||", "=======", ">>>>>>>"] {
        assert!(
            save_resolved_conflict(
                p,
                "f",
                ConflictResolution::ResolvedBytes(marker.as_bytes().to_vec())
            )
            .is_err()
        );
    }
    assert_eq!(fs::read(p.join("f")).unwrap(), b"||||||| base\n");
    let t = conflict(b"base\0", Some(b"ours\0"), Some(b"theirs\0"));
    let p = t.path();
    assert_eq!(inspect(p).kind, ConflictFileKind::Binary);
    assert!(render_resolved_bytes(&inspect(p)).is_err());
    save_resolved_conflict(p, "f", ConflictResolution::AcceptTheirs).unwrap();
    assert_eq!(git(p, &["show", ":f"]), b"theirs\0");
}
fn short_head(p: &Path) -> String {
    String::from_utf8(git(p, &["rev-parse", "HEAD"])).unwrap()[..7].into()
}
#[test]
fn g3a_wave2_cli_remarks_4_to_8_human_and_undo_summaries() {
    let t = repo();
    let p = t.path();
    put(p, "f", "a\nb\nc\nd\ne\nf\ng\n");
    commit(p);
    put(p, "f", "A\nb\nc\nd\ne\nf\nG\n");
    let out = cli(
        p,
        &["commit", "--dry-run", "--hunks", "f:1", "-m", "feat: part"],
    );
    assert!(out.contains("Would commit 1 file\n"), "{out}");
    assert!(out.contains("f (1 of 2 hunks)"));
    assert!(!out.contains("file(s)"));
    assert!(!p.join(".git/vwt").exists());
    let out = cli(p, &["commit", "--hunks", "f:1", "-m", "feat: part"]);
    let oid = short_head(p);
    assert!(
        out.starts_with(&format!(
            "Committed {oid} on main: feat: part (1 file, 1 of 2 hunks)\n  f (1 of 2 hunks)\nUndo: vwt undo\n"
        )),
        "{out}"
    );
    assert!(out.contains("f (1 of 2 hunks)"));
    assert!(!out.contains("\\n") && !out.contains("files changed") && !out.contains("[main"));
    let out = cli(p, &["undo", "--dry-run"]);
    assert!(out.contains(&format!("committed {oid} on main")), "{out}");
    assert!(!out.contains("git client operation"));
    assert!(
        cli(
            p,
            &["commit", "--amend", "--dry-run", "-m", "feat: amended"]
        )
        .contains("Would amend HEAD (message only)")
    );
    let out = cli(p, &["commit", "--amend", "-m", "feat: amended"]);
    let oid = short_head(p);
    assert!(out.starts_with(&format!(
        "Amended {oid} on main: feat: amended (message only)"
    )));
    assert!(cli(p, &["undo", "--dry-run"]).contains(&format!("amended {oid} on main")));
    let out = cli(p, &["rollback", "--dry-run", "--hunks", "f:1"]);
    assert!(
        out.contains("Would roll back 1 file\n") && out.contains("f (1 of 1 hunk)"),
        "{out}"
    );
    assert!(!out.contains("(partial)"));
    let out = cli(p, &["rollback", "--hunks", "f:1"]);
    assert!(out.contains("Rolled back 1 file\n") && out.contains("f (1 of 1 hunk)"));
    assert!(out.contains("Undo: vwt undo") && !out.contains("rollback-"));
    assert!(cli(p, &["undo", "--dry-run"]).contains("rolled back 1 hunk in f"));
    cli(p, &["undo"]);
    let out: serde_json::Value =
        serde_json::from_str(&cli(p, &["--json", "rollback", "--hunks", "f:1"])).unwrap();
    assert!(
        out["rollback_id"]
            .as_str()
            .unwrap()
            .starts_with("rollback-")
    );
    cli(p, &["undo"]);
    for verb in ["commit", "rollback"] {
        let mut args = vec![verb, "--dry-run", "--hunks", "f:1:1-2"];
        if verb == "commit" {
            args.extend(["-m", "lines"]);
        }
        let out = cli(p, &args);
        assert!(out.contains("f (lines 1–2 of hunk 1)"), "{out}");
        args.retain(|a| *a != "--dry-run");
        let out = cli(p, &args);
        assert!(out.contains("f (lines 1–2 of hunk 1)"), "{out}");
        if verb == "rollback" {
            assert!(
                cli(p, &["undo", "--dry-run"]).contains("rolled back lines 1–2 of hunk 1 in f")
            );
        }
        cli(p, &["undo"]);
    }
}

#[test]
fn g3a_alignment_insertions_deletions_both_added_and_all_choices() {
    let t = conflict(
        b"start\nsame\nanchor\nremove\nanchor2\nx\nend",
        Some(b"insert\nstart\nSAME\nanchor\nanchor2\nours\nend"),
        Some(b"start\nSAME\nanchor\nremove\nanchor2\ntheirs\nend"),
    );
    let mut f = inspect(t.path());
    assert!(!f.has_trailing_eol);
    assert!(f.chunks.iter().any(|c| c.kind == ChunkKind::BothSame));
    assert_eq!(apply_non_conflicting(&mut f), 3);
    let id = f
        .chunks
        .iter()
        .find(|c| c.kind == ChunkKind::Conflict)
        .unwrap()
        .id;
    for (choice, middle) in [
        (ChunkChoice::Ours, "ours"),
        (ChunkChoice::Theirs, "theirs"),
        (ChunkChoice::Base, "x"),
        (ChunkChoice::BothTheirsFirst, "theirs\nours"),
        (ChunkChoice::Manual(vec!["edited".into()]), "edited"),
    ] {
        apply_chunk_choice(&mut f, id, choice).unwrap();
        assert_eq!(
            render_resolved_bytes(&f).unwrap(),
            format!("insert\nstart\nSAME\nanchor\nanchor2\n{middle}\nend").as_bytes()
        );
    }
    f.chunks[id].result = vec!["||||||| base".into()];
    assert!(render_resolved_bytes(&f).is_err());
    let t = repo();
    let p = t.path();
    git(p, &["commit", "--allow-empty", "-qm", "base"]);
    git(p, &["checkout", "-qb", "other"]);
    put(p, "f", "theirs");
    commit(p);
    git(p, &["checkout", "-q", "main"]);
    put(p, "f", "ours");
    commit(p);
    merge(p);
    let mut f = inspect(p);
    assert_eq!(f.kind, ConflictFileKind::BothAdded);
    assert!(f.base_text.is_none());
    assert_eq!(f.chunks.len(), 1);
    assert_eq!(apply_non_conflicting(&mut f), 0);
    apply_chunk_choice(&mut f, 0, ChunkChoice::BothTheirsFirst).unwrap();
    assert_eq!(render_resolved_bytes(&f).unwrap(), b"theirs\nours");
    save_resolved_conflict(p, "f", ConflictResolution::AcceptOurs).unwrap();
    let repo = RepoContext::discover(p).unwrap();
    assert!(matches!(
        inspect_three_way_conflict(&repo, p, "f"),
        Err(vibe_wt::WtError::InvalidInput { .. })
    ));
    assert!(save_resolved_conflict(p, "f", ConflictResolution::DeleteFile).is_err());
    assert_eq!(fs::read(p.join("f")).unwrap(), b"ours");
}

#[cfg(unix)]
#[test]
fn g3a_symlink_safety_special_kind_and_multiline_hook_output() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let t = conflict(b"base\n", Some(b"ours\n"), Some(b"theirs\n"));
    let p = t.path();
    let outside = tempfile::tempdir().unwrap();
    put(outside.path(), "untouched", "outside");
    fs::remove_file(p.join("f")).unwrap();
    symlink(outside.path().join("untouched"), p.join("f")).unwrap();
    assert!(
        save_resolved_conflict(p, "f", ConflictResolution::ResolvedBytes(b"new".to_vec())).is_err()
    );
    assert_eq!(
        fs::read(outside.path().join("untouched")).unwrap(),
        b"outside"
    );
    symlink(outside.path(), p.join("dir")).unwrap();
    let repo_context = RepoContext::discover(p).unwrap();
    assert!(inspect_three_way_conflict(&repo_context, p, "dir/untouched").is_err());
    assert!(
        save_resolved_conflict(
            p,
            "dir/untouched",
            ConflictResolution::ResolvedBytes(b"new".to_vec())
        )
        .is_err()
    );
    let t = repo();
    let p = t.path();
    symlink("base", p.join("f")).unwrap();
    commit(p);
    git(p, &["checkout", "-qb", "other"]);
    fs::remove_file(p.join("f")).unwrap();
    symlink("theirs", p.join("f")).unwrap();
    commit(p);
    git(p, &["checkout", "-q", "main"]);
    fs::remove_file(p.join("f")).unwrap();
    symlink("ours", p.join("f")).unwrap();
    commit(p);
    merge(p);
    let snap = vibe_wt::git_client::inspect_repo_snapshot(p).unwrap();
    assert_eq!(snap.conflicts.in_progress, Some(ConflictOpKind::Merge));
    assert_eq!(snap.conflicts.entries.len(), 1);
    assert_eq!(snap.conflicts.entries[0].rel_path, "f");
    assert!(!snap.conflicts.entries[0].has_markers);
    assert!(continue_in_progress_op(p).is_err());
    {
        let repo_ctx = RepoContext::discover(p).unwrap();
        let _held = vibe_wt::lease::acquire_mutation_lease_guard(
            &repo_ctx.git_common_dir,
            p,
            "foreign lease test",
        )
        .unwrap();
        assert!(continue_in_progress_op(p).is_err());
        assert!(abort_in_progress_op(p).is_err());
        assert!(p.join(".git/MERGE_HEAD").exists());
    }
    let f = inspect(p);
    assert_eq!(f.kind, ConflictFileKind::Special);
    assert!(render_resolved_bytes(&f).is_err());
    save_resolved_conflict(p, "f", ConflictResolution::AcceptTheirs).unwrap();
    assert_eq!(fs::read_link(p.join("f")).unwrap(), Path::new("theirs"));
    assert_eq!(continue_in_progress_op(p).unwrap(), ConflictOpKind::Merge);
    let t = repo();
    let p = t.path();
    put(p, "f", "base");
    commit(p);
    let hook = p.join(".git/hooks/pre-commit");
    fs::write(&hook, "#!/bin/sh\nprintf 'hook first\\nhook second\\n'\n").unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    git(p, &["checkout", "--detach"]);
    put(p, "f", "new");
    let out = cli(
        p,
        &["commit", "--paths", "f", "-m", "feat: subject\n\nbody"],
    );
    assert!(
        out.starts_with(&format!(
            "Committed {}: feat: subject (1 file)\n  f\n",
            short_head(p)
        )),
        "{out}"
    );
    assert!(out.contains("hook first\nhook second\n"), "{out}");
    assert!(!out.contains("\\n") && !out.contains("file changed") && !out.contains("body"));
    assert!(cli(p, &["undo", "--dry-run"]).contains(&format!("committed {}", short_head(p))));
}
