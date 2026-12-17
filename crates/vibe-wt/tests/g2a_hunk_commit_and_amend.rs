specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use vibe_wt::git_client::{
    AmendPreview, RawHunk, SelectiveCommitOptions, commit_selected_changes_ext,
    inspect_last_commit_for_amend, synthesize_partial_bytes,
};

#[test]
fn g2a_frozen_hunk_commit_and_amend_exports_exist() {
    let opts = SelectiveCommitOptions::new("feat: test");
    assert!(!opts.amend);
    let _ = (
        std::any::type_name::<RawHunk>(),
        std::any::type_name::<AmendPreview>(),
        commit_selected_changes_ext as fn(&_, &_, &_, &_) -> _,
        inspect_last_commit_for_amend as fn(&_, &_) -> _,
        synthesize_partial_bytes
            as fn(&[u8], &[u8], &[RawHunk], &[vibe_wt::git_client::HunkSelection]) -> _,
    );
}

use std::{collections::BTreeMap, fs, path::Path, process::Command};
use vibe_wt::{RepoContext, git_client::*, ops_journal::list_entries};
fn git(p: &Path, args: &[&str]) -> Vec<u8> {
    let mut c = Command::new("git");
    for k in vibe_wt::git::INHERITED_GIT_PATH_VARS {
        c.env_remove(k);
    }
    let out = c
        .current_dir(p)
        .args(["--no-optional-locks", "--literal-pathspecs"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
fn text(p: &Path, args: &[&str]) -> String {
    String::from_utf8(git(p, args)).unwrap().trim().into()
}
fn put(p: &Path, name: &str, data: impl AsRef<[u8]>) {
    fs::write(p.join(name), data).unwrap();
}
fn repo() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    git(t.path(), &["init", "-qb", "main"]);
    git(t.path(), &["config", "user.name", "Test"]);
    git(t.path(), &["config", "user.email", "test@example.test"]);
    git(t.path(), &["config", "core.autocrlf", "false"]);
    t
}
fn base(p: &Path) {
    git(p, &["add", "-A"]);
    git(p, &["commit", "--allow-empty", "-qm", "base"]);
}
fn whole(paths: &[&str]) -> (SelectionSet, Vec<String>) {
    let paths = paths.iter().map(|p| (*p).into()).collect::<Vec<_>>();
    let mut s = SelectionSet::default();
    s.select_all(&paths);
    (s, paths)
}
fn hunk(s: &mut SelectionSet, path: &str, index: usize, lines: Option<Vec<LineRange>>) {
    s.select_hunk(
        path,
        HunkSelection {
            hunk_index: index,
            lines,
        },
    );
}
fn snap(p: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(p: &Path, root: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for item in fs::read_dir(p).unwrap() {
            let p = item.unwrap().path();
            if p.is_dir() {
                walk(&p, root, out);
            } else {
                out.insert(
                    p.strip_prefix(root).unwrap().to_string_lossy().into(),
                    fs::read(p).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(p, p, &mut out);
    out
}
#[test]
fn g2a_partial_hunk_and_line_commit_preserves_crlf_no_eol_and_unselected_worktree() {
    let t = repo();
    let p = t.path();
    put(p, "multi", b"a\nb\nc\nd\ne\nf\ng\nh\ni\nj\n");
    put(p, "crlf", b"a\r\nb\r\nc\r\n");
    put(p, "noeol", b"a\nb");
    put(p, "staged", b"base");
    base(p);
    put(p, "multi", b"A\nb\nc\nd\nE\nf\ng\nh\ni\nJ\n");
    put(p, "crlf", b"A\r\nb\r\nc\r\n");
    put(p, "noeol", b"a\nB");
    put(p, "staged", b"saved staging");
    git(p, &["add", "staged"]);
    let repo = RepoContext::discover(p).unwrap();
    let before = ["multi", "crlf", "noeol"].map(|n| fs::read(p.join(n)).unwrap());
    let (a, b, raw) = inspect_raw_hunks(&repo, p, Some("HEAD"), None, "multi").unwrap();
    assert_eq!(raw.len(), 3);
    let mut s = SelectionSet::default();
    hunk(&mut s, "multi", 0, None);
    hunk(
        &mut s,
        "multi",
        1,
        Some(vec![LineRange { start: 1, end: 1 }]),
    );
    hunk(&mut s, "crlf", 0, None);
    hunk(&mut s, "noeol", 0, None);
    assert_eq!(s.state_for_raw_hunks("multi", &raw), CheckState::Partial);
    let reversed = synthesize_reverted_bytes(&a, &b, &raw, &s.hunk_selections()["multi"]).unwrap();
    assert_eq!(reversed, b"a\nb\nc\nd\nf\ng\nh\ni\nJ\n");
    for invalid in [
        HunkSelection {
            hunk_index: 99,
            lines: None,
        },
        HunkSelection {
            hunk_index: 0,
            lines: Some(vec![]),
        },
        HunkSelection {
            hunk_index: 0,
            lines: Some(vec![LineRange { start: 1, end: 9 }]),
        },
    ] {
        assert!(matches!(
            synthesize_partial_bytes(&a, &b, &raw, &[invalid]),
            Err(vibe_wt::WtError::InvalidInput { .. })
        ));
    }
    let paths = vec!["multi".into(), "crlf".into(), "noeol".into()];
    let r = commit_selected_changes_ext(p, &s, &paths, &SelectiveCommitOptions::new("partial"))
        .unwrap();
    assert!(r.op_id.is_some());
    assert_eq!(
        git(p, &["show", "HEAD:multi"]),
        b"A\nb\nc\nd\ne\nE\nf\ng\nh\ni\nj\n"
    );
    assert_eq!(git(p, &["show", "HEAD:crlf"]), b"A\r\nb\r\nc\r\n");
    assert_eq!(git(p, &["show", "HEAD:noeol"]), b"a\nB");
    assert_eq!(git(p, &["show", ":staged"]), b"saved staging");
    assert_eq!(
        ["multi", "crlf", "noeol"].map(|n| fs::read(p.join(n)).unwrap()),
        before
    );
    for (old, new) in [
        (b"tail".as_slice(), b"tail\nnext".as_slice()),
        (b"tail", b"new\n"),
        (b"tail\n", b"new"),
    ] {
        put(p, "edge", old);
        base(p);
        put(p, "edge", new);
        let (a, b, h) = inspect_raw_hunks(&repo, p, Some("HEAD"), None, "edge").unwrap();
        let all: Vec<_> = h
            .iter()
            .map(|h| HunkSelection {
                hunk_index: h.hunk_index,
                lines: None,
            })
            .collect();
        assert_eq!(synthesize_partial_bytes(&a, &b, &h, &all).unwrap(), new);
        assert_eq!(synthesize_reverted_bytes(&a, &b, &h, &all).unwrap(), old);
    }
    let (mut sel, leaves) = whole(&["dir/a"]);
    hunk(&mut sel, "dir/a", 0, None);
    assert_eq!(sel.state_for("dir/a", false), CheckState::Partial);
    assert_eq!(
        sel.state_for_with_leaves("dir", true, &leaves),
        CheckState::Partial
    );
    assert_eq!(sel.state_for("dir", true), CheckState::Partial);
    sel.toggle_path("dir/a", false, &leaves);
    assert!(sel.hunk_selections().is_empty());
}
#[test]
fn g2a_rename_edit_mode_change_binary_and_submodule_commit() {
    let t = repo();
    let p = t.path();
    put(p, "old", b"a\nb\nc\nd\ne\nf\ng\n");
    put(p, "mode", b"script\n");
    put(p, "binary", b"old\0binary");
    base(p);
    git(p, &["mv", "old", "new"]);
    put(p, "new", b"A\nb\nc\nd\ne\nf\nG\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(p.join("mode"), fs::Permissions::from_mode(0o755)).unwrap();
    }
    put(p, "binary", b"new\0binary");
    let (mut s, paths) = whole(&["new", "mode", "binary"]);
    hunk(&mut s, "new", 0, None);
    commit_selected_changes_ext(
        p,
        &s,
        &paths,
        &SelectiveCommitOptions::new("rename partial"),
    )
    .unwrap();
    assert!(git(p, &["ls-tree", "HEAD", "--", "old"]).is_empty());
    assert_eq!(git(p, &["show", "HEAD:new"]), b"A\nb\nc\nd\ne\nf\ng\n");
    assert_eq!(fs::read(p.join("new")).unwrap(), b"A\nb\nc\nd\ne\nf\nG\n");
    assert_eq!(git(p, &["show", "HEAD:binary"]), b"new\0binary");
    #[cfg(unix)]
    assert!(text(p, &["ls-tree", "HEAD", "mode"]).starts_with("100755"));
    let sub = repo();
    put(sub.path(), "file", b"first");
    base(sub.path());
    git(
        p,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            sub.path().to_str().unwrap(),
            "sub",
        ],
    );
    base(p);
    let sp = p.join("sub");
    git(&sp, &["config", "user.name", "Test"]);
    git(&sp, &["config", "user.email", "test@example.test"]);
    put(&sp, "file", b"second");
    base(&sp);
    let (s, paths) = whole(&["sub"]);
    commit_selected_changes_ext(p, &s, &paths, &SelectiveCommitOptions::new("gitlink")).unwrap();
    assert!(text(p, &["ls-tree", "HEAD", "sub"]).starts_with("160000"));
    assert!(text(p, &["ls-tree", "HEAD", "sub"]).contains(&text(&sp, &["rev-parse", "HEAD"])));
    put(p, "binary", b"bad\0partial");
    put(&sp, "file", b"third");
    base(&sp);
    #[cfg(unix)]
    std::os::unix::fs::symlink("new", p.join("link")).unwrap();
    let mut cases = vec!["binary", "sub"];
    #[cfg(unix)]
    cases.push("link");
    for path in cases {
        let (mut s, paths) = whole(&[path]);
        hunk(&mut s, path, 0, None);
        let head = git(p, &["rev-parse", "HEAD"]);
        assert!(
            commit_selected_changes_ext(p, &s, &paths, &SelectiveCommitOptions::new("refuse"))
                .is_err()
        );
        assert_eq!(git(p, &["rev-parse", "HEAD"]), head);
    }
    put(p, ".gitattributes", b"filtered filter=test\n");
    put(p, "filtered", b"plain\n");
    base(p);
    git(p, &["config", "filter.test.clean", "cat"]);
    put(p, "filtered", b"changed\n");
    let (mut s, paths) = whole(&["filtered"]);
    hunk(&mut s, "filtered", 0, None);
    for dry_run in [false, true] {
        let mut o = SelectiveCommitOptions::new("filter");
        o.dry_run = dry_run;
        assert!(
            commit_selected_changes_ext(p, &s, &paths, &o)
                .unwrap_err()
                .to_string()
                .contains("clean filter")
        );
    }
}
#[test]
#[cfg(unix)]
fn g2a_hooks_run_on_temp_index_and_rejection_preserves_real_index_and_worktree() {
    use std::os::unix::fs::PermissionsExt;
    let t = repo();
    let p = t.path();
    put(p, "f", b"a\nb\nc\nd\ne\nf\ng\n");
    put(p, "other", b"base");
    base(p);
    put(p, "f", b"clean\nb\nc\nd\ne\nf\nFORBIDDEN\n");
    put(p, "other", b"staged");
    git(p, &["add", "other"]);
    let hook = p.join(".git/hooks/pre-commit");
    fs::write(&hook,b"#!/bin/sh\nif git diff --cached | grep -q FORBIDDEN; then echo rejected-forbidden >&2; exit 1; fi\necho accepted-temp-index >&2\n").unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    let (mut s, paths) = whole(&["f"]);
    hunk(&mut s, "f", 1, None);
    let index = fs::read(p.join(".git/index")).unwrap();
    let head = git(p, &["rev-parse", "HEAD"]);
    let work = fs::read(p.join("f")).unwrap();
    assert!(
        commit_selected_changes_ext(p, &s, &paths, &SelectiveCommitOptions::new("reject"))
            .unwrap_err()
            .to_string()
            .contains("rejected-forbidden")
    );
    assert_eq!(fs::read(p.join(".git/index")).unwrap(), index);
    assert_eq!(git(p, &["rev-parse", "HEAD"]), head);
    assert_eq!(fs::read(p.join("f")).unwrap(), work);
    put(p, ".git/index.lock", b"owned by someone else");
    assert!(
        commit_selected_changes_ext(p, &s, &paths, &SelectiveCommitOptions::new("locked")).is_err()
    );
    assert_eq!(
        fs::read(p.join(".git/index.lock")).unwrap(),
        b"owned by someone else"
    );
    fs::remove_file(p.join(".git/index.lock")).unwrap();
    let mut opts = SelectiveCommitOptions::new("preview");
    opts.dry_run = true;
    let before = snap(&p.join(".git"));
    assert!(
        commit_selected_changes_ext(p, &s, &paths, &opts)
            .unwrap()
            .dry_run
    );
    assert_eq!(snap(&p.join(".git")), before);
    s.clear_hunks("f");
    hunk(&mut s, "f", 0, None);
    let r =
        commit_selected_changes_ext(p, &s, &paths, &SelectiveCommitOptions::new("clean")).unwrap();
    assert!(r.hook_output.contains("accepted-temp-index"));
    assert_eq!(git(p, &["show", ":other"]), b"staged");
    assert_eq!(git(p, &["show", "HEAD:f"]), b"clean\nb\nc\nd\ne\nf\ng\n");
    assert_eq!(fs::read(p.join("f")).unwrap(), work);
    let mut o = SelectiveCommitOptions::new("skip hook");
    o.run_hooks = false;
    s.clear_hunks("f");
    commit_selected_changes_ext(p, &s, &paths, &o).unwrap();
}

fn family_child(p: &Path) {
    use vibe_wt::family::{BranchHome, BranchRecord, FamilyStore, ForkConfidence};
    let c = p.join(".git");
    let mut doc = FamilyStore::new(&c).read().unwrap();
    doc.revision = 1;
    for (name, parent) in [("main", None), ("child", Some("refs/heads/main"))] {
        let full_ref = format!("refs/heads/{name}");
        doc.branches.insert(
            full_ref.clone(),
            BranchRecord {
                full_ref,
                name: name.into(),
                last_tip: Some(text(p, &["rev-parse", "HEAD"])),
                logical_parent: parent.map(str::to_owned),
                merge_target: None,
                fork_frontier: vec![text(p, &["rev-parse", "HEAD"])],
                fork_confidence: ForkConfidence::Recorded,
                home: BranchHome::Shelved,
                shelf_id: None,
                remote_cache: None,
                updated_at_ms: 0,
            },
        );
    }
    fs::create_dir_all(c.join("vwt")).unwrap();
    fs::write(c.join("vwt/family.json"), serde_json::to_vec(&doc).unwrap()).unwrap();
    git(p, &["branch", "child"]);
}
fn undo(p: &Path) {
    vibe_wt::run_undo(
        p,
        &vibe_wt::WtEnv::empty(),
        &vibe_wt::UndoOptions::default(),
    )
    .unwrap();
}
#[test]
fn g2a_amend_pushed_and_child_guards_merge_root_late_compensation_and_vwt_undo() {
    use vibe_wt::family::{FamilyStore, ForkConfidence};
    let t = repo();
    let p = t.path();
    put(p, "f", b"base");
    base(p);
    let repo = RepoContext::discover(p).unwrap();
    let common = &repo.git_common_dir;
    let old = text(p, &["rev-parse", "HEAD"]);
    let preview = inspect_last_commit_for_amend(&repo, p).unwrap();
    assert_eq!(preview.head_oid, old);
    assert_eq!(preview.message.trim(), "base");
    assert_eq!(preview.changed_paths, ["f"]);
    let empty = SelectionSet::default();
    let mut opts = SelectiveCommitOptions::new("amended root");
    opts.amend = true;
    git(p, &["update-ref", "refs/remotes/origin/main", &old]);
    assert!(
        commit_selected_changes_ext(p, &empty, &[], &opts)
            .unwrap_err()
            .to_string()
            .contains("allow_pushed_amend")
    );
    opts.allow_pushed_amend = true;
    family_child(p);
    let child = text(p, &["rev-parse", "child"]);
    let refusal = commit_selected_changes_ext(p, &empty, &[], &opts)
        .unwrap_err()
        .to_string();
    assert!(refusal.contains("allow_child_amend"), "{refusal}");
    opts.allow_child_amend = true;
    let r = commit_selected_changes_ext(p, &empty, &[], &opts).unwrap();
    assert!(r.amended);
    assert!(r.backup_ref.is_some());
    assert_eq!(
        text(p, &["rev-list", "--parents", "-n", "1", "HEAD"])
            .split_whitespace()
            .count(),
        1
    );
    assert_eq!(text(p, &["rev-parse", "child"]), child);
    assert_eq!(
        FamilyStore::new(common).read().unwrap().branches["refs/heads/child"].fork_confidence,
        ForkConfidence::Rewritten
    );
    let index = fs::read(common.join("index")).unwrap();
    undo(p);
    assert_eq!(text(p, &["rev-parse", "HEAD"]), old);
    assert_eq!(fs::read(common.join("index")).unwrap(), index);
    assert_eq!(fs::read(p.join("f")).unwrap(), b"base");
    let (sel, paths) = whole(&["f"]);
    put(p, "f", b"valid operation");
    let valid = commit_selected_changes_ext(p, &sel, &paths, &SelectiveCommitOptions::new("valid"))
        .unwrap();
    let accepted = text(p, &["rev-parse", "HEAD"]);
    let rows = list_entries(common).unwrap();
    for fp in [
        CommitExtFailpoint::AfterHeadBeforeFamily,
        CommitExtFailpoint::AfterFamilyBeforeJournal,
        CommitExtFailpoint::AfterJournalBeforeIndexRename,
    ] {
        let family = FamilyStore::new(common).read().unwrap();
        let idx = fs::read(common.join("index")).unwrap();
        put(p, "f", b"failed candidate");
        assert!(commit_selected_changes_ext_with_failpoint(p, &sel, &paths, &opts, fp).is_err());
        assert_eq!(text(p, &["rev-parse", "HEAD"]), accepted);
        assert_eq!(fs::read(common.join("index")).unwrap(), idx);
        assert_eq!(list_entries(common).unwrap(), rows);
        let restored = FamilyStore::new(common).read().unwrap();
        assert_eq!(restored.places, family.places);
        assert_eq!(restored.branches, family.branches);
    }
    let index = fs::read(common.join("index")).unwrap();
    undo(p);
    assert_eq!(
        text(p, &["rev-parse", "HEAD"]),
        valid.previous_head_oid.unwrap()
    );
    assert_eq!(fs::read(common.join("index")).unwrap(), index);
    assert_eq!(fs::read(p.join("f")).unwrap(), b"failed candidate");
    let r = commit_selected_changes_ext(
        p,
        &sel,
        &paths,
        &SelectiveCommitOptions::new("branch guard"),
    )
    .unwrap();
    git(p, &["checkout", "-qb", "other"]);
    assert!(
        vibe_wt::run_undo(
            p,
            &vibe_wt::WtEnv::empty(),
            &vibe_wt::UndoOptions::default()
        )
        .unwrap_err()
        .to_string()
        .contains("attachment changed")
    );
    git(p, &["checkout", "main"]);
    let before = text(p, &["rev-parse", "HEAD"]);
    assert_eq!(r.commit_oid.as_deref(), Some(before.as_str()));
    let idx = fs::read(common.join("index")).unwrap();
    put(p, "f", b"incomplete compensation");
    let err = commit_selected_changes_ext_with_failpoint(
        p,
        &sel,
        &paths,
        &opts,
        CommitExtFailpoint::AfterJournalAndFailCompensation,
    )
    .unwrap_err();
    assert!(
        matches!(&err,vibe_wt::WtError::InvalidInput{field,..} if field=="commit_recovery_required")
    );
    let bundle = fs::read_dir(common.join("vwt/recovery"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let data: serde_json::Value = serde_json::from_slice(&fs::read(&bundle).unwrap()).unwrap();
    assert_eq!(data["old_head_oid"], before);
    assert_eq!(data["branch"], "refs/heads/main");
    assert_eq!(data["worktree_path"], p.to_str().unwrap());
    assert_eq!(data["prior_index_present"], true);
    assert_eq!(
        data["prior_index_hex"],
        idx.iter().map(|b| format!("{b:02x}")).collect::<String>()
    );
    assert!(data["prior_child_confidences"].is_array());
    assert!(data["prior_head_cursor"].is_array());
    let refs = data["backup_refs"].as_array().unwrap();
    assert!(refs.len() >= 2);
    let oids: Vec<_> = refs
        .iter()
        .map(|r| text(p, &["rev-parse", r.as_str().unwrap()]))
        .collect();
    assert!(oids.contains(&before));
    assert!(
        oids.iter()
            .any(|o| o == data["new_head_oid"].as_str().unwrap())
    );
    let msg = err.to_string();
    for needle in [
        before.as_str(),
        data["new_head_oid"].as_str().unwrap(),
        "refs/heads/main",
        bundle.to_str().unwrap(),
        refs[0].as_str().unwrap(),
    ] {
        assert!(msg.contains(needle));
    }
    let merge = repo_fixture_merge();
    let mp = merge.path();
    let parents = text(mp, &["show", "-s", "--format=%P", "HEAD"]);
    assert_eq!(parents.split_whitespace().count(), 2);
    let mut mo = SelectiveCommitOptions::new("merge amended");
    mo.amend = true;
    commit_selected_changes_ext(mp, &empty, &[], &mo).unwrap();
    assert_eq!(text(mp, &["show", "-s", "--format=%P", "HEAD"]), parents);
}
fn repo_fixture_merge() -> tempfile::TempDir {
    let t = repo();
    let p = t.path();
    put(p, "f", b"base");
    base(p);
    git(p, &["checkout", "-qb", "side"]);
    put(p, "side", b"side");
    base(p);
    git(p, &["checkout", "main"]);
    put(p, "main", b"main");
    base(p);
    git(p, &["merge", "--no-ff", "-m", "merge", "side"]);
    t
}
#[test]
fn g2a_unborn_commit_compensation_and_soft_undo_preserve_index_absence() {
    let t = repo();
    let p = t.path();
    put(p, "new", b"new");
    let (s, paths) = whole(&["new"]);
    for fp in [
        CommitExtFailpoint::AfterHeadBeforeFamily,
        CommitExtFailpoint::AfterFamilyBeforeJournal,
        CommitExtFailpoint::AfterJournalBeforeIndexRename,
    ] {
        assert!(
            commit_selected_changes_ext_with_failpoint(
                p,
                &s,
                &paths,
                &SelectiveCommitOptions::new("fails"),
                fp
            )
            .is_err()
        );
        assert!(!p.join(".git/index").exists());
        assert!(inspect_repo_snapshot(p).unwrap().head_oid.is_none());
        assert!(list_entries(&p.join(".git")).unwrap().is_empty());
    }
    commit_selected_changes_ext(p, &s, &paths, &SelectiveCommitOptions::new("first")).unwrap();
    let idx = fs::read(p.join(".git/index")).unwrap();
    undo(p);
    assert!(inspect_repo_snapshot(p).unwrap().head_oid.is_none());
    assert_eq!(fs::read(p.join(".git/index")).unwrap(), idx);
    assert_eq!(fs::read(p.join("new")).unwrap(), b"new");
}
